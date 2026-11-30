// Generated from schemas/ipc/v1 by scripts/generate.mjs. Do not edit; run `pnpm generate:ipc`.

/**
 * 32 bytes as 64 lowercase hexadecimal characters.
 *
 * This interface was referenced by `IpcV1`'s JSON-Schema
 * via the `definition` "Hash32".
 */
export type Hash32 = string;
/**
 * A UUID in lowercase hyphenated form (UUIDv7 for VELTRIX IDs).
 *
 * This interface was referenced by `IpcV1`'s JSON-Schema
 * via the `definition` "Uuid".
 */
export type Uuid = string;
/**
 * UTC time, RFC 3339, e.g. 2026-11-30T09:12:03.104Z.
 *
 * This interface was referenced by `IpcV1`'s JSON-Schema
 * via the `definition` "Timestamp".
 */
export type Timestamp = string;
/**
 * Who is connecting; decides the allow-list (Engine Spec §4.3).
 *
 * This interface was referenced by `IpcV1`'s JSON-Schema
 * via the `definition` "ClientKind".
 */
export type ClientKind = "desktop" | "git-credential" | "trigger";
/**
 * major.minor, e.g. "1.0".
 *
 * This interface was referenced by `IpcV1`'s JSON-Schema
 * via the `definition` "ProtocolVersion".
 */
export type ProtocolVersion = string;
/**
 * Engine Spec §3.4.
 *
 * This interface was referenced by `IpcV1`'s JSON-Schema
 * via the `definition` "LifecycleState".
 */
export type LifecycleState = "starting" | "ready" | "draining" | "stopping";
/**
 * Codes the engine uses in protocol 1.0 so far.
 *
 * This interface was referenced by `IpcV1`'s JSON-Schema
 * via the `definition` "KnownErrorCode".
 */
export type KnownErrorCode =
  | "AUDIT_EXPORT_FAILED"
  | "AUTH_INVALID_TOKEN"
  | "DB_CORRUPT"
  | "DB_ERROR"
  | "DB_MIGRATION_FAILED"
  | "DB_SCHEMA_TOO_NEW"
  | "DB_UNAVAILABLE"
  | "ENGINE_DRAINING"
  | "ENGINE_INTERNAL"
  | "ENGINE_LOG_UNAVAILABLE"
  | "ENGINE_STARTING"
  | "ENGINE_STOPPING"
  | "PROTOCOL_FRAME_TOO_LARGE"
  | "PROTOCOL_HANDSHAKE_REQUIRED"
  | "PROTOCOL_INCOMPATIBLE"
  | "PROTOCOL_INVALID_PARAMS"
  | "PROTOCOL_INVALID_REQUEST"
  | "PROTOCOL_PARSE_ERROR"
  | "PROTOCOL_UNKNOWN_METHOD"
  | "VAULT_CORRUPT"
  | "VAULT_DECRYPT_FAILED"
  | "VAULT_KEYCHAIN_UNAVAILABLE"
  | "VAULT_NOT_OPENED";

/**
 * Generated from schemas/ipc/v1 by packages/ipc-types/scripts/generate.mjs. Do not edit.
 */
export interface IpcV1 {
  [k: string]: unknown | undefined;
}
/**
 * audit.export: params.
 *
 * This interface was referenced by `IpcV1`'s JSON-Schema
 * via the `definition` "AuditExportParams".
 */
export interface AuditExportParams {
  /**
   * Absolute path of a new file; never overwritten.
   */
  path: string;
}
/**
 * audit.export: result.
 *
 * This interface was referenced by `IpcV1`'s JSON-Schema
 * via the `definition` "AuditExportResult".
 */
export interface AuditExportResult {
  path: string;
  records: number;
  last_hash: Hash32 | null;
}
/**
 * audit.list: params.
 *
 * This interface was referenced by `IpcV1`'s JSON-Schema
 * via the `definition` "AuditListParams".
 */
export interface AuditListParams {
  after_seq?: number;
  limit?: number;
}
/**
 * audit.list: result.
 *
 * This interface was referenced by `IpcV1`'s JSON-Schema
 * via the `definition` "AuditListResult".
 */
export interface AuditListResult {
  records: AuditRecord[];
  next_after_seq: number | null;
}
/**
 * One audit record with its hashes (Engine Spec §14); also one line of an export.
 *
 * This interface was referenced by `IpcV1`'s JSON-Schema
 * via the `definition` "AuditRecord".
 */
export interface AuditRecord {
  seq: number;
  id: Uuid;
  ts: Timestamp;
  actor: string;
  action: string;
  subject_type: string | null;
  subject_id: Uuid | null;
  project_id: Uuid | null;
  correlation_id: Uuid | null;
  /**
   * Details; never secret values.
   */
  data: {};
  prev_hash: Hash32;
  hash: Hash32;
}
/**
 * audit.verify: params.
 *
 * This interface was referenced by `IpcV1`'s JSON-Schema
 * via the `definition` "AuditVerifyParams".
 */
export interface AuditVerifyParams {}
/**
 * audit.verify: result.
 *
 * This interface was referenced by `IpcV1`'s JSON-Schema
 * via the `definition` "AuditVerifyResult".
 */
export interface AuditVerifyResult {
  ok: boolean;
  checked: number;
  last_good_seq: number;
  from_checkpoint: number | null;
  first_broken: {
    seq: number;
    reason: "records_missing" | "prev_hash_mismatch" | "record_altered";
  } | null;
}
/**
 * engine.debug_logging: params.
 *
 * This interface was referenced by `IpcV1`'s JSON-Schema
 * via the `definition` "EngineDebugLoggingParams".
 */
export interface EngineDebugLoggingParams {
  enabled: boolean;
}
/**
 * engine.debug_logging: result.
 *
 * This interface was referenced by `IpcV1`'s JSON-Schema
 * via the `definition` "EngineDebugLoggingResult".
 */
export interface EngineDebugLoggingResult {
  level: "info" | "debug";
  debug_until: Timestamp | null;
}
/**
 * engine.hello: params.
 *
 * This interface was referenced by `IpcV1`'s JSON-Schema
 * via the `definition` "EngineHelloParams".
 */
export interface EngineHelloParams {
  token: string;
  client: ClientKind;
  client_version: string;
  protocol: ProtocolRange;
}
/**
 * This interface was referenced by `IpcV1`'s JSON-Schema
 * via the `definition` "ProtocolRange".
 */
export interface ProtocolRange {
  min: ProtocolVersion;
  max: ProtocolVersion;
}
/**
 * engine.hello: result.
 *
 * This interface was referenced by `IpcV1`'s JSON-Schema
 * via the `definition` "EngineHelloResult".
 */
export interface EngineHelloResult {
  protocol: ProtocolVersion;
  engine_version: string;
  state: LifecycleState;
  connection_id: Uuid;
  capabilities: string[];
}
/**
 * engine.shutdown: params.
 *
 * This interface was referenced by `IpcV1`'s JSON-Schema
 * via the `definition` "EngineShutdownParams".
 */
export interface EngineShutdownParams {
  mode: "drain" | "cancel";
}
/**
 * engine.shutdown: result.
 *
 * This interface was referenced by `IpcV1`'s JSON-Schema
 * via the `definition` "EngineShutdownResult".
 */
export interface EngineShutdownResult {
  state: LifecycleState;
}
/**
 * engine.status: params.
 *
 * This interface was referenced by `IpcV1`'s JSON-Schema
 * via the `definition` "EngineStatusParams".
 */
export interface EngineStatusParams {}
/**
 * engine.status: result.
 *
 * This interface was referenced by `IpcV1`'s JSON-Schema
 * via the `definition` "EngineStatusResult".
 */
export interface EngineStatusResult {
  state: LifecycleState;
  active_jobs: number;
  engine_version: string;
  protocol: ProtocolVersion;
  log_level: "info" | "debug";
  /**
   * Vault state (Engine Spec §10.4); missing_values when ready, code and message when unavailable.
   */
  vault: {
    state: "ready" | "unavailable";
    missing_values?: number;
    code?: string;
    message?: string;
  };
}
/**
 * The `error.data` of every failure. Clients ignore fields they don't know.
 *
 * This interface was referenced by `IpcV1`'s JSON-Schema
 * via the `definition` "ErrorData".
 */
export interface ErrorData {
  /**
   * Catalogue code, such as ENGINE_STARTING. See KnownErrorCode; new codes may appear in a minor version.
   */
  code: string;
  message: string;
  retryable: boolean;
  details?: {};
  state?: LifecycleState;
  engine?: ProtocolRange;
}
/**
 * The envelope every event will use.
 *
 * This interface was referenced by `IpcV1`'s JSON-Schema
 * via the `definition` "Event".
 */
export interface Event {
  topic: string;
  seq: number;
  data: {};
}
/**
 * This interface was referenced by `IpcV1`'s JSON-Schema
 * via the `definition` "RpcError".
 */
export interface RpcError {
  /**
   * JSON-RPC code: -32700/-32600/-32601/-32602/-32603 or -32000 for VELTRIX errors.
   */
  code: number;
  message: string;
  data: ErrorData;
}
