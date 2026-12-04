import type { Method, MethodTypes, RequestMeta, RpcError } from "@veltrix/ipc-types";
import { COMMANDS, type Transport } from "./transport";

/**
 * Methods the page may call. The core answers confirmations itself and does the handshake,
 * and events go through {@link EventsClient}, whose connection reads them.
 */
export type PageMethod = Exclude<Method, `approval.${string}` | "engine.hello" | `events.${string}`>;

/** What the page may put in `meta`. A confirmation token never comes from the page. */
export type PageMeta = Omit<RequestMeta, "confirmation_token">;

/** An engine operation failed; `code` is the catalogue code (`data.code`). */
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

/** Turns what a core command rejected with into an {@link EngineError}. */
export function engineError(e: unknown): EngineError {
  if (e instanceof EngineError) return e;
  if (e && typeof e === "object" && "message" in e) return new EngineError(e as RpcError);
  return new EngineError({ code: -32603, message: String(e) } as RpcError);
}

/**
 * Calls an engine operation through the core. If it needs confirmation, the core asks the
 * user in a native dialog and the promise settles with the final result, or rejects with
 * `CONFIRM_DECLINED`.
 */
export async function call<M extends PageMethod>(
  transport: Transport,
  method: M,
  input: MethodTypes[M]["input"],
  meta?: PageMeta,
): Promise<MethodTypes[M]["result"]> {
  try {
    return await transport.invoke<MethodTypes[M]["result"]>(COMMANDS.call, { method, input, meta });
  } catch (e) {
    throw engineError(e);
  }
}

/**
 * Asks the core to open an `https:` link in the default browser. The core shows the whole
 * URL in a native dialog first; resolves `true` if the user opened it, `false` if they
 * cancelled. Rejects with `LINK_NOT_ALLOWED` (not https:, or credentials in it),
 * `LINK_OPEN_FAILED`, or `CONFIRM_PENDING` / `CONFIRM_COOLDOWN` when another dialog is open
 * or several were cancelled.
 */
export async function openExternal(transport: Transport, url: string): Promise<boolean> {
  try {
    const r = await transport.invoke<{ opened: boolean }>(COMMANDS.openExternal, { url });
    return r.opened;
  } catch (e) {
    throw engineError(e);
  }
}

/**
 * Asks the core to start the engine again after it stopped or couldn't be started. Resolves
 * `true` if it did, `false` if the engine was already running or starting.
 */
export async function restartEngine(transport: Transport): Promise<boolean> {
  try {
    const r = await transport.invoke<{ restarted: boolean }>(COMMANDS.restart, {});
    return r.restarted;
  } catch (e) {
    throw engineError(e);
  }
}

/** What exporting the audit log did: nothing if the user cancelled the Save dialog. */
export type AuditExport =
  | { exported: false }
  | { exported: true; path: string; records: number; last_hash: string | null };

/**
 * Exports the audit log (E09-11): the core shows the system Save dialog, suggesting
 * `fileName` (letters, digits, `.`, `-`, `_`, ending in `.jsonl`), then runs `audit.export`
 * there. The page never names the path. Rejects like an engine call (`AUDIT_EXPORT_FAILED`,
 * or `CONFIRM_PENDING` while another dialog is open).
 */
export async function exportAudit(transport: Transport, fileName: string): Promise<AuditExport> {
  try {
    return await transport.invoke<AuditExport>(COMMANDS.exportAudit, { fileName });
  } catch (e) {
    throw engineError(e);
  }
}

/** Whether this device can authenticate the user (Touch ID or password, Windows Hello, polkit). */
export interface DeviceAuthSupport {
  supported: boolean;
  /** `local_authentication` (macOS), `windows_hello`, `polkit` (Linux) or `none`. */
  method: "local_authentication" | "windows_hello" | "polkit" | "none";
  /** Why not, in the OS's terms (for Diagnostics); empty when supported. */
  reason: string;
}

/**
 * Asks the core whether high-risk confirmations will also ask the user to authenticate to
 * the device. Nothing is shown to the user.
 */
export async function deviceAuthStatus(transport: Transport): Promise<DeviceAuthSupport> {
  try {
    return await transport.invoke<DeviceAuthSupport>(COMMANDS.deviceAuth, {});
  } catch (e) {
    throw engineError(e);
  }
}
