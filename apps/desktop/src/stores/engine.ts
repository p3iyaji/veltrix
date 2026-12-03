import { defineStore } from "pinia";
import { ref } from "vue";
import { watchEngine, type EngineStatus } from "../engine";

/** The engine's status as the core reports it, for every screen. */
export const useEngineStore = defineStore("engine", () => {
  const status = ref<EngineStatus>({ state: "connecting" });
  let stop: (() => void) | undefined;
  let starting: Promise<void> | undefined;

  /** Starts following the status; later calls do nothing. */
  function start(): Promise<void> {
    starting ??= watchEngine((s) => (status.value = s)).then((unlisten) => {
      stop = unlisten;
    });
    return starting;
  }

  /** Stops following it. */
  function stopWatching(): void {
    stop?.();
    stop = undefined;
    starting = undefined;
  }

  return { status, start, stopWatching };
});
