import type { Event, JobData, Job, RecoveredData } from "@veltrix/ipc-types";
import { defineStore } from "pinia";
import { computed, ref, watch } from "vue";
import { engine } from "../ipc";
import { kindLabel } from "../lib/jobs";
import { useEngineStore } from "./engine";

export type NoticeTone = "success" | "danger" | "warning" | "info";

/** One entry of the notification centre (UX §4). */
export interface Notice {
  id: string;
  tone: NoticeTone;
  title: string;
  body?: string;
  at: Date;
  read: boolean;
  /** The job it is about: it can be opened, and an interrupted one resumed or cancelled. */
  jobId?: string;
  /** An interrupted job waiting for the user (Engine Spec §8.3). */
  interrupted?: boolean;
}

/**
 * The notification centre (UX §4): finished, failed and interrupted jobs, and what restart
 * recovery did (the `recovered` event; E06-04). Interrupted jobs come from
 * `job.list {states: ["interrupted"]}` each time the engine connects, so none is missed when
 * the app wasn't open (Engine Spec §8.3). Kept for this session of the app.
 */
export const useNotificationsStore = defineStore("notifications", () => {
  const notices = ref<Notice[]>([]);
  let started = false;

  const unread = computed(() => notices.value.filter((n) => !n.read).length);

  function add(n: Omit<Notice, "read" | "at"> & { at?: Date }): void {
    const existing = notices.value.findIndex((x) => x.id === n.id);
    const notice: Notice = { at: new Date(), read: false, ...n };
    if (existing >= 0) notices.value.splice(existing, 1);
    notices.value.unshift(notice);
  }

  function interrupted(jobId: string, kind: string, at?: Date): void {
    add({
      id: `interrupted:${jobId}`,
      tone: "warning",
      title: `${kindLabel(kind)} was interrupted`,
      body: "VELTRIX stopped while it was running. Resume it from where it stopped, or cancel it.",
      jobId,
      interrupted: true,
      at,
    });
  }

  /** A top-level job ended (from the jobs store). */
  function jobEnded(d: JobData): void {
    const name = kindLabel(d.kind);
    const id = `job:${d.job_id}`;
    switch (d.state) {
      case "succeeded":
        return add({ id, tone: "success", title: `${name} finished`, jobId: d.job_id });
      case "failed":
        return add({ id, tone: "danger", title: `${name} failed`, jobId: d.job_id });
      case "timed_out":
        return add({ id, tone: "danger", title: `${name} ran out of time`, jobId: d.job_id });
      case "cancelled":
        dismiss(`interrupted:${d.job_id}`);
        return add({ id, tone: "info", title: `${name} was cancelled`, jobId: d.job_id });
      case "interrupted":
        return interrupted(d.job_id, d.kind);
    }
  }

  function recovered(r: RecoveredData): void {
    const parts: string[] = [];
    const jobs = r.interrupted_jobs.length + r.interrupted_runs.length;
    if (jobs) parts.push(`${jobs} interrupted ${jobs === 1 ? "job is" : "jobs are"} waiting for you`);
    if (r.failed_change_plans.length) {
      const n = r.failed_change_plans.length;
      parts.push(`${n} server change ${n === 1 ? "plan" : "plans"} stopped part-way`);
    }
    if (r.requeued) parts.push(`${r.requeued} waiting ${r.requeued === 1 ? "job" : "jobs"} will start again`);
    if (r.unscheduled.length) {
      const n = r.unscheduled.length;
      parts.push(`${n} ${n === 1 ? "job" : "jobs"} can't run in this version and stay waiting`);
    }
    add({
      id: `recovered:${Date.now()}`,
      tone: "warning",
      title: "VELTRIX recovered after a restart",
      body: parts.length ? `${parts.join("; ")}.` : undefined,
    });
  }

  async function loadInterrupted(): Promise<void> {
    try {
      const r = await engine.call("job.list", { states: ["interrupted"], limit: 200 });
      for (const j of [...r.jobs].reverse() as Job[]) {
        if (j.parent_id !== null) continue;
        interrupted(j.job_id, j.kind, new Date(j.finished_at ?? j.created_at));
      }
    } catch (e) {
      console.error("job.list failed", e);
    }
  }

  function onEvent(e: Event): void {
    if (e.type === "recovered") recovered(e.data as unknown as RecoveredData);
  }

  /** Follows notifications from now on; later calls do nothing. */
  function start(): void {
    if (started) return;
    started = true;
    const engineStore = useEngineStore();
    let subscribed = false;
    watch(
      () => engineStore.connections,
      (n) => {
        if (n === 0) return;
        void loadInterrupted();
        if (subscribed) return;
        subscribed = true;
        void engine.events
          .subscribe("engine", onEvent)
          .catch((e: unknown) => console.error("subscribing to engine events failed", e));
      },
      { immediate: true },
    );
  }

  function markAllRead(): void {
    for (const n of notices.value) n.read = true;
  }

  function dismiss(id: string): void {
    notices.value = notices.value.filter((n) => n.id !== id);
  }

  /** Puts an interrupted job back in line (`job.resume`). */
  async function resume(jobId: string): Promise<void> {
    await engine.call("job.resume", { job_id: jobId }, { idempotency_key: crypto.randomUUID() });
    dismiss(`interrupted:${jobId}`);
  }

  /** Ends an interrupted job (`job.cancel`). */
  async function cancel(jobId: string): Promise<void> {
    await engine.call("job.cancel", { job_id: jobId });
    dismiss(`interrupted:${jobId}`);
  }

  return { notices, unread, add, jobEnded, recovered, start, markAllRead, dismiss, resume, cancel, loadInterrupted };
});
