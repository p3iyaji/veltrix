// One keyboard handler shared by every view, so graph and list behave identically (UX §12.3).
import { nextTick } from "vue";
import type { Editor } from "./model";
import { measure } from "../metrics";

export function onEditorKey(editor: Editor, e: KeyboardEvent) {
  const mod = e.metaKey || e.ctrlKey;
  const arrows: Record<string, "left" | "right" | "up" | "down"> = {
    ArrowLeft: "left", ArrowRight: "right", ArrowUp: "up", ArrowDown: "down",
  };
  let op: string | null = null;
  if (arrows[e.key]) {
    const next = editor.neighbour(arrows[e.key]!);
    if (next) editor.select(next);
    op = "navigate";
  } else if (e.key === "Enter") {
    editor.openInspector();
    op = "inspector";
  } else if (e.key === "Escape") {
    editor.closeInspector();
  } else if ((e.key === "a" || e.key === "A") && !mod) {
    editor.addDependent();
    op = "add";
  } else if (e.key === "Delete" || e.key === "Backspace") {
    editor.remove();
    op = "delete";
  } else if (mod && e.key.toLowerCase() === "z") {
    if (e.shiftKey) editor.redo();
    else editor.undo();
    op = e.shiftKey ? "redo" : "undo";
  } else {
    return;
  }
  e.preventDefault();
  e.stopPropagation();
  if (op) measure(op, e.timeStamp, nextTick);
}
