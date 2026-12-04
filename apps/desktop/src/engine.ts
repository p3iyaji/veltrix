// The engine as the Tauri core reports it (Engine Spec §3.3, §3.6). Mirrors
// `veltrix_core::launcher::Status`. Engine calls and events are in ./ipc.ts.
import { invoke, isTauri } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";

export interface Diagnostics {
  reason: string;
  exit_code: number | null;
  log_path: string;
  log_tail: string[];
  stderr_path: string;
  stderr_tail: string[];
  doctor_command: string;
}

export type EngineStatus =
  | { state: "connecting" }
  | { state: "connected"; engine_version: string; pid: number; protocol: string; reused: boolean }
  | { state: "restarting"; reason: string }
  | { state: "stopped" }
  | { state: "failed"; diagnostics: Diagnostics }
  | { state: "unavailable" }; // running in a browser, outside the desktop app

/** Calls `onChange` with the current status and every change; returns a function to stop. */
export async function watchEngine(onChange: (s: EngineStatus) => void): Promise<UnlistenFn> {
  if (!isTauri()) {
    onChange({ state: "unavailable" });
    return () => {};
  }
  // Listen first so no change is missed between the two calls.
  const unlisten = await listen<EngineStatus>("engine-status", (e) => onChange(e.payload));
  onChange(await invoke<EngineStatus>("engine_status"));
  return unlisten;
}
