import type { Event, Job, JobData, JobState } from "@veltrix/ipc-types";
import { defineStore } from "pinia";
import { computed, ref, watch } from "vue";
import { engine } from "../ipc";
import { ACTIVE_STATES, isActive } from "../lib/jobs";
import { useEngineStore } from "./engine";
import { useAttentionStore } from "./attention";
import { useNotificationsStore } from "./notifications";

/** A job that hasn't finished, as the jobs drawer shows it. */
export interface ActiveJob {
  job_id: string;
  kind: string;
  state: JobState;
  project_id: string | null;
  parent_id: string | null;
}

/**
 * The engine's unfinished jobs (UX §4 jobs drawer): `job.list` when the engine connects, then
 * the `job` events on the `engine` topic (E09-04). Those aren't replayed after an engine
 * restart, so a new epoch reloads the list.
 */
export const useJobsStore = defineStore("jobs", () => {
  const jobs = ref<ActiveJob[]>([]);
  const loaded = ref(false);
  let epoch: string | undefined;
  let started = false;

  /** Top-level jobs (not pipeline steps), newest first. */
  const active = computed(() => jobs.value.filter((j) => j.parent_id === null));
  const count = computed(() => active.value.length);

  function apply(d: JobData): void {
    const i = jobs.value.findIndex((j) => j.job_id === d.job_id);
    if (isActive(d.state)) {
      const job: ActiveJob = {
        job_id: d.job_id,
        kind: d.kind,
        state: d.state,
        project_id: d.project_id,
        parent_id: d.parent_id,
      };
      if (i >= 0) jobs.value.splice(i, 1, job);
      else jobs.value.unshift(job);
      return;
    }
    if (i >= 0) jobs.value.splice(i, 1);
    if (d.parent_id === null && d.from !== null) {
      useNotificationsStore().jobEnded(d);
      useAttentionStore().jobEnded(d);
    }
  }

  async function reload(): Promise<void> {
    try {
      const r = await engine.call("job.list", { states: [...ACTIVE_STATES], limit: 200 });
      jobs.value = r.jobs.map((j: Job) => ({
        job_id: j.job_id,
        kind: j.kind,
        state: j.state,
        project_id: j.project_id,
        parent_id: j.parent_id,
      }));
      loaded.value = true;
    } catch (e) {
      console.error("job.list failed", e);
    }
  }

  function onEvent(e: Event): void {
    if (epoch !== undefined && e.epoch !== epoch) void reload();
    epoch = e.epoch;
    if (e.type === "job") apply(e.data as unknown as JobData);
  }

  /** Follows the jobs from now on; later calls do nothing. */
  function start(): void {
    if (started) return;
    started = true;
    const engineStore = useEngineStore();
    let subscribed = false;
    watch(
      () => engineStore.connections,
      (n) => {
        if (n === 0) return;
        void reload();
        if (subscribed) return;
        subscribed = true;
        void engine.events
          .subscribe("engine", onEvent)
          .catch((e: unknown) => console.error("subscribing to engine events failed", e));
      },
      { immediate: true },
    );
  }

  /** Asks a job to cancel (`job.cancel`); its end arrives as a `job` event. */
  async function cancel(jobId: string): Promise<void> {
    await engine.call("job.cancel", { job_id: jobId });
  }

  return { jobs, active, count, loaded, start, cancel, apply, reload };
});
