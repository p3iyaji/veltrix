// Focus management (UX §13.1; E09-08). When what's on screen changes without a page load (a
// new route, the next onboarding step), focus moves to the new content's heading, so keyboard
// and screen reader users start there instead of on a control that has gone.
import { nextTick } from "vue";
import type { Router } from "vue-router";

/** Focuses `el`; a heading or container gets `tabindex="-1"`, so it takes focus without joining the tab order. */
export function focusElement(el: HTMLElement): HTMLElement {
  if (!el.hasAttribute("tabindex") && !el.matches("a[href], button, input, select, textarea")) {
    el.setAttribute("tabindex", "-1");
  }
  el.focus();
  return el;
}

/** Focuses `[data-focus-target]` in `root` if there is one, else its first `h1`, else `root`. */
export function focusHeading(root: HTMLElement | null | undefined): HTMLElement | undefined {
  if (!root) return undefined;
  return focusElement(
    root.querySelector<HTMLElement>("[data-focus-target]") ?? root.querySelector<HTMLElement>("h1") ?? root,
  );
}

/**
 * After each navigation but the first, focuses the new screen's `h1` inside `root()`. Moving
 * within one screen (another Settings section) focuses that part's heading instead, marked
 * `data-focus-target`. Returns the function that stops it.
 */
export function focusOnNavigation(router: Router, root: () => HTMLElement | null | undefined): () => void {
  return router.afterEach(async (to, from, failure) => {
    if (failure || from.matched.length === 0 || to.fullPath === from.fullPath) return;
    await nextTick();
    const el = root();
    if (!el) return;
    const part = to.name === from.name ? el.querySelector<HTMLElement>("[data-focus-target]") : null;
    focusElement(part ?? el.querySelector<HTMLElement>("h1") ?? el);
  });
}
