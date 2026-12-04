/** Readiness and check results (UX §10.1). */
export type CheckStatus = "passed" | "failed" | "warning" | "not_run" | "unknown";

/** Each result's label and colours (status tokens, UX §12.1). */
export const STATUS_LOOKS: Record<CheckStatus, { label: string; class: string }> = {
  passed: { label: "Passed", class: "bg-success-bg text-success" },
  failed: { label: "Failed", class: "bg-danger-bg text-danger" },
  warning: { label: "Warning", class: "bg-warning-bg text-warning" },
  not_run: { label: "Not run", class: "bg-neutral-bg text-neutral" },
  unknown: { label: "Unknown", class: "bg-info-bg text-info" },
};

/** A step of a deployment or run (StepTimeline). */
export type StepState = "done" | "running" | "pending" | "failed" | "skipped" | "cancelled";

/** How a step's state is said, to screen readers and in announcements. */
export const STEP_STATE_LABELS: Record<StepState, string> = {
  done: "done",
  running: "in progress",
  pending: "not started",
  failed: "failed",
  skipped: "skipped",
  cancelled: "cancelled",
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
