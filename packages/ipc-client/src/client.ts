import type { Method, MethodTypes, RequestMeta, RpcError } from "@veltrix/ipc-types";
import { COMMANDS, EVENTS, type Transport } from "./transport";

/**
 * Methods the page may call. The core answers confirmations itself (`approval.confirm`,
 * `approval.reject`) and does the handshake,
 * and events go through {@link EventsClient}, whose connection reads them.
 */
export type PageMethod = Exclude<
  Method,
  // The read-only queue is the one `approval.*` method the page calls (E24-02).
  Exclude<Extract<Method, `approval.${string}`>, "approval.list"> | "engine.hello" | `events.${string}`
>;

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

/** The update channels (the `update_channel` setting). */
export type UpdateChannel = "stable" | "beta";

/** What `update_check` found (E10-04). */
export interface UpdateCheck {
  /** Whether this build can update itself; development builds have no update key. */
  configured: boolean;
  available: boolean;
  current: string;
  version: string | null;
  notes: string | null;
  /** When the update was published (RFC 3339). */
  date: string | null;
}

/** How an install is going: `downloading` (with bytes), `draining` (jobs finishing), `installing`. */
export type UpdateProgress =
  | { stage: "downloading"; received: number; total: number | null }
  | { stage: "draining" }
  | { stage: "installing" };

/** Looks for a newer, signed version on `channel` without downloading it. */
export async function updateCheck(transport: Transport, channel: UpdateChannel): Promise<UpdateCheck> {
  try {
    return await transport.invoke<UpdateCheck>(COMMANDS.updateCheck, { channel });
  } catch (e) {
    throw engineError(e);
  }
}

/**
 * Downloads and verifies the update on `channel`, lets the engine finish its jobs, installs it
 * and restarts the app; the promise only settles if something fails (`UPDATE_FAILED`,
 * `UPDATE_NONE`, `UPDATE_NOT_CONFIGURED`). Progress arrives through {@link onUpdateProgress}.
 */
export async function updateInstall(transport: Transport, channel: UpdateChannel): Promise<void> {
  try {
    await transport.invoke(COMMANDS.updateInstall, { channel });
  } catch (e) {
    throw engineError(e);
  }
}

/** Follows an install's progress; resolves to a function that stops following. */
export function onUpdateProgress(transport: Transport, handler: (p: UpdateProgress) => void): Promise<() => void> {
  return transport.listen<UpdateProgress>(EVENTS.updateProgress, handler);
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

/** What exporting a job's log did: nothing if the user cancelled the Save dialog. */
export type LogExport =
  | { exported: false }
  | { exported: true; path: string; lines: number; truncated: boolean };

/**
 * Exports job `jobId`'s log (E22-03): the core shows the system Save dialog, suggesting
 * `fileName` (letters, digits, `.`, `-`, `_`, ending in `.log`), then runs `logs.export` there.
 * The page never names the path.
 */
export async function exportLog(transport: Transport, jobId: string, fileName: string): Promise<LogExport> {
  try {
    return await transport.invoke<LogExport>(COMMANDS.exportLog, { jobId, fileName });
  } catch (e) {
    throw engineError(e);
  }
}

export type SbomExport = { exported: false } | { exported: true; path: string; bytes: number };

/**
 * Exports release `rid`'s SBOM (E28-01): the core shows the system Save dialog, then runs
 * `release.sbom.export` there for project `projectId`. The page never names the path.
 */
export async function exportSbom(transport: Transport, projectId: string, rid: string): Promise<SbomExport> {
  try {
    return await transport.invoke<SbomExport>(COMMANDS.exportSbom, { projectId, rid });
  } catch (e) {
    throw engineError(e);
  }
}

/** What importing a server key did: nothing if the user cancelled the Open dialog. */
export type ServerKeyImport =
  | { imported: false }
  | { imported: true; key: { credential_id: string; public_key: string; fingerprint: string; key_type: string } };

/**
 * Imports a private key for server `serverId` (E25-03): the core shows the system Open dialog,
 * reads the file and passes it to `server.key.import`, so the page never holds the key.
 * `passphrase` (for an encrypted key) is used once and never kept.
 */
export async function importServerKey(
  transport: Transport,
  serverId: string,
  passphrase?: string,
  replace = false,
): Promise<ServerKeyImport> {
  try {
    return await transport.invoke<ServerKeyImport>(COMMANDS.importServerKey, { serverId, passphrase, replace });
  } catch (e) {
    throw engineError(e);
  }
}

/**
 * Shows the system folder picker (E11-02): the folder the user chose, or `null` if they
 * cancelled. The core shows it, so the page needs no dialog or file-system permission. Rejects
 * like an engine call (`CONFIRM_PENDING` while another dialog is open).
 */
export async function pickFolder(transport: Transport): Promise<string | null> {
  try {
    return (await transport.invoke<{ path: string | null }>(COMMANDS.pickFolder, {})).path;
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
