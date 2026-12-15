<script setup lang="ts">
// Configuration review (UX S-25, F-15; E13-06, owner decisions 2026-12-09). The sensitive
// changes since the project's last approved configuration (Engine Spec §6.5): each in the
// engine's words, with why it matters. Approving goes through the core, which shows the
// engine's own list in a native dialog (N-7); the page never writes that text.
import { EngineError } from "@veltrix/ipc-client";
import type { ProjectConfigReviewResult, SensitiveChange } from "@veltrix/ipc-types";
import { ArrowLeft, ShieldAlert } from "@lucide/vue";
import { computed, ref, watch } from "vue";
import { useI18n } from "vue-i18n";
import { RouterLink, useRoute, useRouter } from "vue-router";
import { toast } from "vue-sonner";
import { Button } from "@/components/ui/button";
import ErrorExplanation from "@/components/veltrix/ErrorExplanation.vue";
import { engine } from "@/ipc";
import { toastError } from "@/lib/errors";
import { useEngineStore } from "@/stores/engine";

const { t } = useI18n();
const route = useRoute();
const router = useRouter();
const engineStore = useEngineStore();

const id = computed(() => String(route.params.projectId ?? ""));
const review = ref<ProjectConfigReviewResult>();
const error = ref<unknown>();
const busy = ref(false);

async function load() {
  if (!id.value || engineStore.status.state !== "connected") return;
  try {
    review.value = await engine.call("project.config.review", {}, { project_id: id.value });
    error.value = undefined;
  } catch (e) {
    error.value = e;
  }
}
watch(
  () => [id.value, engineStore.connections] as const,
  () => void load(),
  { immediate: true },
);

/** Why each kind of change matters. */
const WHY: Record<SensitiveChange["kind"], () => string> = {
  stage_secret_added: () => t("configReview.why.stage_secret_added"),
  secret_exposure_widened: () => t("configReview.why.secret_exposure_widened"),
  egress_with_secrets: () => t("configReview.why.egress_with_secrets"),
  image_outside_catalogue: () => t("configReview.why.image_outside_catalogue"),
  commands_with_egress: () => t("configReview.why.commands_with_egress"),
  environment_target: () => t("configReview.why.environment_target"),
  environment_promote_from: () => t("configReview.why.environment_promote_from"),
  environment_domains: () => t("configReview.why.environment_domains"),
  production_policy_relaxed: () => t("configReview.why.production_policy_relaxed"),
  pipeline_secret_added: () => t("configReview.why.pipeline_secret_added"),
  secret_scan_ignore_added: () => t("configReview.why.secret_scan_ignore_added"),
};

/** Where a change is: the file, and the place inside it. */
function place(c: SensitiveChange) {
  return c.pointer ? `${c.file} ${c.pointer}` : c.file;
}

async function approve() {
  if (!review.value) return;
  busy.value = true;
  try {
    await engine.call("project.config.approve", { config_hash: review.value.config_hash }, { project_id: id.value });
    toast.success(t("configReview.approved"));
    await router.push({ name: "project", params: { projectId: id.value } });
  } catch (e) {
    if (e instanceof EngineError && e.code === "CONFIRM_DECLINED") return;
    toastError(e, t("configReview.failed"));
    // The files may have changed since: show what's there now.
    await load();
  } finally {
    busy.value = false;
  }
}
</script>

<template>
  <div class="flex max-w-3xl flex-col gap-6 p-10">
    <RouterLink
      :to="{ name: 'project', params: { projectId: id } }"
      class="flex items-center gap-1 text-sm text-fg-secondary hover:text-fg"
    >
      <ArrowLeft
        class="size-4"
        aria-hidden="true"
      />
      {{ t("configReview.back") }}
    </RouterLink>
    <ErrorExplanation
      v-if="error"
      :error="error"
    />
    <p
      v-else-if="!review"
      class="text-fg-secondary"
    >
      {{ t("configReview.loading") }}
    </p>
    <template v-else>
      <header class="flex flex-col gap-2">
        <h1 class="flex items-center gap-2 text-xl font-semibold">
          <ShieldAlert
            class="size-5 text-warning"
            aria-hidden="true"
          />
          {{ review.first ? t("configReview.titleFirst") : t("configReview.title") }}
        </h1>
        <p v-if="review.changes.length">
          {{ review.first ? t("configReview.introFirst") : t("configReview.intro") }}
        </p>
      </header>
      <p
        v-if="!review.changes.length"
        data-review="none"
      >
        {{ t("configReview.none") }}
      </p>
      <template v-else>
        <ul
          class="flex flex-col gap-3"
          data-review="changes"
        >
          <li
            v-for="(c, i) in review.changes"
            :key="i"
            class="flex flex-col gap-1 rounded-lg border border-border p-4"
            :data-kind="c.kind"
          >
            <span data-user-text>{{ c.message }}</span>
            <span
              class="font-mono text-sm text-fg-secondary"
              data-user-text
            >{{ place(c) }}</span>
            <span class="text-sm text-fg-secondary">{{ WHY[c.kind]() }}</span>
          </li>
        </ul>
        <p class="text-sm text-fg-secondary">
          {{ t("configReview.how") }}
        </p>
        <div>
          <Button
            :disabled="busy"
            data-review="approve"
            @click="approve"
          >
            {{ t("configReview.approve") }}
          </Button>
        </div>
      </template>
    </template>
  </div>
</template>
