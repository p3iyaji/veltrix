import type { ApprovalListResult, Event } from "@veltrix/ipc-types";
import { defineStore } from "pinia";
import { computed, ref, watch } from "vue";
import { engine } from "../ipc";
import { useEngineStore } from "./engine";

export type ApprovalItem = ApprovalListResult["items"][number];

/** How long to wait after an event before counting again, so a burst counts once. */
const SETTLE_MS = 300;

/**
 * Everything waiting for a decision (UX S-22; E24-02, owner decisions 2026-12-23): approval
 * gates in runs and configuration reviews that hold runs, across projects, from `approval.list`.
 * It's counted again whenever an approval changes (the `approval` event) or a job changes state
 * (a run starting to wait for a review), so the sidebar badge and the queue stay current.
 */
export const useApprovalsStore = defineStore("approvals", () => {
  const items = ref<ApprovalItem[]>([]);
  const loaded = ref(false);
  const failed = ref<unknown>();
  let started = false;
  let timer: ReturnType<typeof setTimeout> | undefined;

  const count = computed(() => items.value.length);

  async function refresh(): Promise<void> {
    try {
      const r = await engine.call("approval.list", {});
      items.value = r.items;
      failed.value = undefined;
    } catch (e) {
      failed.value = e;
    } finally {
      loaded.value = true;
    }
  }

  function soon(): void {
    clearTimeout(timer);
    timer = setTimeout(() => void refresh(), SETTLE_MS);
  }

  function onEvent(e: Event): void {
    if (e.type === "approval" || e.type === "job") soon();
  }

  /** Follows approvals from now on; later calls do nothing. */
  function start(): void {
    if (started) return;
    started = true;
    const engineStore = useEngineStore();
    let subscribed = false;
    watch(
      () => engineStore.connections,
      (n) => {
        if (n === 0) return;
        void refresh();
        if (subscribed) return;
        subscribed = true;
        void engine.events
          .subscribe("engine", onEvent)
          .catch((e: unknown) => console.error("subscribing to engine events failed", e));
      },
      { immediate: true },
    );
  }

  return { items, loaded, failed, count, refresh, start };
});
