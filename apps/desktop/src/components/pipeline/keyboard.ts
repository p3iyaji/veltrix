// One key handler for both views (UX §12.3; spike S7): arrows move between stages, Enter
// opens the inspector, Escape closes it or clears the selection. Editing keys (A, Delete,
// undo) come with E21-02.
import type { Direction, PipelineModel } from "./model";

const ARROWS: Record<string, Direction> = {
  ArrowLeft: "left",
  ArrowRight: "right",
  ArrowUp: "up",
  ArrowDown: "down",
};

export interface KeyActions {
  inspect(id: string): void;
  /** Escape: true when it closed something (the inspector). */
  close(): boolean;
}

/** Handles `e` for the editor; true when it did something (the event is then consumed). */
export function handleKey(e: KeyboardEvent, model: PipelineModel, actions: KeyActions): boolean {
  if (e.altKey || e.ctrlKey || e.metaKey) return false;
  const dir = ARROWS[e.key];
  if (dir) {
    model.navigate(dir);
    return true;
  }
  if (e.key === "Enter" && model.selected.value) {
    actions.inspect(model.selected.value);
    return true;
  }
  if (e.key === "Escape") {
    if (actions.close()) return true;
    if (model.selected.value) {
      model.select(null);
      return true;
    }
  }
  return false;
}
