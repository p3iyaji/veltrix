// Jobs as the shell shows them (Engine Spec §6.1, §7.2; UX §10.2–10.3).
import type { JobState } from "@veltrix/ipc-types";
import { t } from "@/i18n";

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

/** User labels for job states (UX §10.2, run states), read from the messages when shown. */
export const STATE_LABELS: Readonly<Record<JobState, string>> = {
  get queued() { return t("jobs.state.queued"); },
  get preparing() { return t("jobs.state.preparing"); },
  get running() { return t("jobs.state.running"); },
  get waiting_approval() { return t("jobs.state.waiting_approval"); },
  get cancelling() { return t("jobs.state.cancelling"); },
  get succeeded() { return t("jobs.state.succeeded"); },
  get failed() { return t("jobs.state.failed"); },
  get timed_out() { return t("jobs.state.timed_out"); },
  get cancelled() { return t("jobs.state.cancelled"); },
  get skipped() { return t("jobs.state.skipped"); },
  get interrupted() { return t("jobs.state.interrupted"); },
};

/** What a job kind is called. Kinds register their own names as they arrive (E07, E12, …). */
const KIND_LABELS: Record<string, string> = {};

export function kindLabel(kind: string): string {
  return KIND_LABELS[kind] ?? kind;
}
