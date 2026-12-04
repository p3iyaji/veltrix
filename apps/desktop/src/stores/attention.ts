import type { Job, JobData } from "@veltrix/ipc-types";
import { useIntervalFn, useLocalStorage } from "@vueuse/core";
import { defineStore } from "pinia";
import { computed, ref, watch } from "vue";
import type { RouteLocationRaw } from "vue-router";
import { t } from "../i18n";
import { engine } from "../ipc";
import { kindLabel } from "../lib/jobs";
import { useEngineStore } from "./engine";
import { useNotificationsStore } from "./notifications";
import { useSetupStore } from "./setup";

/** How long a failure stays on Home unless it is dismissed (owner decision 2026-12-04). */
export const FAILURE_WINDOW_MS = 24 * 60 * 60 * 1000;

export interface AttentionAction {
  label: string;
  /** Where the action goes, or what it does. */
  to?: RouteLocationRaw;
  run?: () => Promise<void>;
  /** The main action of the item; the others are secondary. */
  primary?: boolean;
}

/** One entry of "Needs your attention" (UX S-02, W-1). */
export interface AttentionItem {
  /** Stable across reloads: dismissals are remembered by it. */
  id: string;
  tone: "danger" | "warning" | "info";
  title: string;
  detail?: string;
  at?: Date;
  actions: AttentionAction[];
  /** Whether the user may dismiss it; what still needs doing (an interrupted job) can't be. */
  dismissible: boolean;
}

/** A recently failed top-level job. */
interface Failure {
  jobId: string;
  kind: string;
  state: "failed" | "timed_out";
  at: Date;
}

/**
 * What needs the user now, for Home (UX S-02; E09-09). Each source turns one part of the app's
 * state into items; the epics that bring projects, runs, approvals, certificates and the
 * catalogue add their own sources to `sources` below. Today's sources:
 * - the engine, when it isn't running;
 * - the prerequisite checks (Git, the container runtime, the keychain) that haven't passed;
 * - interrupted jobs, until they're resumed or cancelled;
 * - failed and timed-out jobs from the last 24 hours, until dismissed.
 * Dismissals are kept on this computer and forgotten after 24 hours.
 */
export const useAttentionStore = defineStore("attention", () => {
  const engineStore = useEngineStore();
  const setup = useSetupStore();
  const notifications = useNotificationsStore();

  const failures = ref<Failure[]>([]);
  const dismissed = useLocalStorage<Record<string, number>>("veltrix.home.dismissed", {});
  const now = ref(Date.now());
  useIntervalFn(() => (now.value = Date.now()), 60_000);

  function engineItems(): AttentionItem[] {
    if (engineStore.level !== "down") return [];
    return [
      {
        id: "engine",
        tone: "danger",
        title: t("home.attention.engine.title"),
        detail: t("home.attention.engine.detail"),
        actions: [{ label: t("common.restart"), run: async () => {
              await engineStore.restart();
            },
            primary: true }],
        dismissible: false,
      },
    ];
  }

  function checkItems(): AttentionItem[] {
    if (engineStore.status.state !== "connected") return [];
    const where = { git: "git", runtime: "runtime", keychain: "security" } as const;
    return setup.rows
      .filter((r) => r.status === "failed" || r.status === "not_run")
      .map((r) => ({
        id: `check:${r.id}:${r.status}`,
        tone: r.status === "failed" ? "warning" : "info",
        title: r.summary,
        detail: r.why,
        actions: [
          {
            label: t("home.attention.check.fix"),
            to: { name: "settings", params: { section: where[r.id] } },
            primary: true,
          },
        ],
        dismissible: false,
      }));
  }

  function interruptedItems(): AttentionItem[] {
    return notifications.notices
      .filter((n) => n.interrupted && n.jobId)
      .map((n) => ({
        id: `interrupted:${n.jobId}`,
        tone: "warning",
        title: n.title,
        detail: n.body,
        at: n.at,
        actions: [
          { label: t("common.resume"), run: () => notifications.resume(n.jobId!), primary: true },
          { label: t("common.cancelJob"), run: () => notifications.cancel(n.jobId!) },
          { label: t("common.open"), to: `/activity/jobs/${n.jobId}` },
        ],
        dismissible: false,
      }));
  }

  function failureItems(): AttentionItem[] {
    return failures.value
      .filter((f) => now.value - f.at.getTime() < FAILURE_WINDOW_MS)
      .map((f) => ({
        id: `failed:${f.jobId}`,
        tone: "danger",
        title:
          f.state === "failed"
            ? t("notifications.ended.failed", { kind: kindLabel(f.kind) })
            : t("notifications.ended.timed_out", { kind: kindLabel(f.kind) }),
        at: f.at,
        actions: [{ label: t("common.open"), to: `/activity/jobs/${f.jobId}`, primary: true }],
        dismissible: true,
      }));
  }

  // Later epics add their sources here (approvals, failed runs, invalid configuration,
  // expiring certificates, an out-of-date catalogue), most urgent first.
  const sources = [engineItems, checkItems, interruptedItems, failureItems];

  const items = computed(() =>
    sources.flatMap((source) => source()).filter((item) => !(item.dismissible && item.id in dismissed.value)),
  );

  function dismiss(id: string): void {
    dismissed.value = { ...dismissed.value, [id]: Date.now() };
  }

  /** Forgets dismissals older than the failure window, so the stored list stays small. */
  function prune(): void {
    const kept = Object.entries(dismissed.value).filter(([, at]) => Date.now() - at < FAILURE_WINDOW_MS);
    if (kept.length !== Object.keys(dismissed.value).length) dismissed.value = Object.fromEntries(kept);
  }

  async function loadFailures(): Promise<void> {
    try {
      const r = await engine.call("job.list", { states: ["failed", "timed_out"], limit: 50 });
      failures.value = (r.jobs as Job[])
        .filter((j) => j.parent_id === null && (j.state === "failed" || j.state === "timed_out"))
        .map((j) => ({
          jobId: j.job_id,
          kind: j.kind,
          state: j.state as Failure["state"],
          at: new Date(j.finished_at ?? j.created_at),
        }));
    } catch (e) {
      console.error("job.list failed", e);
    }
  }

  /** A top-level job ended (from the jobs store). */
  function jobEnded(d: JobData): void {
    if (d.parent_id !== null || (d.state !== "failed" && d.state !== "timed_out")) return;
    failures.value = [
      { jobId: d.job_id, kind: d.kind, state: d.state, at: new Date() },
      ...failures.value.filter((f) => f.jobId !== d.job_id),
    ];
  }

  let started = false;
  /** Loads on every connection; later calls do nothing. */
  function start(): void {
    if (started) return;
    started = true;
    prune();
    watch(
      () => engineStore.connections,
      (n) => {
        if (n === 0) return;
        void loadFailures();
        if (!setup.guide) void setup.loadGuide().catch(() => {});
      },
      { immediate: true },
    );
  }

  return { items, failures, dismiss, jobEnded, start, loadFailures };
});
