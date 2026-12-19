// One key handler for both views (UX §12.3; spike S7; E21-01, E21-02): arrows move between
// stages, Enter opens the inspector, Escape closes it or clears the selection, A adds a stage
// after the selected one (choosing its type first), Delete removes the selected stage, and
// Ctrl/Cmd+Z undoes (Shift+Ctrl/Cmd+Z or Ctrl+Y redoes).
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
  /** A: choose a type for a new stage after the selected one. */
  add(): void;
}

/** Handles `e` for the editor; true when it did something (the event is then consumed). */
export function handleKey(e: KeyboardEvent, model: PipelineModel, actions: KeyActions): boolean {
  const mod = e.ctrlKey || e.metaKey;
  if (mod && !e.altKey) {
    const k = e.key.toLowerCase();
    if (k === "z") {
      if (e.shiftKey) model.redo();
      else model.undo();
      return true;
    }
    if (k === "y" && e.ctrlKey) {
      model.redo();
      return true;
    }
    return false;
  }
  if (e.altKey || mod) return false;
  const dir = ARROWS[e.key];
  if (dir) {
    model.navigate(dir);
    return true;
  }
  if (e.key === "Enter" && model.selected.value) {
    actions.inspect(model.selected.value);
    return true;
  }
  if (e.key === "a" || e.key === "A") {
    actions.add();
    return true;
  }
  if ((e.key === "Delete" || e.key === "Backspace") && model.selected.value) {
    model.removeStage(model.selected.value);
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
