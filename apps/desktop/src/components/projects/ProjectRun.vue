<script setup lang="ts">
// Run detail (UX S-10; E22-02, owner decisions 2026-12-19): one run, at
// /projects/<id>/runs/<number>. Its header (status and why, commit, branch, what started it,
// duration, the release it produced), the banner when it's held for a configuration review,
// approval gates waiting in it (Approve, confirmed natively, or Reject), and its stages as a
// view-only graph and as a list, each with its state, duration, exit code, reason and test
// summary. It follows the run live. Choosing a stage, in the graph or the list, shows its log
// in the log viewer (E22-03). Cancel (with an inline confirmation) stops a run that's going;
// a finished one can be re-run, all of it or only what failed (E22-05).
import type { PipelineGateListResult, PipelineRunGetResult } from "@veltrix/ipc-types";
import { EngineError } from "@veltrix/ipc-client";
import { computed, onScopeDispose, ref, watch } from "vue";
import { useI18n } from "vue-i18n";
import { RouterLink, useRouter } from "vue-router";
import { Button } from "@/components/ui/button";
import ConfirmBar from "@/components/veltrix/ConfirmBar.vue";
import ErrorExplanation from "@/components/veltrix/ErrorExplanation.vue";
import LogViewer from "@/components/veltrix/LogViewer.vue";
import TestResults from "@/components/projects/TestResults.vue";
import StatusBadge from "@/components/veltrix/StatusBadge.vue";
import type { CheckStatus } from "@/components/veltrix/status";
import { lazyGraphView } from "@/components/pipeline/lazyGraph";
import { autoLayout } from "@/components/pipeline/layout";
import { usePipelineModel } from "@/components/pipeline/model";
import { useTopic } from "@/composables/useTopic";
import { engine } from "@/ipc";
import { useAnnouncer } from "@/lib/announcer";
import { toastError } from "@/lib/errors";
import { STATE_LABELS } from "@/lib/jobs";
import { fullTime, timeAgo } from "@/lib/time";

const GraphView = lazyGraphView();

const props = defineProps<{ projectId: string; number: number }>();
const { t } = useI18n();
const { announce } = useAnnouncer("run");

type Gate = PipelineGateListResult["gates"][number];

const detail = ref<PipelineRunGetResult>();
const gates = ref<Gate[]>([]);
const error = ref<unknown>();
const view = ref<"graph" | "list">("graph");
const model = usePipelineModel();
let loadedHash = "";

const ACTIVE = ["queued", "preparing", "running", "waiting_approval", "cancelling"];
const active = computed(() => ACTIVE.includes(detail.value?.run.state ?? ""));

async function load() {
  const meta = { project_id: props.projectId };
  try {
    const r = await engine.call("pipeline.run.get", { number: props.number }, meta);
    const before = detail.value?.run.state;
    detail.value = r;
    error.value = undefined;
    // The graph's model: the run's pipeline, laid out once.
    if (r.pipeline && r.run.config_hash !== loadedHash) {
      model.load(r.pipeline, null, autoLayout);
      loadedHash = r.run.config_hash;
    }
    if (before && before !== r.run.state) announce(t("run.now", { state: label(r.run.state) }));
    gates.value =
      r.run.state === "waiting_approval"
        ? (await engine.call("pipeline.gate.list", {}, meta)).gates.filter((g) => g.run_id === r.run.run_id)
        : [];
  } catch (e) {
    error.value = e;
  }
}
watch(() => [props.projectId, props.number], () => void load(), { immediate: true });

// Live: the run's own events, and a look every 2 s while it's going (its steps change state
// without the run doing so).
useTopic(
  () => (detail.value ? `run/${detail.value.run.run_id}` : undefined),
  () => void load(),
);
const timer = setInterval(() => {
  if (active.value) void load();
}, 2000);
onScopeDispose(() => clearInterval(timer));

// ---- Words ----

function label(state: string): string {
  if (state === "pending") return t("run.stage.pending");
  if (state === "reused") return t("run.stage.reused");
  if (state === "not_run") return t("run.stage.notRun");
  return (STATE_LABELS as Record<string, string>)[state] ?? state;
}
function look(state: string): CheckStatus {
  if (state === "succeeded") return "passed";
  if (["failed", "interrupted", "timed_out"].includes(state)) return "failed";
  if (state === "waiting_approval") return "warning";
  if (state === "reused") return "passed";
  if (["skipped", "not_run", "cancelled"].includes(state)) return "not_run";
  return "unknown";
}
function duration(from: string | null, to: string | null): string {
  if (!from) return "";
  const end = to ? Date.parse(to) : Date.now();
  const s = Math.max(0, Math.round((end - Date.parse(from)) / 1000));
  if (s < 60) return t("runs.duration.seconds", { s });
  const m = Math.floor(s / 60);
  if (m < 60) return t("runs.duration.minutes", { m, s: String(s % 60).padStart(2, "0") });
  return t("runs.duration.hours", { h: Math.floor(m / 60), m: String(m % 60).padStart(2, "0") });
}
const TRIGGERS: Record<string, string> = {
  get manual() { return t("runs.trigger.manual"); },
  get git_poll() { return t("runs.trigger.git_poll"); },
  get git_hook() { return t("runs.trigger.git_hook"); },
  get schedule() { return t("runs.trigger.schedule"); },
  get rerun() { return t("runs.trigger.rerun"); },
};
const states = computed(() =>
  Object.fromEntries((detail.value?.stages ?? []).map((s) => [s.id, { label: label(s.state), status: look(s.state) }])),
);
/** The stages running now, by name, while the run is going. */
const runningNow = computed(() =>
  active.value
    ? (detail.value?.stages ?? [])
        .filter((s) => ["preparing", "running", "waiting_approval"].includes(s.state))
        .map((s) => s.name || s.id)
    : [],
);
/** The graph shows each stage's state; its type isn't shown here. */
const typeLabel = (type: string) => type;

// ---- The chosen stage's log (E22-03) ----

const logStage = ref<string | null>(null);
/** A search to open the log with (a failed test's name, E22-04). */
const logSearch = ref("");
watch(
  () => model.selected.value,
  (id) => {
    if (id) logStage.value = id;
  },
);
const logOf = computed(() => detail.value?.stages.find((s) => s.id === logStage.value && s.job_id));
function showLog(id: string, search = "") {
  model.select(id);
  logStage.value = id;
  logSearch.value = search;
}
const stageName = (id: string) => detail.value?.stages.find((s) => s.id === id)?.name ?? id;

// ---- Cancel and re-run (E22-05) ----

const router = useRouter();
const confirmingCancel = ref(false);
const cancelling = ref(false);
async function cancel() {
  if (!detail.value) return;
  cancelling.value = true;
  try {
    await engine.call("job.cancel", { job_id: detail.value.run.run_id });
    confirmingCancel.value = false;
    announce(t("run.cancelAsked"));
    await load();
  } catch (e) {
    toastError(e, t("run.cancelFailed"));
  } finally {
    cancelling.value = false;
  }
}
const FAILED = ["failed", "timed_out", "cancelled", "interrupted"];
const canRerunFailed = computed(() => !active.value && (detail.value?.stages ?? []).some((s) => FAILED.includes(s.state)));
const rerunning = ref(false);
async function rerun(onlyFailed: boolean) {
  if (!detail.value) return;
  rerunning.value = true;
  try {
    const r = await engine.call(
      "pipeline.run.rerun",
      { run_id: detail.value.run.run_id, only_failed: onlyFailed },
      { project_id: props.projectId },
    );
    if (r.skipped || !r.number) {
      announce(t("runs.start.skipped"));
      return;
    }
    await router.push({ name: "project-run", params: { projectId: props.projectId, number: r.number } });
  } catch (e) {
    toastError(e, t("run.rerunError"));
  } finally {
    rerunning.value = false;
  }
}

// ---- Gates ----

const deciding = ref(false);
async function decide(g: Gate, approve: boolean) {
  deciding.value = true;
  try {
    await engine.call(
      approve ? "pipeline.gate.approve" : "pipeline.gate.reject",
      { run_id: g.run_id, stage_id: g.stage_id },
      { project_id: props.projectId },
    );
    announce(approve ? t("run.gate.approved", { stage: g.stage_name }) : t("run.gate.rejected", { stage: g.stage_name }));
    await load();
  } catch (e) {
    if (e instanceof EngineError && e.code === "CONFIRM_DECLINED") announce(t("run.gate.declined"));
    else toastError(e, t("run.gate.failed"));
  } finally {
    deciding.value = false;
  }
}
</script>

<template>
  <div class="flex flex-col gap-4">
    <RouterLink
      :to="{ name: 'project-runs', params: { projectId } }"
      class="text-sm underline-offset-2 hover:underline"
      data-action="back-to-runs"
    >
      {{ t("run.back") }}
    </RouterLink>
    <ErrorExplanation
      v-if="error"
      :error="error"
    />
    <p
      v-else-if="!detail"
      class="text-fg-secondary"
    >
      {{ t("run.loading") }}
    </p>
    <template v-else>
      <section
        class="flex flex-col gap-2"
        aria-labelledby="run-title"
        data-section="run-header"
      >
        <div class="flex flex-wrap items-center gap-3">
          <h2
            id="run-title"
            class="text-lg font-semibold"
          >
            {{ t("run.title", { number: detail.run.number, name: detail.run.pipeline_name }) }}
          </h2>
          <StatusBadge
            :status="look(detail.run.state)"
            :label="label(detail.run.state)"
            data-run-state
          />
          <div class="ml-auto flex gap-2">
            <Button
              v-if="active && detail.run.state !== 'cancelling' && !confirmingCancel"
              variant="outline"
              data-action="cancel-run"
              @click="confirmingCancel = true"
            >
              {{ t("run.cancel") }}
            </Button>
            <template v-if="!active">
              <Button
                v-if="canRerunFailed"
                :disabled="rerunning"
                data-action="rerun-failed"
                @click="rerun(true)"
              >
                {{ t("run.rerunFailed") }}
              </Button>
              <Button
                :variant="canRerunFailed ? 'outline' : 'default'"
                :disabled="rerunning"
                data-action="rerun-all"
                @click="rerun(false)"
              >
                {{ t("run.rerunAll") }}
              </Button>
            </template>
          </div>
        </div>
        <ConfirmBar
          v-if="confirmingCancel && active"
          :message="t('run.cancelConfirm', { number: detail.run.number })"
          :confirm-label="t('run.cancelYes')"
          :cancel-label="t('run.cancelNo')"
          tone="danger"
          :busy="cancelling"
          data-section="cancel-confirm"
          @confirm="cancel"
          @cancel="confirmingCancel = false"
        />
        <p
          v-if="detail.run.rerun_of"
          class="text-sm"
          data-rerun-of
        >
          <RouterLink
            :to="{ name: 'project-run', params: { projectId, number: detail.run.rerun_of.number } }"
            class="underline-offset-2 hover:underline"
          >
            {{ detail.run.rerun_of.only ? t("run.rerunOfFailed", { number: detail.run.rerun_of.number }) : t("run.rerunOf", { number: detail.run.rerun_of.number }) }}
          </RouterLink>
        </p>
        <dl class="grid grid-cols-[auto_1fr] gap-x-4 gap-y-1 text-sm">
          <dt class="text-fg-secondary">
            {{ t("runs.column.commit") }}
          </dt>
          <dd class="font-mono">
            {{ detail.run.commit.slice(0, 12) }}
          </dd>
          <template v-if="detail.run.branch">
            <dt class="text-fg-secondary">
              {{ t("runs.column.branch") }}
            </dt>
            <dd class="font-mono">
              {{ detail.run.branch }}
            </dd>
          </template>
          <dt class="text-fg-secondary">
            {{ t("runs.column.trigger") }}
          </dt>
          <dd>{{ TRIGGERS[detail.run.trigger] ?? detail.run.trigger }}</dd>
          <dt class="text-fg-secondary">
            {{ t("runs.column.started") }}
          </dt>
          <dd>
            <time
              :datetime="detail.run.created_at"
              :title="fullTime(new Date(detail.run.created_at))"
            >{{ timeAgo(new Date(detail.run.created_at)) }}</time>
          </dd>
          <template v-if="detail.run.started_at">
            <dt class="text-fg-secondary">
              {{ t("runs.column.duration") }}
            </dt>
            <dd data-run-duration>
              {{ duration(detail.run.started_at, detail.run.finished_at) }}
            </dd>
          </template>
          <template v-if="detail.run.release">
            <dt class="text-fg-secondary">
              {{ t("run.release") }}
            </dt>
            <dd data-run-release>
              <span class="font-mono">{{ detail.run.release.rid }}</span>
              {{ t("run.releaseDetail", { platform: detail.run.release.platform, smoke: detail.run.release.smoke_test }) }}
            </dd>
          </template>
        </dl>
        <p
          v-if="runningNow.length"
          class="text-sm"
          aria-live="polite"
          data-running-now
        >
          {{ t("run.runningNow", { stages: runningNow.join(", ") }) }}
        </p>
        <p
          v-if="detail.run.message && detail.run.state === 'failed'"
          class="text-sm text-danger"
          data-run-message
        >
          {{ detail.run.message }}
        </p>
      </section>

      <!-- Held for a configuration review (SR-02). -->
      <div
        v-if="detail.run.state === 'waiting_approval' && detail.run.reason === 'config_review'"
        class="flex flex-wrap items-center gap-3 rounded-lg border border-warning bg-warning-bg p-3 text-sm"
        role="status"
        data-section="held"
      >
        <span>{{ t("run.held") }}</span>
        <RouterLink
          :to="{ name: 'config-review', params: { projectId } }"
          class="font-medium underline"
          data-action="review-config"
        >
          {{ t("run.reviewConfig") }}
        </RouterLink>
      </div>

      <!-- Approval gates waiting in this run (E20-06). -->
      <section
        v-for="g in gates"
        :key="g.approval_id"
        class="flex flex-col gap-2 rounded-lg border border-warning p-3"
        :aria-labelledby="`gate-${g.stage_id}`"
        :data-gate="g.stage_id"
      >
        <h3
          :id="`gate-${g.stage_id}`"
          class="text-sm font-semibold"
        >
          {{ t("run.gate.title", { stage: g.stage_name }) }}
        </h3>
        <p
          v-if="g.instructions"
          class="text-sm"
        >
          {{ g.instructions }}
        </p>
        <p
          v-if="g.expires_at"
          class="text-xs text-fg-secondary"
        >
          {{ t("run.gate.expires", { when: fullTime(new Date(g.expires_at)) }) }}
        </p>
        <div class="flex gap-2">
          <Button
            :disabled="deciding"
            data-action="approve-gate"
            @click="decide(g, true)"
          >
            {{ t("run.gate.approve") }}
          </Button>
          <Button
            variant="outline"
            :disabled="deciding"
            data-action="reject-gate"
            @click="decide(g, false)"
          >
            {{ t("run.gate.reject") }}
          </Button>
        </div>
      </section>

      <section
        class="flex flex-col gap-2"
        aria-labelledby="run-stages"
      >
        <div class="flex items-center justify-between gap-2">
          <h2
            id="run-stages"
            class="text-md font-medium"
          >
            {{ t("run.stages") }}
          </h2>
          <div
            role="group"
            :aria-label="t('pipeline.view.label')"
            class="flex gap-1"
          >
            <Button
              :variant="view === 'graph' ? 'default' : 'outline'"
              :aria-pressed="view === 'graph'"
              data-action="view-graph"
              @click="view = 'graph'"
            >
              {{ t("pipeline.view.graph") }}
            </Button>
            <Button
              :variant="view === 'list' ? 'default' : 'outline'"
              :aria-pressed="view === 'list'"
              data-action="view-list"
              @click="view = 'list'"
            >
              {{ t("pipeline.view.list") }}
            </Button>
          </div>
        </div>
        <p
          v-if="!detail.pipeline"
          class="text-sm text-fg-secondary"
        >
          {{ t("run.noPipeline") }}
        </p>
        <!-- A fixed height: the graph fills its box, and a box with only a minimum height has
             none to fill. -->
        <div
          v-else-if="view === 'graph'"
          class="h-96 rounded-lg border border-border p-2"
          data-section="run-graph"
        >
          <GraphView
            :model="model"
            :type-label="typeLabel"
            :states="states"
            readonly
          />
        </div>
        <ol
          v-else
          class="flex flex-col gap-2"
          data-section="stage-list"
        >
          <li
            v-for="s in detail.stages"
            :key="s.id"
            class="flex flex-wrap items-baseline gap-3 rounded-md border border-border px-3 py-2 text-sm"
            :data-stage="s.id"
          >
            <span class="font-medium">{{ s.name }}</span>
            <StatusBadge
              :status="look(s.state)"
              :label="label(s.state)"
            />
            <span
              v-if="s.started_at"
              class="text-fg-secondary"
            >{{ duration(s.started_at, s.finished_at) }}</span>
            <span
              v-if="s.exit_code !== null && s.exit_code !== 0"
              class="text-fg-secondary"
            >{{ t("run.stage.exit", { code: s.exit_code }) }}</span>
            <span
              v-if="s.summary"
              data-stage-summary
            >{{ s.summary }}</span>
            <span
              v-if="s.reason"
              class="basis-full text-fg-secondary"
              data-stage-reason
            >{{ s.reason }}</span>
            <Button
              v-if="s.job_id"
              size="sm"
              variant="outline"
              class="ml-auto"
              :aria-label="t('run.stage.openLog', { stage: s.name })"
              :aria-pressed="logStage === s.id"
              data-action="open-log"
              @click="showLog(s.id)"
            >
              {{ t("run.stage.log") }}
            </Button>
          </li>
        </ol>
      </section>

      <TestResults
        :tests="detail.tests"
        :stage-name="stageName"
        @show-in-log="(stage, search) => showLog(stage, search)"
      />

      <section
        v-if="logOf"
        class="flex flex-col gap-2"
        aria-labelledby="run-log"
        data-section="stage-log"
      >
        <h2
          id="run-log"
          class="text-md font-medium"
        >
          {{ t("run.logOf", { stage: logOf.name }) }}
        </h2>
        <LogViewer
          :key="logOf.job_id!"
          :job-id="logOf.job_id!"
          :file-name="`run-${detail.run.number}-${logOf.id}`"
          :failed="logOf.state === 'failed'"
          :search="logSearch"
        />
      </section>
    </template>
  </div>
</template>
