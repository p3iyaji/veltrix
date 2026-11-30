// The engine as the Tauri core reports it (Engine Spec §3.3, §3.6). Mirrors
// `veltrix_core::launcher::Status`; generated types replace this in E04-04.
import { invoke, isTauri } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import type { Method, MethodTypes, RequestMeta, RpcError } from "@veltrix/ipc-types";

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

/** Methods the page may call: the core answers confirmations itself and does the handshake. */
export type PageMethod = Exclude<Method, `approval.${string}` | "engine.hello">;

/** What the page may put in `meta`. A confirmation token never comes from the page. */
export type PageMeta = Omit<RequestMeta, "confirmation_token">;

/** An engine operation failed; `error.data.code` is the catalogue code. */
export class EngineError extends Error {
  readonly error: RpcError;

  constructor(error: RpcError) {
    super(error.data?.message ?? error.message);
    this.name = "EngineError";
    this.error = error;
  }

  get code(): string {
    return this.error.data?.code ?? "";
  }
}

/**
 * Calls an engine operation through the Tauri core (Engine Spec §4.11, E04-09). If the
 * operation needs confirmation, the core asks the user in a native dialog and the promise
 * settles with the final result, or rejects with `CONFIRM_DECLINED`.
 */
export async function callEngine<M extends PageMethod>(
  method: M,
  input: MethodTypes[M]["input"],
  meta?: PageMeta,
): Promise<MethodTypes[M]["result"]> {
  try {
    return await invoke<MethodTypes[M]["result"]>("engine_call", { method, input, meta });
  } catch (e) {
    throw new EngineError(e as RpcError);
  }
}
