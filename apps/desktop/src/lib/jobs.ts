// Jobs as the shell shows them (Engine Spec §6.1, §7.2; UX §10.2–10.3).
import type { JobState } from "@veltrix/ipc-types";

/** States of a job that hasn't finished: the jobs drawer shows these. */
export const ACTIVE_STATES = [
  "queued",
  "preparing",
  "running",
  "waiting_approval",
  "cancelling",
] as const satisfies readonly JobState[];

export function isActive(state: JobState): boolean {
  return (ACTIVE_STATES as readonly string[]).includes(state);
}

/** User labels for job states (UX §10.2, run states). */
export const STATE_LABELS: Record<JobState, string> = {
  queued: "Waiting",
  preparing: "Preparing",
  running: "Running",
  waiting_approval: "Waiting for approval",
  cancelling: "Cancelling",
  succeeded: "Succeeded",
  failed: "Failed",
  timed_out: "Timed out",
  cancelled: "Cancelled",
  skipped: "Skipped",
  interrupted: "Interrupted",
};

/** What a job kind is called. Kinds register their own names as they arrive (E07, E12, …). */
const KIND_LABELS: Record<string, string> = {};

export function kindLabel(kind: string): string {
  return KIND_LABELS[kind] ?? kind;
}
