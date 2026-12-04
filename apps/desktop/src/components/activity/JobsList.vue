<script setup lang="ts">
// Every job, newest first (UX S-23; E09-11): filtered by what happened to it, paged with
// job.list's before_job_id, and refreshed when a job starts or ends.
import type { Event, Job, JobListInput, JobState } from "@veltrix/ipc-types";
import { computed, ref, watch } from "vue";
import { useI18n } from "vue-i18n";
import { RouterLink } from "vue-router";
import { Button } from "@/components/ui/button";
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from "@/components/ui/select";
import { Table, TableBody, TableCell, TableHead, TableHeader, TableRow } from "@/components/ui/table";
import ErrorExplanation from "@/components/veltrix/ErrorExplanation.vue";
import { useTopic } from "@/composables/useTopic";
import { engine } from "@/ipc";
import { ACTIVE_STATES, STATE_LABELS, kindLabel } from "@/lib/jobs";
import { fullTime, timeAgo } from "@/lib/time";

const { t } = useI18n();
const PAGE = 50;

type Filter = "all" | "active" | "failed" | "succeeded" | "stopped";
const STATES: Record<Exclude<Filter, "all">, JobState[]> = {
  active: [...ACTIVE_STATES],
  failed: ["failed", "timed_out"],
  succeeded: ["succeeded"],
  stopped: ["cancelled", "interrupted", "skipped"],
};
const FILTERS = computed(() => [
  { value: "all", label: t("activity.jobs.filter.all") },
  { value: "active", label: t("activity.jobs.filter.active") },
  { value: "failed", label: t("activity.jobs.filter.failed") },
  { value: "succeeded", label: t("activity.jobs.filter.succeeded") },
  { value: "stopped", label: t("activity.jobs.filter.stopped") },
]);

const filter = ref<Filter>("all");
const jobs = ref<Job[]>([]);
const next = ref<string | null>(null);
const loading = ref(false);
const error = ref<unknown>();

async function load(more = false) {
  loading.value = true;
  error.value = undefined;
  try {
    const r = await engine.call("job.list", {
      ...(filter.value === "all" ? {} : { states: STATES[filter.value] as NonNullable<JobListInput["states"]> }),
      ...(more && next.value ? { before_job_id: next.value } : {}),
      limit: PAGE,
    });
    // Pipeline steps belong to their run; the list shows what the user started.
    const top = (r.jobs as Job[]).filter((j) => j.parent_id === null);
    jobs.value = more ? [...jobs.value, ...top] : top;
    next.value = r.next_before_job_id;
  } catch (e) {
    error.value = e;
  } finally {
    loading.value = false;
  }
}
watch(filter, () => void load(), { immediate: true });

// A job started or ended: the first page changes.
useTopic(
  () => "engine",
  (e: Event) => {
    if (e.type === "job" && !next.value) void load();
  },
);
</script>

<template>
  <div class="flex flex-col gap-4">
    <div class="flex items-center gap-3">
      <span
        id="jobs-filter"
        class="text-sm text-fg-secondary"
      >{{ t("activity.jobs.show") }}</span>
      <Select v-model="filter">
        <SelectTrigger
          class="w-56"
          aria-labelledby="jobs-filter"
          data-activity="job-filter"
        >
          <SelectValue />
        </SelectTrigger>
        <SelectContent>
          <SelectItem
            v-for="f in FILTERS"
            :key="f.value"
            :value="f.value"
          >
            {{ f.label }}
          </SelectItem>
        </SelectContent>
      </Select>
    </div>

    <ErrorExplanation
      v-if="error"
      :error="error"
      :context="t('activity.jobs.loadFailed')"
    />

    <Table v-if="jobs.length">
      <TableHeader>
        <TableRow>
          <TableHead>{{ t("activity.jobs.job") }}</TableHead>
          <TableHead>{{ t("activity.jobs.state") }}</TableHead>
          <TableHead>{{ t("activity.jobs.started") }}</TableHead>
          <TableHead>{{ t("activity.jobs.finished") }}</TableHead>
        </TableRow>
      </TableHeader>
      <TableBody>
        <TableRow
          v-for="job in jobs"
          :key="job.job_id"
          :data-job="job.job_id"
        >
          <TableCell>
            <RouterLink
              :to="`/activity/jobs/${job.job_id}`"
              class="text-link underline-offset-4 hover:underline"
            >
              {{ kindLabel(job.kind) }}
            </RouterLink>
          </TableCell>
          <TableCell>{{ STATE_LABELS[job.state] }}</TableCell>
          <TableCell>
            <time
              :datetime="job.created_at"
              :title="fullTime(new Date(job.created_at))"
            >{{ timeAgo(new Date(job.created_at)) }}</time>
          </TableCell>
          <TableCell>
            <time
              v-if="job.finished_at"
              :datetime="job.finished_at"
              :title="fullTime(new Date(job.finished_at))"
            >{{ timeAgo(new Date(job.finished_at)) }}</time>
          </TableCell>
        </TableRow>
      </TableBody>
    </Table>
    <p
      v-else-if="!loading && !error"
      class="text-fg-secondary"
    >
      {{ filter === "all" ? t("activity.jobs.empty") : t("activity.jobs.emptyFiltered") }}
    </p>

    <div v-if="next">
      <Button
        variant="outline"
        :disabled="loading"
        @click="load(true)"
      >
        {{ t("activity.loadMore") }}
      </Button>
    </div>
  </div>
</template>
