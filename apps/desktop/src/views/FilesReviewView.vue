<script setup lang="ts">
// Preview and confirm the generated files (UX S-05 "Confirm & write files"; Discovery Spec §14;
// FR-25; E17-03, owner decisions 2026-12-12). What confirming writes, as diffs; proposed code
// changes can be unticked (on by default); files that wait for the catalogue or are left alone
// say why. Confirming writes through the engine (generate.apply) and confirms the profile.
// Then the commit offer (PRD §13.8 rule 2; E17-04, owner decisions 2026-12-14): an editable
// message and git.commit of only the files just written; in an untrusted repository it explains
// instead of committing.
import type { GenerateApplyResult, GeneratePreviewResult } from "@veltrix/ipc-types";
import { ArrowLeft } from "@lucide/vue";
import { computed, ref, watch } from "vue";
import { useI18n } from "vue-i18n";
import { RouterLink, useRoute, useRouter } from "vue-router";
import { toast } from "vue-sonner";
import { Button } from "@/components/ui/button";
import ErrorExplanation from "@/components/veltrix/ErrorExplanation.vue";
import { engine } from "@/ipc";
import { toastError } from "@/lib/errors";
import { useEngineStore } from "@/stores/engine";

type File = GeneratePreviewResult["files"][number];

const { t } = useI18n();
const route = useRoute();
const router = useRouter();
const engineStore = useEngineStore();

const id = computed(() => String(route.params.projectId ?? ""));
const preview = ref<GeneratePreviewResult>();
const error = ref<unknown>();
const writing = ref(false);
/** The proposed code changes left unticked. */
const skipped = ref<Set<string>>(new Set());
/** What generate.apply wrote, once it has: the page then offers the commit. */
const applied = ref<GenerateApplyResult>();
const message = ref("");
const committing = ref(false);
const commitError = ref<unknown>();

async function load() {
  if (!id.value || engineStore.status.state !== "connected") return;
  try {
    preview.value = await engine.call("generate.preview", {}, { project_id: id.value });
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

/** Analyse the project again (with the installed catalogue), then answer what it asks. */
const reanalysing = ref(false);
async function reanalyse() {
  reanalysing.value = true;
  try {
    await engine.call("discovery.run", {}, { project_id: id.value });
    await router.push({ name: "discovery-review", params: { projectId: id.value } });
  } catch (e) {
    toastError(e, t("discovery.analyseFailed"));
  } finally {
    reanalysing.value = false;
  }
}

const files = computed(() => preview.value?.files ?? []);
const writes = computed(() => files.value.filter((f) => f.status === "new" || f.status === "changed"));
const waiting = computed(() => files.value.filter((f) => f.status === "waiting"));
const leftAlone = computed(() => files.value.filter((f) => ["edited", "theirs", "stale"].includes(f.status)));
const unchanged = computed(() => files.value.filter((f) => f.status === "unchanged"));

const STATUS: Record<File["status"], () => string> = {
  new: () => t("files.status.new"),
  changed: () => t("files.status.changed"),
  unchanged: () => t("files.status.unchanged"),
  waiting: () => t("files.status.waiting"),
  edited: () => t("files.status.edited"),
  theirs: () => t("files.status.theirs"),
  stale: () => t("files.status.stale"),
};

function toggle(change: string, on: boolean) {
  const s = new Set(skipped.value);
  if (on) s.delete(change);
  else s.add(change);
  skipped.value = s;
}

async function confirm() {
  if (!preview.value) return;
  writing.value = true;
  try {
    const r = await engine.call(
      "generate.apply",
      { run_id: preview.value.run_id, skip_changes: [...skipped.value] },
      { project_id: id.value, idempotency_key: crypto.randomUUID() },
    );
    toast.success(t("files.written", { n: r.written.length }));
    if (!r.written.length) {
      await done();
      return;
    }
    applied.value = r;
    message.value = r.commit_offer.message;
  } catch (e) {
    toastError(e, t("files.failed"));
  } finally {
    writing.value = false;
  }
}

async function done() {
  await router.push({ name: "project", params: { projectId: id.value } });
}

/** Why VELTRIX won't commit here, when it won't. */
const NOT_OFFERED: Record<"untrusted" | "unavailable", () => string> = {
  untrusted: () => t("files.commit.untrusted"),
  unavailable: () => t("files.commit.unavailable"),
};

async function commit() {
  const [first, ...rest] = applied.value?.written ?? [];
  if (first === undefined) return;
  committing.value = true;
  commitError.value = undefined;
  try {
    const r = await engine.call(
      "git.commit",
      { message: message.value, paths: [first, ...rest] },
      { project_id: id.value, idempotency_key: crypto.randomUUID() },
    );
    if (r.sha) toast.success(t("files.commit.done", { sha: r.sha.slice(0, 7) }));
    else toast.success(t("files.commit.nothing"));
    await done();
  } catch (e) {
    commitError.value = e;
  } finally {
    committing.value = false;
  }
}
</script>

<template>
  <div class="flex max-w-4xl flex-col gap-6 p-10">
    <RouterLink
      :to="{ name: 'project', params: { projectId: id } }"
      class="inline-flex items-center gap-1 text-sm text-fg-secondary hover:text-fg"
    >
      <ArrowLeft
        class="size-4"
        aria-hidden="true"
      />
      {{ t("discovery.back") }}
    </RouterLink>
    <h1 class="text-xl font-semibold">
      {{ t("files.title") }}
    </h1>

    <p
      v-if="engineStore.status.state !== 'connected' || (!preview && !error)"
      role="status"
      class="text-fg-secondary"
    >
      {{ t("settings.page.waiting") }}
    </p>
    <ErrorExplanation
      v-else-if="error"
      :error="error"
    />
    <section
      v-else-if="applied"
      aria-labelledby="files-commit"
      class="flex flex-col gap-3"
      data-section="commit"
    >
      <h2
        id="files-commit"
        class="text-md font-semibold"
      >
        {{ t("files.commit.title") }}
      </h2>
      <ul class="flex flex-col gap-1">
        <li
          v-for="p in applied.written"
          :key="p"
          class="font-mono text-sm"
        >
          {{ p }}
        </li>
      </ul>
      <template v-if="applied.commit_offer.state === 'ready'">
        <label
          for="files-commit-message"
          class="text-sm font-medium"
        >{{ t("files.commit.message") }}</label>
        <textarea
          id="files-commit-message"
          v-model="message"
          rows="3"
          maxlength="5000"
          class="rounded-md border border-border bg-control px-3 py-2 text-sm"
        />
        <p class="text-sm text-fg-secondary">
          {{ t("files.commit.hint") }}
        </p>
        <ErrorExplanation
          v-if="commitError"
          :error="commitError"
        />
        <div class="flex justify-end gap-2">
          <Button
            variant="outline"
            @click="done"
          >
            {{ t("files.commit.later") }}
          </Button>
          <Button
            :disabled="committing || !message.trim()"
            @click="commit"
          >
            {{ t("files.commit.confirm") }}
          </Button>
        </div>
      </template>
      <template v-else>
        <p
          class="text-fg-secondary"
          data-section="commit-not-offered"
        >
          {{ NOT_OFFERED[applied.commit_offer.state]() }}
        </p>
        <div class="flex justify-end">
          <Button @click="done">
            {{ t("files.commit.close") }}
          </Button>
        </div>
      </template>
    </section>
    <template v-else-if="preview">
      <div
        v-if="preview.findings.length"
        role="alert"
        class="rounded-lg bg-danger-bg px-4 py-3"
        data-section="findings"
      >
        <p class="font-medium">
          {{ t("files.findings") }}
        </p>
        <ul class="list-disc pl-5">
          <li
            v-for="f in preview.findings"
            :key="f"
          >
            {{ f }}
          </li>
        </ul>
        <p class="mt-2 text-fg-secondary">
          {{ t("files.reanalyseHint") }}
        </p>
        <div class="mt-2">
          <Button
            variant="outline"
            data-action="reanalyse"
            :disabled="reanalysing"
            @click="reanalyse"
          >
            {{ t("files.reanalyse") }}
          </Button>
        </div>
      </div>

      <section
        aria-labelledby="files-writes"
        class="flex flex-col gap-3"
        data-section="writes"
      >
        <h2
          id="files-writes"
          class="text-md font-semibold"
        >
          {{ t("files.writes") }}
        </h2>
        <p
          v-if="!writes.length"
          class="text-fg-secondary"
        >
          {{ t("files.nothingToWrite") }}
        </p>
        <div
          v-for="f in writes"
          :key="f.path"
          class="rounded-lg border border-border"
          :data-file="f.path"
        >
          <details>
            <summary class="flex cursor-pointer flex-wrap items-center gap-3 px-4 py-2">
              <span class="font-mono text-sm">{{ f.path }}</span>
              <span class="rounded-sm bg-control px-1.5 text-xs">{{ STATUS[f.status]() }}</span>
            </summary>
            <pre
              v-if="f.diff"
              class="overflow-x-auto border-t border-border px-4 py-2 font-mono text-xs"
            >{{ f.diff }}</pre>
          </details>
          <label
            v-if="f.change"
            class="flex items-center gap-2 border-t border-border px-4 py-2 text-sm"
          >
            <input
              type="checkbox"
              :checked="!skipped.has(f.change)"
              :data-change="f.change"
              @change="toggle(f.change, ($event.target as HTMLInputElement).checked)"
            >
            {{ t("files.applyChange", { path: f.path }) }}
          </label>
        </div>
      </section>

      <section
        v-if="waiting.length"
        aria-labelledby="files-waiting"
        class="flex flex-col gap-2"
        data-section="waiting"
      >
        <h2
          id="files-waiting"
          class="text-md font-semibold"
        >
          {{ t("files.waiting") }}
        </h2>
        <ul class="flex flex-col gap-1">
          <li
            v-for="f in waiting"
            :key="f.path"
          >
            <span class="font-mono text-sm">{{ f.path }}</span>: <span class="text-fg-secondary">{{ f.reason }}</span>
          </li>
        </ul>
      </section>

      <section
        v-if="leftAlone.length"
        aria-labelledby="files-alone"
        class="flex flex-col gap-2"
        data-section="left-alone"
      >
        <h2
          id="files-alone"
          class="text-md font-semibold"
        >
          {{ t("files.leftAlone") }}
        </h2>
        <ul class="flex flex-col gap-1">
          <li
            v-for="f in leftAlone"
            :key="f.path"
          >
            <span class="font-mono text-sm">{{ f.path }}</span>: <span class="text-fg-secondary">{{ f.reason }}</span>
          </li>
        </ul>
      </section>

      <p
        v-if="unchanged.length"
        class="text-sm text-fg-secondary"
        data-section="unchanged"
      >
        {{ t("files.unchanged", { n: unchanged.length }) }}
      </p>

      <div class="flex justify-end">
        <Button
          :disabled="writing || !preview.ready || !writes.length"
          @click="confirm"
        >
          {{ t("files.confirm") }}
        </Button>
      </div>
    </template>
  </div>
</template>
