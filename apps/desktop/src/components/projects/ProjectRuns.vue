<script setup lang="ts">
// Runs (UX S-09; E22-01, owner decisions 2026-12-19): the project's runs, newest first, with
// their number, trigger, commit, branch, status, duration and when they started; filtered by
// status, trigger and branch, 50 at a time. It follows the project's topic, so new runs and
// state changes show up live. Run pipeline (E23-01) starts a run of the last commit and says
// when uncommitted changes won't be in it. A run's number opens its page (E22-02).
import type { PipelineRunListInput, PipelineRunListResult } from "@veltrix/ipc-types";
import { computed, ref, watch } from "vue";
import { useI18n } from "vue-i18n";
import { RouterLink } from "vue-router";
import { Button } from "@/components/ui/button";
import { Table, TableBody, TableCaption, TableCell, TableHead, TableHeader, TableRow } from "@/components/ui/table";
import ConfirmBar from "@/components/veltrix/ConfirmBar.vue";
import ErrorExplanation from "@/components/veltrix/ErrorExplanation.vue";
import StatusBadge from "@/components/veltrix/StatusBadge.vue";
import type { CheckStatus } from "@/components/veltrix/status";
import { useRunPipeline } from "@/composables/useRunPipeline";
import { useTopic } from "@/composables/useTopic";
import { engine } from "@/ipc";
import { STATE_LABELS } from "@/lib/jobs";
import { fullTime, timeAgo } from "@/lib/time";
import { toastError } from "@/lib/errors";

const props = defineProps<{ projectId: string; uncommitted?: number }>();
const { t } = useI18n();
const { starting, startRun } = useRunPipeline();

type Run = PipelineRunListResult["runs"][number];

const runs = ref<Run[]>([]);
const next = ref<number | null>(null);
const error = ref<unknown>();
const loaded = ref(false);

// ---- Filters ----

const STATUS_FILTERS = {
  active: ["queued", "preparing", "running", "cancelling"],
  waiting: ["waiting_approval"],
  succeeded: ["succeeded"],
  failed: ["failed", "interrupted"],
  cancelled: ["cancelled"],
} as const;
const status = ref<"" | keyof typeof STATUS_FILTERS>("");
const trigger = ref<"" | NonNullable<PipelineRunListInput["trigger"]>>("");
const branch = ref("");
const STATUS_OPTIONS = computed(() => [
  { value: "active", label: t("runs.filter.active") },
  { value: "waiting", label: t("runs.filter.waiting") },
  { value: "succeeded", label: t("runs.filter.succeeded") },
  { value: "failed", label: t("runs.filter.failed") },
  { value: "cancelled", label: t("runs.filter.cancelled") },
]);
const TRIGGERS: Record<string, string> = {
  get manual() { return t("runs.trigger.manual"); },
  get git_poll() { return t("runs.trigger.git_poll"); },
  get git_hook() { return t("runs.trigger.git_hook"); },
  get schedule() { return t("runs.trigger.schedule"); },
  get rerun() { return t("runs.trigger.rerun"); },
};

function input(before?: number): PipelineRunListInput {
  const i: PipelineRunListInput = {};
  if (status.value) i.states = [...STATUS_FILTERS[status.value]];
  if (trigger.value) i.trigger = trigger.value;
  if (branch.value.trim()) i.branch = branch.value.trim();
  if (before) i.before = before;
  return i;
}

async function load() {
  try {
    const r = await engine.call("pipeline.run.list", input(), { project_id: props.projectId });
    runs.value = r.runs;
    next.value = r.next_before;
    error.value = undefined;
  } catch (e) {
    error.value = e;
  } finally {
    loaded.value = true;
  }
}
watch([() => props.projectId, status, trigger], () => void load(), { immediate: true });

async function more() {
  if (!next.value) return;
  const r = await engine.call("pipeline.run.list", input(next.value), { project_id: props.projectId });
  runs.value = [...runs.value, ...r.runs];
  next.value = r.next_before;
}

// Live: run state changes on the project's topic reload the first page (at most every 500 ms).
let timer: ReturnType<typeof setTimeout> | undefined;
useTopic(
  () => `project/${props.projectId}`,
  (e) => {
    if (e.type !== "run" || timer) return;
    timer = setTimeout(() => {
      timer = undefined;
      void load();
    }, 500);
  },
);

// ---- Rows ----

function look(state: string): CheckStatus {
  if (state === "succeeded") return "passed";
  if (state === "failed" || state === "interrupted") return "failed";
  if (state === "cancelled") return "not_run";
  if (state === "waiting_approval") return "warning";
  return "unknown";
}
function stateLabel(state: string): string {
  return (STATE_LABELS as Record<string, string>)[state] ?? state;
}
/** How long it took, or has taken so far. */
function duration(r: Run, now = Date.now()): string {
  if (!r.started_at) return "";
  const end = r.finished_at ? Date.parse(r.finished_at) : now;
  const s = Math.max(0, Math.round((end - Date.parse(r.started_at)) / 1000));
  if (s < 60) return t("runs.duration.seconds", { s });
  const m = Math.floor(s / 60);
  if (m < 60) return t("runs.duration.minutes", { m, s: String(s % 60).padStart(2, "0") });
  return t("runs.duration.hours", { h: Math.floor(m / 60), m: String(m % 60).padStart(2, "0") });
}

// ---- Cancel a run that's going (E22-05) ----

const ACTIVE = ["queued", "preparing", "running", "waiting_approval"];
const confirming = ref<Run | null>(null);
const cancelling = ref(false);
async function cancel() {
  const r = confirming.value;
  if (!r) return;
  cancelling.value = true;
  try {
    await engine.call("job.cancel", { job_id: r.run_id });
    confirming.value = null;
    await load();
  } catch (e) {
    toastError(e, t("run.cancelFailed"));
  } finally {
    cancelling.value = false;
  }
}

async function run() {
  const n = await startRun(props.projectId);
  if (n !== undefined) await load();
}
</script>

<template>
  <div class="flex flex-col gap-4">
    <div class="flex flex-wrap items-center gap-3">
      <Button
        :disabled="starting"
        data-action="run-pipeline"
        @click="run"
      >
        {{ t("runs.start.action") }}
      </Button>
      <p
        v-if="uncommitted"
        class="text-sm text-fg-secondary"
        data-section="uncommitted"
      >
        {{ t("runs.start.uncommitted", { count: uncommitted }) }}
      </p>
    </div>

    <div
      class="flex flex-wrap items-end gap-3"
      role="group"
      :aria-label="t('runs.filter.label')"
      data-section="filters"
    >
      <label class="flex flex-col gap-1 text-sm">
        {{ t("runs.filter.status") }}
        <select
          v-model="status"
          class="rounded border border-border bg-surface px-2 py-1"
          data-filter="status"
        >
          <option value="">{{ t("runs.filter.all") }}</option>
          <option
            v-for="o in STATUS_OPTIONS"
            :key="o.value"
            :value="o.value"
          >
            {{ o.label }}
          </option>
        </select>
      </label>
      <label class="flex flex-col gap-1 text-sm">
        {{ t("runs.filter.trigger") }}
        <select
          v-model="trigger"
          class="rounded border border-border bg-surface px-2 py-1"
          data-filter="trigger"
        >
          <option value="">{{ t("runs.filter.all") }}</option>
          <option
            v-for="(label, key) in TRIGGERS"
            :key="key"
            :value="key"
          >
            {{ label }}
          </option>
        </select>
      </label>
      <label class="flex flex-col gap-1 text-sm">
        {{ t("runs.filter.branch") }}
        <input
          v-model="branch"
          class="rounded border border-border bg-surface px-2 py-1 font-mono"
          data-filter="branch"
          data-user-text
          @change="load"
        >
      </label>
    </div>

    <ConfirmBar
      v-if="confirming"
      :message="t('run.cancelConfirm', { number: confirming.number })"
      :confirm-label="t('run.cancelYes')"
      :cancel-label="t('run.cancelNo')"
      tone="danger"
      :busy="cancelling"
      data-section="cancel-confirm"
      @confirm="cancel"
      @cancel="confirming = null"
    />
    <ErrorExplanation
      v-if="error"
      :error="error"
    />
    <p
      v-else-if="loaded && !runs.length"
      class="text-fg-secondary"
      data-section="empty"
    >
      {{ status || trigger || branch ? t("runs.noneMatching") : t("runs.none") }}
    </p>
    <Table
      v-else-if="runs.length"
      data-section="runs"
    >
      <TableCaption class="sr-only">
        {{ t("runs.caption") }}
      </TableCaption>
      <TableHeader>
        <TableRow>
          <TableHead>{{ t("runs.column.number") }}</TableHead>
          <TableHead>{{ t("runs.column.status") }}</TableHead>
          <TableHead>{{ t("runs.column.trigger") }}</TableHead>
          <TableHead>{{ t("runs.column.commit") }}</TableHead>
          <TableHead>{{ t("runs.column.branch") }}</TableHead>
          <TableHead>{{ t("runs.column.duration") }}</TableHead>
          <TableHead>{{ t("runs.column.started") }}</TableHead>
          <TableHead><span class="sr-only">{{ t("runs.column.actions") }}</span></TableHead>
        </TableRow>
      </TableHeader>
      <TableBody>
        <TableRow
          v-for="r in runs"
          :key="r.run_id"
          :data-run="r.number"
        >
          <TableCell>
            <RouterLink
              :to="{ name: 'project-run', params: { projectId, number: r.number } }"
              class="font-medium underline-offset-2 hover:underline"
              :aria-label="t('runs.open', { number: r.number })"
            >
              #{{ r.number }}
            </RouterLink>
          </TableCell>
          <TableCell>
            <StatusBadge
              :status="look(r.state)"
              :label="stateLabel(r.state)"
            />
          </TableCell>
          <TableCell>{{ TRIGGERS[r.trigger] ?? r.trigger }}</TableCell>
          <TableCell class="font-mono text-xs">
            {{ r.commit.slice(0, 12) }}
          </TableCell>
          <TableCell class="font-mono text-xs">
            {{ r.branch ?? "" }}
          </TableCell>
          <TableCell>{{ duration(r) }}</TableCell>
          <TableCell>
            <time
              :datetime="r.created_at"
              :title="fullTime(new Date(r.created_at))"
            >{{ timeAgo(new Date(r.created_at)) }}</time>
          </TableCell>
          <TableCell>
            <Button
              v-if="ACTIVE.includes(r.state)"
              size="sm"
              variant="ghost"
              :aria-label="t('runs.cancelRun', { number: r.number })"
              data-action="cancel-run"
              @click="confirming = r"
            >
              {{ t("runs.cancel") }}
            </Button>
          </TableCell>
        </TableRow>
      </TableBody>
    </Table>
    <Button
      v-if="next"
      variant="outline"
      class="self-start"
      data-action="more-runs"
      @click="more"
    >
      {{ t("runs.more") }}
    </Button>
  </div>
</template>
