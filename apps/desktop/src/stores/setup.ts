import type { Event, RuntimeGuideResult } from "@veltrix/ipc-types";
import { defineStore } from "pinia";
import { computed, ref } from "vue";
import { engine } from "../ipc";
import { allPassed, gitRow, keychainRow, runtimeRow } from "../lib/prerequisites";
import { useEngineStore } from "./engine";

const ENDED = new Set(["succeeded", "failed", "cancelled", "interrupted"]);

/**
 * The prerequisite checks for onboarding (UX S-01) and, later, Settings: Git and the keychain
 * from `engine.status`, the container runtime from `runtime.guide`. *Check again* runs
 * `runtime.check` (which also looks for Git again) and reloads both.
 */
export const useSetupStore = defineStore("setup", () => {
  const engineStore = useEngineStore();
  const guide = ref<RuntimeGuideResult>();
  const checking = ref(false);
  const error = ref<string>();

  const rows = computed(() => [
    gitRow(engineStore.details?.git),
    runtimeRow(guide.value, checking.value),
    keychainRow(engineStore.details?.vault),
  ]);
  const ready = computed(() => allPassed(rows.value));

  async function loadGuide(): Promise<void> {
    guide.value = await engine.call("runtime.guide", {});
  }

  /** Runs `runtime.check` and resolves when its job has ended. */
  async function runCheck(): Promise<void> {
    const { job_id } = await engine.call("runtime.check", {});
    await new Promise<void>((resolve, reject) => {
      let stop: (() => Promise<void>) | undefined;
      let done = false;
      const finish = () => {
        if (done) return;
        done = true;
        void stop?.();
        resolve();
      };
      engine.events
        .subscribe(`job/${job_id}`, (e: Event) => {
          if (e.type === "state" && ENDED.has((e.data as { state: string }).state)) finish();
        })
        .then(async (s) => {
          stop = s;
          if (done) return void s();
          // It may have ended before the subscription started.
          const { job } = await engine.call("job.get", { job_id });
          if (ENDED.has(job.state)) finish();
        })
        .catch(reject);
    });
  }

  /**
   * Loads the checks; with `again`, or when the runtime hasn't been checked yet, runs the
   * capability check first. Errors end up in `error`.
   */
  async function check(again = false): Promise<void> {
    if (checking.value) return;
    error.value = undefined;
    try {
      if (!again) await loadGuide();
      if (again || guide.value?.state === "unchecked") {
        checking.value = true;
        await runCheck();
        await loadGuide();
      }
      await engineStore.refresh();
    } catch (e) {
      error.value = e instanceof Error ? e.message : String(e);
    } finally {
      checking.value = false;
    }
  }

  return { guide, checking, error, rows, ready, check, loadGuide };
});
