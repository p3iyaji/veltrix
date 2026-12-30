<script setup lang="ts">
// Releases (UX S-15; E28-01, owner decisions 2026-12-29): every release the project's
// pipeline built, newest first: release ID, commit and subject, branch and run, short digest,
// platform, smoke test, author, when, and where it's live (deployments come with E29).
import type { ReleaseListResult } from "@veltrix/ipc-types";
import { computed, ref, watch } from "vue";
import { useI18n } from "vue-i18n";
import { RouterLink } from "vue-router";
import ErrorExplanation from "@/components/veltrix/ErrorExplanation.vue";
import StatusBadge from "@/components/veltrix/StatusBadge.vue";
import { engine } from "@/ipc";
import { shortDigest, smokeStatus } from "@/lib/releases";
import { fullTime, timeAgo } from "@/lib/time";

const props = defineProps<{ projectId: string }>();
const { t } = useI18n();

const releases = ref<ReleaseListResult["releases"]>();
const error = ref<unknown>();
const meta = computed(() => ({ project_id: props.projectId }));

async function load() {
  try {
    releases.value = (await engine.call("release.list", {}, meta.value)).releases;
    error.value = undefined;
  } catch (e) {
    error.value = e;
  }
}
watch(() => props.projectId, () => void load(), { immediate: true });
</script>

<template>
  <div
    class="flex flex-col gap-3"
    data-section="releases"
  >
    <h2 class="text-base font-semibold">
      {{ t("releases.title") }}
    </h2>
    <ErrorExplanation
      v-if="error"
      :error="error"
    />
    <p
      v-else-if="releases && !releases.length"
      class="text-sm text-muted-foreground"
      data-empty="releases"
    >
      {{ t("releases.empty") }}
    </p>
    <table
      v-else-if="releases"
      class="w-full text-left text-sm"
    >
      <caption class="sr-only">
        {{ t("releases.caption") }}
      </caption>
      <thead class="text-xs text-muted-foreground">
        <tr>
          <th class="py-1 font-medium">
            {{ t("releases.columns.release") }}
          </th>
          <th class="py-1 font-medium">
            {{ t("releases.columns.commit") }}
          </th>
          <th class="py-1 font-medium">
            {{ t("releases.columns.digest") }}
          </th>
          <th class="py-1 font-medium">
            {{ t("releases.columns.smoke") }}
          </th>
          <th class="py-1 font-medium">
            {{ t("releases.columns.live") }}
          </th>
          <th class="py-1 font-medium">
            {{ t("releases.columns.when") }}
          </th>
        </tr>
      </thead>
      <tbody>
        <tr
          v-for="r in releases"
          :key="r.rid"
          class="border-t align-top"
          :data-release="r.rid"
        >
          <td class="py-1.5">
            <RouterLink
              :to="{ name: 'project-release', params: { projectId, rid: r.rid } }"
              class="font-mono underline-offset-2 hover:underline"
            >
              {{ r.rid }}
            </RouterLink>
            <span class="block text-xs text-muted-foreground">
              {{ t("releases.fromRun", { number: r.run_number, branch: r.branch ?? t("releases.noBranch") }) }}
            </span>
          </td>
          <td class="py-1.5">
            <span class="font-mono text-xs">{{ r.commit_sha.slice(0, 7) }}</span>
            <span
              v-if="r.subject"
              class="block"
            >{{ r.subject }}</span>
          </td>
          <td class="py-1.5 font-mono text-xs">
            {{ shortDigest(r.digest) }}
            <span class="block text-muted-foreground">{{ r.platform }}</span>
          </td>
          <td class="py-1.5">
            <StatusBadge :status="smokeStatus(r.smoke_test)" />
          </td>
          <td class="py-1.5 text-xs">
            {{ r.live.length ? r.live.join(", ") : t("releases.notDeployed") }}
          </td>
          <td class="py-1.5 text-xs">
            <time
              :datetime="r.created_at"
              :title="fullTime(new Date(r.created_at))"
            >{{ timeAgo(new Date(r.created_at)) }}</time>
            <span class="block text-muted-foreground">{{ r.author }}</span>
          </td>
        </tr>
      </tbody>
    </table>
  </div>
</template>
