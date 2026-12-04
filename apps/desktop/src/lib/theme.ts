// Light or dark (E09-06). The Theme setting is "system", "light" or "dark"; the page sets
// <html data-theme="light|dark">, which tokens.css follows. "System" follows the OS and its
// changes. The last choice is kept in local storage so the app starts in it before the
// engine has answered.

import { ref } from "vue";

export type ThemeChoice = "system" | "light" | "dark";

/** The theme in effect, for components that need it (the toaster). */
export const currentTheme = ref<"light" | "dark">("light");

const KEY = "veltrix.theme";
const DARK = "(prefers-color-scheme: dark)";
let media: MediaQueryList | undefined;
let choice: ThemeChoice = "system";

function set(): void {
  const dark = choice === "dark" || (choice === "system" && (media?.matches ?? false));
  currentTheme.value = dark ? "dark" : "light";
  document.documentElement.dataset.theme = currentTheme.value;
}

/** Applies `next` and remembers it. */
export function applyTheme(next: ThemeChoice): void {
  choice = next;
  try {
    localStorage.setItem(KEY, next);
  } catch {
    // Storage may be unavailable; the engine still has the setting.
  }
  set();
}

/** Applies the remembered choice (or the system's) and follows the OS from now on. */
export function initTheme(): void {
  media ??= window.matchMedia?.(DARK);
  media?.addEventListener?.("change", set);
  let saved: string | null = null;
  try {
    saved = localStorage.getItem(KEY);
  } catch {
    saved = null;
  }
  choice = saved === "light" || saved === "dark" ? saved : "system";
  set();
}
