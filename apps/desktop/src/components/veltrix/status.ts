import { t } from "@/i18n";

/** Readiness and check results (UX §10.1). */
export type CheckStatus = "passed" | "failed" | "warning" | "not_run" | "unknown";

/** Each result's label and colours (status tokens, UX §12.1). */
export const STATUS_LOOKS: Record<CheckStatus, { readonly label: string; class: string }> = {
  passed: { get label() { return t("status.passed"); }, class: "bg-success-bg text-success" },
  failed: { get label() { return t("status.failed"); }, class: "bg-danger-bg text-danger" },
  warning: { get label() { return t("status.warning"); }, class: "bg-warning-bg text-warning" },
  not_run: { get label() { return t("status.not_run"); }, class: "bg-neutral-bg text-neutral" },
  unknown: { get label() { return t("status.unknown"); }, class: "bg-info-bg text-info" },
};

/** A step of a deployment or run (StepTimeline). */
export type StepState = "done" | "running" | "pending" | "failed" | "skipped" | "cancelled";

/** How a step's state is said, to screen readers and in announcements. */
export const STEP_STATE_LABELS: Readonly<Record<StepState, string>> = {
  get done() { return t("steps.state.done"); },
  get running() { return t("steps.state.running"); },
  get pending() { return t("steps.state.pending"); },
  get failed() { return t("steps.state.failed"); },
  get skipped() { return t("steps.state.skipped"); },
  get cancelled() { return t("steps.state.cancelled"); },
};

/** One step in a StepTimeline. */
export interface TimelineStep {
  id: string;
  /** What the step does or did, e.g. "Switching traffic". */
  label: string;
  state: StepState;
  /** When it started or ended, already formatted (e.g. "09:14"). */
  time?: string;
  /** One line of detail, e.g. "184 MB" or "1 migration applied". */
  detail?: string;
  /** Percentage done while running, when known. */
  progress?: number;
}
