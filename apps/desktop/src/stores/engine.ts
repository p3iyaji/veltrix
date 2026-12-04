import type { EngineStatusResult, Event, GitStatus, LifecycleState, RuntimeStatus } from "@veltrix/ipc-types";
import { defineStore } from "pinia";
import { computed, ref, watch } from "vue";
import { watchEngine, type EngineStatus } from "../engine";
import { t } from "../i18n";
import { engine } from "../ipc";

/** How the top bar shows the engine (UX §4): green, amber, red, or outside the app. */
export type EngineLevel = "ready" | "busy" | "down" | "outside";

/**
 * The engine for every screen: the core's status (connected, restarting, failed, …), and once
 * connected the engine's own state (`engine.status`, then `state`, `runtime` and `git` events
 * on the `engine` topic).
 */
export const useEngineStore = defineStore("engine", () => {
  const status = ref<EngineStatus>({ state: "connecting" });
  const details = ref<EngineStatusResult>();
  const lifecycle = ref<LifecycleState>();
  /** Counts connections, so stores can reload when the engine comes (back). */
  const connections = ref(0);
  let stop: (() => void) | undefined;
  let stopEvents: (() => Promise<void>) | undefined;
  let starting: Promise<void> | undefined;

  const level = computed<EngineLevel>(() => {
    switch (status.value.state) {
      case "unavailable":
        return "outside";
      case "stopped":
      case "failed":
        return "down";
      case "connected":
        return lifecycle.value === undefined || lifecycle.value === "ready" ? "ready" : "busy";
      default:
        return "busy";
    }
  });

  const label = computed(() => {
    const s = status.value.state;
    if (s === "connected") {
      switch (lifecycle.value ?? "ready") {
        case "starting":
          return t("engine.label.starting");
        case "draining":
          return t("engine.label.draining");
        case "stopping":
          return t("engine.label.stopping");
        default:
          return t("engine.label.ready");
      }
    }
    switch (s) {
      case "connecting":
        return t("engine.label.connecting");
      case "restarting":
        return t("engine.label.restarting");
      case "stopped":
        return t("engine.label.stopped");
      case "failed":
        return t("engine.label.failed");
      default:
        return t("engine.label.unavailable");
    }
  });

  function onEvent(e: Event): void {
    if (!details.value) return;
    if (e.type === "state") lifecycle.value = (e.data as { state: LifecycleState }).state;
    if (e.type === "runtime") details.value = { ...details.value, runtime: e.data as RuntimeStatus };
    if (e.type === "git") details.value = { ...details.value, git: e.data as GitStatus };
  }

  async function refresh(): Promise<void> {
    try {
      const d = await engine.call("engine.status", {});
      details.value = d;
      lifecycle.value = d.state;
    } catch (e) {
      console.error("engine.status failed", e);
    }
  }

  watch(
    () => status.value.state,
    (now, before) => {
      if (now === "connected" && before !== "connected") {
        connections.value++;
        void refresh();
        if (!stopEvents) {
          void engine.events
            .subscribe("engine", onEvent)
            .then((s) => (stopEvents = s))
            .catch((e: unknown) => console.error("subscribing to engine events failed", e));
        }
      }
      if (now !== "connected") lifecycle.value = undefined;
    },
  );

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
    void stopEvents?.();
    stop = undefined;
    stopEvents = undefined;
    starting = undefined;
  }

  /** Starts the engine again after it stopped or couldn't be started. */
  async function restart(): Promise<boolean> {
    return engine.restartEngine();
  }

  return { status, details, lifecycle, level, label, connections, start, stopWatching, restart, refresh };
});
