// What screen readers hear about things that change on their own (UX §10.3, §13.1; E09-08).
// The app has one polite and one assertive live region (LiveRegions.vue); components announce
// through them instead of keeping their own, so announcements can be throttled:
// - polite messages with a `key` (a job, a timeline) are said at most once every 2 s per key;
//   during the wait only the latest message is kept, and it is said when the wait ends;
// - assertive messages (errors) are said at once.
// Announce state changes, never every progress update or log line.
import { getCurrentInstance, onBeforeUnmount, reactive } from "vue";

export type Politeness = "polite" | "assertive";

export const THROTTLE_MS = 2000;

/** What each region says now. A new `id` re-renders the text, so repeats are said again. */
export const regions = reactive({
  polite: { id: 0, text: "" },
  assertive: { id: 0, text: "" },
});

const lastSaid = new Map<string, number>();
const waiting = new Map<string, { text: string; timer: ReturnType<typeof setTimeout> }>();

function say(politeness: Politeness, text: string): void {
  regions[politeness] = { id: regions[politeness].id + 1, text };
}

export interface AnnounceOptions {
  /** What the message is about, for throttling: say a job's ID. */
  key?: string;
  politeness?: Politeness;
}

/** Says `text` through the app's live regions (see above for throttling). */
export function announce(text: string, { key, politeness = "polite" }: AnnounceOptions = {}): void {
  if (!text) return;
  if (politeness === "assertive" || key === undefined) {
    say(politeness, text);
    return;
  }
  const pending = waiting.get(key);
  if (pending) {
    pending.text = text;
    return;
  }
  const since = Date.now() - (lastSaid.get(key) ?? Number.NEGATIVE_INFINITY);
  if (since >= THROTTLE_MS) {
    lastSaid.set(key, Date.now());
    say("polite", text);
    return;
  }
  const timer = setTimeout(() => {
    const latest = waiting.get(key);
    waiting.delete(key);
    if (!latest) return;
    lastSaid.set(key, Date.now());
    say("polite", latest.text);
  }, THROTTLE_MS - since);
  waiting.set(key, { text, timer });
}

/** Drops what is waiting for `key` (when what it was about goes away). */
export function forget(key: string): void {
  const pending = waiting.get(key);
  if (pending) clearTimeout(pending.timer);
  waiting.delete(key);
  lastSaid.delete(key);
}

/** For tests: back to silence. */
export function resetAnnouncer(): void {
  for (const key of [...waiting.keys()]) forget(key);
  lastSaid.clear();
  regions.polite = { id: 0, text: "" };
  regions.assertive = { id: 0, text: "" };
}

/**
 * `announce` for one component, throttled under `key`; what's still waiting is dropped when
 * the component unmounts.
 */
export function useAnnouncer(key: string | (() => string)) {
  const keyOf = () => (typeof key === "function" ? key() : key);
  if (getCurrentInstance()) onBeforeUnmount(() => forget(keyOf()));
  return {
    announce: (text: string) => announce(text, { key: keyOf() }),
    alert: (text: string) => announce(text, { politeness: "assertive" }),
  };
}
