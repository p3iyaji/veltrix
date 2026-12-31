// Generated from schemas/ipc/v1 by scripts/generate.mjs. Do not edit; run `pnpm generate:ipc`.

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
 * 32 bytes as 64 lowercase hexadecimal characters.
 *
 * This interface was referenced by `IpcV1`'s JSON-Schema
 * via the `definition` "Hash32".
 */
export type Hash32 = string;
/**
 * Job state (Engine Spec §7.2).
 *
 * This interface was referenced by `IpcV1`'s JSON-Schema
 * via the `definition` "JobState".
 */
export type JobState =
  | "queued"
  | "preparing"
  | "running"
  | "waiting_approval"
  | "cancelling"
  | "succeeded"
  | "failed"
  | "timed_out"
  | "cancelled"
  | "skipped"
  | "interrupted";
/**
 * Who is connecting; decides the allow-list (Engine Spec §4.3).
 *
 * This interface was referenced by `IpcV1`'s JSON-Schema
 * via the `definition` "ClientKind".
 */
export type ClientKind = "desktop" | "git-credential" | "trigger";
/**
 * A check's status, as readiness's; not run is never passed (Catalogue Spec §15).
 *
 * This interface was referenced by `IpcV1`'s JSON-Schema
 * via the `definition` "CompatStatus".
 */
export type CompatStatus = "passed" | "failed" | "warning" | "not_run" | "unknown";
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
 * engine, or job/<id>, run/<id>, deployment/<id>, project/<id> (UUIDs).
 *
 * This interface was referenced by `IpcV1`'s JSON-Schema
 * via the `definition` "Topic".
 */
export type Topic = string;
/**
 * Every code in schemas/ipc/error-catalogue.json. New codes may appear in a minor version.
 *
 * This interface was referenced by `IpcV1`'s JSON-Schema
 * via the `definition` "KnownErrorCode".
 */
export type KnownErrorCode =
  | "APPROVAL_ALREADY_DECIDED"
  | "APPROVAL_EXPIRED"
  | "APPROVAL_INVALIDATED"
  | "APPROVAL_NOT_APPROVED"
  | "APPROVAL_NOT_FOUND"
  | "AUDIT_EXPORT_FAILED"
  | "AUTH_CLIENT_NOT_ALLOWED"
  | "AUTH_INVALID_TOKEN"
  | "AUTH_PEER_MISMATCH"
  | "CACHE_IN_USE"
  | "CATALOGUE_INVALID"
  | "CATALOGUE_IO"
  | "CATALOGUE_ROLLBACK"
  | "CATALOGUE_TOO_NEW"
  | "CATALOGUE_UNTRUSTED"
  | "CHANGE_PLAN_INVALIDATED"
  | "CHANGE_PLAN_NOT_APPLICABLE"
  | "CHANGE_PLAN_NOT_APPROVED"
  | "CHANGE_PLAN_NOT_FOUND"
  | "CHANGE_PLAN_NOT_PROPOSED"
  | "CHANGE_PLAN_PARAM_INVALID"
  | "CHANGE_PLAN_TEMPLATE_UNKNOWN"
  | "COMPAT_NOT_CONFIGURED"
  | "COMPAT_NO_CATALOGUE"
  | "COMPAT_REPORT_NOT_FOUND"
  | "COMPAT_TARGET_UNKNOWN"
  | "COMPAT_VERSION_INVALID"
  | "CONFIRM_COOLDOWN"
  | "CONFIRM_DECLINED"
  | "CONFIRM_EXPIRED"
  | "CONFIRM_MISMATCH"
  | "CONFIRM_PENDING"
  | "CONFIRM_REQUIRED"
  | "DB_BUSY"
  | "DB_CORRUPT"
  | "DB_ERROR"
  | "DB_MIGRATION_FAILED"
  | "DB_SCHEMA_TOO_NEW"
  | "DB_UNAVAILABLE"
  | "DEPLOY_APPROVAL_EXPIRED"
  | "DEPLOY_DIGEST_MISMATCH"
  | "DEPLOY_ENVIRONMENT_BUSY"
  | "DEPLOY_FILES_INVALID"
  | "DEPLOY_HEALTH_FAILED"
  | "DEPLOY_METHOD_NOT_READY"
  | "DEPLOY_NOT_AWAITING_APPROVAL"
  | "DEPLOY_NOT_AWAITING_TAKEOVER"
  | "DEPLOY_NOT_FOUND"
  | "DEPLOY_POLICY_BLOCKED"
  | "DEPLOY_RECOVERY_FAILED"
  | "DEPLOY_REJECTED"
  | "DEPLOY_RELEASE_RUNNING"
  | "DEPLOY_SERVER_NOT_READY"
  | "DEPLOY_SERVICE_UNHEALTHY"
  | "DISCOVERY_ANSWERS_INCOMPLETE"
  | "DISCOVERY_BUN_UNSUPPORTED"
  | "DISCOVERY_CSRF_RENAMED"
  | "DISCOVERY_NEXT_STANDALONE_MISSING"
  | "DISCOVERY_NOTE"
  | "DISCOVERY_NOT_RUN"
  | "DISCOVERY_NO_GIT"
  | "DISCOVERY_NO_LOCKFILE"
  | "DISCOVERY_OCTANE_UNSUPPORTED"
  | "DISCOVERY_PARTIAL"
  | "DISCOVERY_RESULT_CHANGED"
  | "DISCOVERY_TRUST_PROXIES_MISSING"
  | "DISCOVERY_UNSUPPORTED"
  | "ENGINE_DRAINING"
  | "ENGINE_INTERNAL"
  | "ENGINE_LOG_UNAVAILABLE"
  | "ENGINE_STARTING"
  | "ENGINE_STOPPING"
  | "ENGINE_UNAVAILABLE"
  | "ENVIRONMENT_TARGET_UNBOUND"
  | "GIT_AUTH_FAILED"
  | "GIT_CONFIG_CHANGED"
  | "GIT_CONFLICT"
  | "GIT_FAILED"
  | "GIT_IDENTITY_MISSING"
  | "GIT_INVALID_PATH"
  | "GIT_INVALID_REF"
  | "GIT_NOT_A_REPOSITORY"
  | "GIT_NOT_INSTALLED"
  | "GIT_REPO_UNTRUSTED"
  | "GIT_TOO_OLD"
  | "JOB_ARCHIVE_FAILED"
  | "JOB_ARCHIVE_REFUSED"
  | "JOB_CANCELLED"
  | "JOB_LOG_UNAVAILABLE"
  | "JOB_NOT_FOUND"
  | "JOB_TIMEOUT"
  | "LINK_NOT_ALLOWED"
  | "LINK_OPEN_FAILED"
  | "LOCK_HELD"
  | "LOCK_LOST"
  | "LOCK_STALE"
  | "PIPELINE_GATE_EXPIRED"
  | "PIPELINE_GATE_NOT_WAITING"
  | "PIPELINE_GATE_REJECTED"
  | "PIPELINE_GATE_SELF_APPROVAL"
  | "PIPELINE_RERUN_NOTHING_FAILED"
  | "PIPELINE_RUN_ACTIVE"
  | "PIPELINE_RUN_FAILED"
  | "PIPELINE_RUN_NOT_FOUND"
  | "PIPELINE_STEP_FAILED"
  | "PROJECT_ARCHIVED"
  | "PROJECT_BUSY"
  | "PROJECT_EXISTS"
  | "PROJECT_FOLDER_NOT_FOUND"
  | "PROJECT_HAS_HISTORY"
  | "PROJECT_NAME_MISMATCH"
  | "PROJECT_NOT_ARCHIVED"
  | "PROJECT_NOT_FOUND"
  | "PROJECT_NOT_IN_REPOSITORY"
  | "PROJECT_WORKSPACE_ARCHIVED"
  | "PROTOCOL_FRAME_TOO_LARGE"
  | "PROTOCOL_HANDSHAKE_REQUIRED"
  | "PROTOCOL_INCOMPATIBLE"
  | "PROTOCOL_INVALID_PARAMS"
  | "PROTOCOL_INVALID_REQUEST"
  | "PROTOCOL_PARSE_ERROR"
  | "PROTOCOL_UNKNOWN_METHOD"
  | "RELEASE_NOT_FOUND"
  | "RELEASE_SBOM_UNAVAILABLE"
  | "REMOTE_ACTION_FAILED"
  | "REMOTE_ACTION_INVALID"
  | "REMOTE_ACTION_NOT_APPROVED"
  | "REMOTE_ACTION_UNKNOWN"
  | "RUNTIME_API_TOO_OLD"
  | "RUNTIME_BUILD_FAILED"
  | "RUNTIME_CAPABILITY_MISSING"
  | "RUNTIME_DNS_LEAK"
  | "RUNTIME_ENDPOINT_UNSUPPORTED"
  | "RUNTIME_IMAGE_DIGEST_MISMATCH"
  | "RUNTIME_IMAGE_PULL_FAILED"
  | "RUNTIME_IMAGE_SAVE_FAILED"
  | "RUNTIME_NOT_FOUND"
  | "RUNTIME_PROFILE_REFUSED"
  | "RUNTIME_SERVICE_UNHEALTHY"
  | "SERVER_IN_USE"
  | "SERVER_KEY_EXISTS"
  | "SERVER_KEY_MISSING"
  | "SERVER_LABEL_TAKEN"
  | "SERVER_NOT_FOUND"
  | "SERVER_NOT_INSPECTED"
  | "SERVER_NO_LOGIN_USER"
  | "SSH_AUTH_FAILED"
  | "SSH_HOSTKEY_CHANGED"
  | "SSH_HOSTKEY_MISMATCH"
  | "SSH_HOSTKEY_UNKNOWN"
  | "SSH_KEY_PASSPHRASE"
  | "SSH_KEY_REFUSED"
  | "SSH_PERMISSION_DENIED"
  | "SSH_UNREACHABLE"
  | "STATE_INTERRUPTED"
  | "STATE_INVALID_TRANSITION"
  | "TRANSFER_CHECKSUM_MISMATCH"
  | "TRANSFER_DISK_SPACE"
  | "TRANSFER_IMAGE_MISMATCH"
  | "TRANSFER_PLATFORM_MISMATCH"
  | "TRANSFER_STALLED"
  | "TRANSFER_UNSUPPORTED"
  | "UPDATE_FAILED"
  | "UPDATE_NONE"
  | "UPDATE_NOT_CONFIGURED"
  | "VALIDATION_CONFIG_DRIFT"
  | "VALIDATION_CONFIG_INVALID"
  | "VALIDATION_PIPELINE"
  | "VALIDATION_SCHEMA"
  | "VAULT_CORRUPT"
  | "VAULT_DECRYPT_FAILED"
  | "VAULT_KEYCHAIN_UNAVAILABLE"
  | "VAULT_LOCKED"
  | "VAULT_NOT_OPENED"
  | "VAULT_SECRET_MISSING"
  | "WORKSPACE_LAST"
  | "WORKSPACE_NAME_TAKEN"
  | "WORKSPACE_NOT_EMPTY"
  | "WORKSPACE_NOT_FOUND";
/**
 * Permission class, fixed per operation (Engine Spec §4.11, §4.12).
 *
 * This interface was referenced by `IpcV1`'s JSON-Schema
 * via the `definition` "OperationClass".
 */
export type OperationClass =
  "read" | "local-exec" | "repo-write" | "secret-write" | "remote-read" | "remote-change" | "high-risk";

/**
 * Generated from schemas/ipc/v1 by packages/ipc-types/scripts/generate.mjs. Do not edit.
 */
export interface IpcV1 {
  [k: string]: unknown | undefined;
}
/**
 * approval.confirm: input.
 *
 * This interface was referenced by `IpcV1`'s JSON-Schema
 * via the `definition` "ApprovalConfirmInput".
 */
export interface ApprovalConfirmInput {
  challenge_id: Uuid;
}
/**
 * approval.confirm: result.
 *
 * This interface was referenced by `IpcV1`'s JSON-Schema
 * via the `definition` "ApprovalConfirmResult".
 */
export interface ApprovalConfirmResult {
  confirmation_token: string;
  expires_at: Timestamp;
}
/**
 * approval.list: input.
 *
 * This interface was referenced by `IpcV1`'s JSON-Schema
 * via the `definition` "ApprovalListInput".
 */
export interface ApprovalListInput {}
/**
 * approval.list: result.
 *
 * This interface was referenced by `IpcV1`'s JSON-Schema
 * via the `definition` "ApprovalListResult".
 */
export interface ApprovalListResult {
  count: number;
  items: {
    kind: "pipeline_gate" | "config_review";
    project_id: string;
    project_name: string;
    requested_at: string;
    expires_at: string | null;
    approval_id: string | null;
    run_id: string | null;
    run_number: number | null;
    stage_id: string | null;
    stage_name: string | null;
    instructions: string | null;
    self_approval: string | null;
    commit: string;
    ref: string | null;
    config_hash: string | null;
    runs: {
      run_id: string;
      number: number;
    }[];
  }[];
}
/**
 * approval.reject: input.
 *
 * This interface was referenced by `IpcV1`'s JSON-Schema
 * via the `definition` "ApprovalRejectInput".
 */
export interface ApprovalRejectInput {
  challenge_id: Uuid;
}
/**
 * approval.reject: result.
 *
 * This interface was referenced by `IpcV1`'s JSON-Schema
 * via the `definition` "ApprovalRejectResult".
 */
export interface ApprovalRejectResult {
  challenge_id: Uuid;
}
/**
 * audit.export: input.
 *
 * This interface was referenced by `IpcV1`'s JSON-Schema
 * via the `definition` "AuditExportInput".
 */
export interface AuditExportInput {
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
 * audit.list: input.
 *
 * This interface was referenced by `IpcV1`'s JSON-Schema
 * via the `definition` "AuditListInput".
 */
export interface AuditListInput {
  /**
   * asc only: records after this seq.
   */
  after_seq?: number;
  limit?: number;
  /**
   * asc: oldest first, paged with after_seq. desc: newest first, paged with before_seq.
   */
  order?: "asc" | "desc";
  /**
   * desc only: records before this seq.
   */
  before_seq?: number;
  /**
   * Records whose action starts with this, e.g. settings. or deploy.start.
   */
  action?: string;
  project_id?: Uuid;
  correlation_id?: Uuid;
  /**
   * UTC time, RFC 3339, e.g. 2026-11-30T09:12:03.104Z.
   */
  from?: string;
  /**
   * UTC time, RFC 3339, e.g. 2026-11-30T09:12:03.104Z.
   */
  to?: string;
}
/**
 * audit.list: result.
 *
 * This interface was referenced by `IpcV1`'s JSON-Schema
 * via the `definition` "AuditListResult".
 */
export interface AuditListResult {
  records: AuditRecord[];
  /**
   * asc: the after_seq for the next page.
   */
  next_after_seq: number | null;
  /**
   * desc: the before_seq for the next page.
   */
  next_before_seq: number | null;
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
 * audit.verify: input.
 *
 * This interface was referenced by `IpcV1`'s JSON-Schema
 * via the `definition` "AuditVerifyInput".
 */
export interface AuditVerifyInput {}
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
 * One entry of schemas/ipc/error-catalogue.json (Engine Spec §4.6, UX §11.2).
 *
 * This interface was referenced by `IpcV1`'s JSON-Schema
 * via the `definition` "CatalogueEntry".
 */
export interface CatalogueEntry {
  rpc_code: number;
  retryable: boolean;
  explanation_id: string;
  /**
   * What happened.
   */
  title: string;
  /**
   * Why, in one sentence.
   */
  why: string;
  /**
   * The primary fix.
   */
  fix: string;
}
/**
 * catalogue.get: input.
 *
 * This interface was referenced by `IpcV1`'s JSON-Schema
 * via the `definition` "CatalogueGetInput".
 */
export interface CatalogueGetInput {}
/**
 * catalogue.get: result.
 *
 * This interface was referenced by `IpcV1`'s JSON-Schema
 * via the `definition` "CatalogueGetResult".
 */
export interface CatalogueGetResult {
  head: null | {
    /**
     * YYYY.MM.N
     */
    version: string;
    sequence: number;
    published_at: Timestamp;
    expires_at: Timestamp;
    expired: boolean;
    /**
     * baseline: shipped with VELTRIX; download: fetched later.
     */
    source: "baseline" | "download";
  };
}
/**
 * changeplan.apply: input.
 *
 * This interface was referenced by `IpcV1`'s JSON-Schema
 * via the `definition` "ChangeplanApplyInput".
 */
export interface ChangeplanApplyInput {
  plan_id: string;
  sudo_password?: string;
}
/**
 * changeplan.apply: result.
 *
 * This interface was referenced by `IpcV1`'s JSON-Schema
 * via the `definition` "ChangeplanApplyResult".
 */
export interface ChangeplanApplyResult {
  job_id: Uuid;
  state: JobState;
  stream: string;
}
/**
 * changeplan.approve: input.
 *
 * This interface was referenced by `IpcV1`'s JSON-Schema
 * via the `definition` "ChangeplanApproveInput".
 */
export interface ChangeplanApproveInput {
  plan_id: string;
}
/**
 * changeplan.approve: result.
 *
 * This interface was referenced by `IpcV1`'s JSON-Schema
 * via the `definition` "ChangeplanApproveResult".
 */
export interface ChangeplanApproveResult {
  plan_id: string;
  server_id: string;
  template: string;
  purpose: string;
  based_on_inspection_hash: string;
  plan_hash: string;
  state: "draft" | "proposed" | "approved" | "applying" | "applied" | "failed" | "rejected" | "expired" | "invalidated";
  approval: {
    approval_id: string;
    state: string;
    expires_at: string | null;
  } | null;
  steps: {
    step_id: string;
    seq: number;
    key: string;
    description: string;
    action: string;
    params: {};
    commands_preview: string[];
    privileged: boolean;
    risk: "low" | "medium" | "high";
    reverse: string | null;
    outcome: ("already_satisfied" | "succeeded" | "failed" | "reversed") | null;
    detail: {} | null;
  }[];
}
/**
 * changeplan.create: input.
 *
 * This interface was referenced by `IpcV1`'s JSON-Schema
 * via the `definition` "ChangeplanCreateInput".
 */
export interface ChangeplanCreateInput {
  server_id: string;
  template: string;
  params?: {};
}
/**
 * changeplan.create: result.
 *
 * This interface was referenced by `IpcV1`'s JSON-Schema
 * via the `definition` "ChangeplanCreateResult".
 */
export interface ChangeplanCreateResult {
  plan_id: string;
  server_id: string;
  template: string;
  purpose: string;
  based_on_inspection_hash: string;
  plan_hash: string;
  state: "draft" | "proposed" | "approved" | "applying" | "applied" | "failed" | "rejected" | "expired" | "invalidated";
  approval: {
    approval_id: string;
    state: string;
    expires_at: string | null;
  } | null;
  steps: {
    step_id: string;
    seq: number;
    key: string;
    description: string;
    action: string;
    params: {};
    commands_preview: string[];
    privileged: boolean;
    risk: "low" | "medium" | "high";
    reverse: string | null;
    outcome: ("already_satisfied" | "succeeded" | "failed" | "reversed") | null;
    detail: {} | null;
  }[];
}
/**
 * changeplan.get: input.
 *
 * This interface was referenced by `IpcV1`'s JSON-Schema
 * via the `definition` "ChangeplanGetInput".
 */
export interface ChangeplanGetInput {
  plan_id: string;
}
/**
 * changeplan.get: result.
 *
 * This interface was referenced by `IpcV1`'s JSON-Schema
 * via the `definition` "ChangeplanGetResult".
 */
export interface ChangeplanGetResult {
  plan_id: string;
  server_id: string;
  template: string;
  purpose: string;
  based_on_inspection_hash: string;
  plan_hash: string;
  state: "draft" | "proposed" | "approved" | "applying" | "applied" | "failed" | "rejected" | "expired" | "invalidated";
  approval: {
    approval_id: string;
    state: string;
    expires_at: string | null;
  } | null;
  steps: {
    step_id: string;
    seq: number;
    key: string;
    description: string;
    action: string;
    params: {};
    commands_preview: string[];
    privileged: boolean;
    risk: "low" | "medium" | "high";
    reverse: string | null;
    outcome: ("already_satisfied" | "succeeded" | "failed" | "reversed") | null;
    detail: {} | null;
  }[];
}
/**
 * changeplan.list: input.
 *
 * This interface was referenced by `IpcV1`'s JSON-Schema
 * via the `definition` "ChangeplanListInput".
 */
export interface ChangeplanListInput {
  server_id: string;
}
/**
 * changeplan.list: result.
 *
 * This interface was referenced by `IpcV1`'s JSON-Schema
 * via the `definition` "ChangeplanListResult".
 */
export interface ChangeplanListResult {
  plans: {
    plan_id: string;
    server_id: string;
    template: string;
    purpose: string;
    based_on_inspection_hash: string;
    plan_hash: string;
    state:
      "draft" | "proposed" | "approved" | "applying" | "applied" | "failed" | "rejected" | "expired" | "invalidated";
    approval: {
      approval_id: string;
      state: string;
      expires_at: string | null;
    } | null;
    steps: {
      step_id: string;
      seq: number;
      key: string;
      description: string;
      action: string;
      params: {};
      commands_preview: string[];
      privileged: boolean;
      risk: "low" | "medium" | "high";
      reverse: string | null;
      outcome: ("already_satisfied" | "succeeded" | "failed" | "reversed") | null;
      detail: {} | null;
    }[];
  }[];
}
/**
 * changeplan.reject: input.
 *
 * This interface was referenced by `IpcV1`'s JSON-Schema
 * via the `definition` "ChangeplanRejectInput".
 */
export interface ChangeplanRejectInput {
  plan_id: string;
}
/**
 * changeplan.reject: result.
 *
 * This interface was referenced by `IpcV1`'s JSON-Schema
 * via the `definition` "ChangeplanRejectResult".
 */
export interface ChangeplanRejectResult {
  plan_id: string;
  server_id: string;
  template: string;
  purpose: string;
  based_on_inspection_hash: string;
  plan_hash: string;
  state: "draft" | "proposed" | "approved" | "applying" | "applied" | "failed" | "rejected" | "expired" | "invalidated";
  approval: {
    approval_id: string;
    state: string;
    expires_at: string | null;
  } | null;
  steps: {
    step_id: string;
    seq: number;
    key: string;
    description: string;
    action: string;
    params: {};
    commands_preview: string[];
    privileged: boolean;
    risk: "low" | "medium" | "high";
    reverse: string | null;
    outcome: ("already_satisfied" | "succeeded" | "failed" | "reversed") | null;
    detail: {} | null;
  }[];
}
/**
 * changeplan.templates: input.
 *
 * This interface was referenced by `IpcV1`'s JSON-Schema
 * via the `definition` "ChangeplanTemplatesInput".
 */
export interface ChangeplanTemplatesInput {
  server_id: string;
}
/**
 * changeplan.templates: result.
 *
 * This interface was referenced by `IpcV1`'s JSON-Schema
 * via the `definition` "ChangeplanTemplatesResult".
 */
export interface ChangeplanTemplatesResult {
  inspected: boolean;
  next: string | null;
  templates: {
    name: string;
    version: string;
    purpose: string;
    applicable: boolean;
    reason: string | null;
    done: boolean;
  }[];
}
/**
 * One compatibility check (Catalogue Spec §15): L1-001…013, a known issue L1-1xx, or a Level 2 step L2-*.
 *
 * This interface was referenced by `IpcV1`'s JSON-Schema
 * via the `definition` "CompatCheck".
 */
export interface CompatCheck {
  id: string;
  status: CompatStatus;
  message: string;
  /**
   * What the check found: files, packages, constraints, log lines.
   */
  evidence?: {
    [k: string]: unknown | undefined;
  };
  explanation_id: string;
  /**
   * A suggested fix, when there is one.
   */
  fix?: {};
}
/**
 * compat.check: input.
 *
 * This interface was referenced by `IpcV1`'s JSON-Schema
 * via the `definition` "CompatCheckInput".
 */
export interface CompatCheckInput {}
/**
 * compat.check: result.
 *
 * This interface was referenced by `IpcV1`'s JSON-Schema
 * via the `definition` "CompatCheckResult".
 */
export interface CompatCheckResult {
  report: CompatReport;
}
/**
 * A stored compatibility report (Catalogue Spec §15; E19-04).
 *
 * This interface was referenced by `IpcV1`'s JSON-Schema
 * via the `definition` "CompatReport".
 */
export interface CompatReport {
  id: Uuid;
  level: 1 | 2;
  /**
   * The commit judged; null when Level 1 judged a folder with uncommitted changes.
   */
  commit: string | null;
  catalogue_version: string;
  /**
   * The versions judged: php, node and each service's name.
   */
  targets: {
    [k: string]: string | undefined;
  };
  summary: CompatSummary;
  checks: CompatCheck[];
  /**
   * SHA-256 over project.json, dependencies.json and pipeline.json.
   */
  config_hash: string;
  /**
   * The Level 2 job that made it.
   */
  job_id: Uuid | null;
  created_at: Timestamp;
  /**
   * Level 2: what it doesn't prove (§13.3).
   */
  limits?: string[];
}
/**
 * This interface was referenced by `IpcV1`'s JSON-Schema
 * via the `definition` "CompatSummary".
 */
export interface CompatSummary {
  passed: number;
  failed: number;
  warning: number;
  not_run: number;
  unknown: number;
}
/**
 * compat.report.get: input.
 *
 * This interface was referenced by `IpcV1`'s JSON-Schema
 * via the `definition` "CompatReportGetInput".
 */
export interface CompatReportGetInput {
  report_id?: Uuid;
  level?: 1 | 2;
}
/**
 * compat.report.get: result.
 *
 * This interface was referenced by `IpcV1`'s JSON-Schema
 * via the `definition` "CompatReportGetResult".
 */
export interface CompatReportGetResult {
  report: CompatReport;
}
/**
 * compat.report.list: input.
 *
 * This interface was referenced by `IpcV1`'s JSON-Schema
 * via the `definition` "CompatReportListInput".
 */
export interface CompatReportListInput {
  level?: 1 | 2;
  limit?: number;
}
/**
 * compat.report.list: result.
 *
 * This interface was referenced by `IpcV1`'s JSON-Schema
 * via the `definition` "CompatReportListResult".
 */
export interface CompatReportListResult {
  reports: CompatReportSummary[];
}
/**
 * A stored report without its checks (compat.report.list).
 *
 * This interface was referenced by `IpcV1`'s JSON-Schema
 * via the `definition` "CompatReportSummary".
 */
export interface CompatReportSummary {
  id: Uuid;
  level: 1 | 2;
  commit: string | null;
  catalogue_version: string;
  /**
   * The versions judged: php, node and each service's name.
   */
  targets: {
    [k: string]: string | undefined;
  };
  summary: CompatSummary;
  created_at: Timestamp;
}
/**
 * compat.test: input.
 *
 * This interface was referenced by `IpcV1`'s JSON-Schema
 * via the `definition` "CompatTestInput".
 */
export interface CompatTestInput {
  /**
   * The full commit ID to test; HEAD when left out (VALIDATION_SCHEMA when it isn't one).
   */
  commit?: string;
  /**
   * Versions to test instead of the selections: php, node, or a service's name (COMPAT_TARGET_UNKNOWN otherwise, or for a value that isn't a version).
   */
  targets?: {
    [k: string]: string | undefined;
  };
  /**
   * Run Level 2 even when Level 1 has failures, to see how it fails.
   */
  force?: boolean;
}
/**
 * compat.test: result.
 *
 * This interface was referenced by `IpcV1`'s JSON-Schema
 * via the `definition` "CompatTestResult".
 */
export interface CompatTestResult {
  job_id: Uuid;
  state: JobState;
  stream: string;
}
/**
 * A problem in a configuration file (Config Spec §7).
 *
 * This interface was referenced by `IpcV1`'s JSON-Schema
 * via the `definition` "ConfigFinding".
 */
export interface ConfigFinding {
  file: string;
  /**
   * RFC 6901 JSON Pointer to the node.
   */
  pointer: string;
  /**
   * G003, P010, or S:<keyword> for structural problems.
   */
  rule: string;
  severity: "error" | "warning";
  message: string;
  explanation_id: string;
  /**
   * An unambiguous fix, when there is one.
   */
  fix?: {};
}
/**
 * dependencies.get: input.
 *
 * This interface was referenced by `IpcV1`'s JSON-Schema
 * via the `definition` "DependenciesGetInput".
 */
export interface DependenciesGetInput {
  check?: boolean;
}
/**
 * dependencies.get: result.
 *
 * This interface was referenced by `IpcV1`'s JSON-Schema
 * via the `definition` "DependenciesGetResult".
 */
export interface DependenciesGetResult {
  catalogue: {
    named: string | null;
    newest: string;
    named_installed: boolean;
  };
  runtimes: {
    id: "php" | "node";
    selected: string;
    constraint?: string | null;
    constraint_source?: string | null;
    update_policy: "patch" | "minor" | "manual";
    line?: string;
    status?: string | null;
    eol?: string | null;
    latest_patch?: string | null;
    in_catalogue?: boolean;
    choices: {
      version: string;
      status: string;
      eol?: string | null;
      latest_patch?: string | null;
      recommended: boolean;
      /**
       * The app's constraint allows it.
       */
      allowed: boolean;
      /**
       * Services: the current version upgrades to it in place.
       */
      upgrade_in_place?: boolean;
    }[];
  }[];
  services: {
    name: string;
    engine: string;
    version: string;
    role: string;
    managed: boolean;
    update_policy: "patch" | "manual";
    line?: string;
    status?: string | null;
    eol?: string | null;
    latest_patch?: string | null;
    in_catalogue?: boolean;
    choices?: {
      version: string;
      status: string;
      eol?: string | null;
      latest_patch?: string | null;
      recommended: boolean;
      /**
       * The app's constraint allows it.
       */
      allowed: boolean;
      /**
       * Services: the current version upgrades to it in place.
       */
      upgrade_in_place?: boolean;
    }[];
  }[];
  /**
   * Items: An update proposal (Catalogue Spec §11.2).
   */
  proposals: {
    kind: "catalogue" | "runtime" | "service";
    /**
     * catalogue_version, php, node, or the service's name.
     */
    key: string;
    from: string | null;
    to: string;
    reason: string;
    level2_recommended: boolean;
  }[];
}
/**
 * dependencies.set: input.
 *
 * This interface was referenced by `IpcV1`'s JSON-Schema
 * via the `definition` "DependenciesSetInput".
 */
export interface DependenciesSetInput {
  /**
   * php / node → version.
   */
  runtimes?: {
    [k: string]: string | undefined;
  };
  /**
   * Service name → version.
   */
  services?: {
    [k: string]: string | undefined;
  };
  /**
   * php / node / a service's name → patch, minor (runtimes) or manual.
   */
  update_policy?: {
    [k: string]: string | undefined;
  };
  catalogue_version?: string;
}
/**
 * dependencies.set: result.
 *
 * This interface was referenced by `IpcV1`'s JSON-Schema
 * via the `definition` "DependenciesSetResult".
 */
export interface DependenciesSetResult {
  path: string;
  changed: boolean;
  catalogue_moved: boolean;
  catalogue_version: string | null;
}
/**
 * deployment.approve: input.
 *
 * This interface was referenced by `IpcV1`'s JSON-Schema
 * via the `definition` "DeploymentApproveInput".
 */
export interface DeploymentApproveInput {
  deployment_id: string;
}
/**
 * deployment.approve: result.
 *
 * This interface was referenced by `IpcV1`'s JSON-Schema
 * via the `definition` "DeploymentApproveResult".
 */
export interface DeploymentApproveResult {
  approval_id: string;
  decision: string;
  decided_at: string;
}
/**
 * deployment.cancel: input.
 *
 * This interface was referenced by `IpcV1`'s JSON-Schema
 * via the `definition` "DeploymentCancelInput".
 */
export interface DeploymentCancelInput {
  deployment_id: string;
}
/**
 * deployment.cancel: result.
 *
 * This interface was referenced by `IpcV1`'s JSON-Schema
 * via the `definition` "DeploymentCancelResult".
 */
export interface DeploymentCancelResult {
  state: JobState;
}
/**
 * deployment.get: input.
 *
 * This interface was referenced by `IpcV1`'s JSON-Schema
 * via the `definition` "DeploymentGetInput".
 */
export interface DeploymentGetInput {
  deployment_id: string;
}
/**
 * deployment.get: result.
 *
 * This interface was referenced by `IpcV1`'s JSON-Schema
 * via the `definition` "DeploymentGetResult".
 */
export interface DeploymentGetResult {
  deployment: {};
}
/**
 * deployment.list: input.
 *
 * This interface was referenced by `IpcV1`'s JSON-Schema
 * via the `definition` "DeploymentListInput".
 */
export interface DeploymentListInput {
  environment?: string;
}
/**
 * deployment.list: result.
 *
 * This interface was referenced by `IpcV1`'s JSON-Schema
 * via the `definition` "DeploymentListResult".
 */
export interface DeploymentListResult {
  deployments: {}[];
}
/**
 * deployment.lock.takeover: input.
 *
 * This interface was referenced by `IpcV1`'s JSON-Schema
 * via the `definition` "DeploymentLockTakeoverInput".
 */
export interface DeploymentLockTakeoverInput {
  deployment_id: string;
}
/**
 * deployment.lock.takeover: result.
 *
 * This interface was referenced by `IpcV1`'s JSON-Schema
 * via the `definition` "DeploymentLockTakeoverResult".
 */
export interface DeploymentLockTakeoverResult {
  deployment_id: string;
  holder: string;
}
/**
 * deployment.reject: input.
 *
 * This interface was referenced by `IpcV1`'s JSON-Schema
 * via the `definition` "DeploymentRejectInput".
 */
export interface DeploymentRejectInput {
  deployment_id: string;
}
/**
 * deployment.reject: result.
 *
 * This interface was referenced by `IpcV1`'s JSON-Schema
 * via the `definition` "DeploymentRejectResult".
 */
export interface DeploymentRejectResult {
  approval_id: string;
  decision: string;
  decided_at: string;
}
/**
 * deployment.start: input.
 *
 * This interface was referenced by `IpcV1`'s JSON-Schema
 * via the `definition` "DeploymentStartInput".
 */
export interface DeploymentStartInput {
  rid: string;
  environment: string;
}
/**
 * deployment.start: result.
 *
 * This interface was referenced by `IpcV1`'s JSON-Schema
 * via the `definition` "DeploymentStartResult".
 */
export interface DeploymentStartResult {
  deployment_id: Uuid;
  job_id: Uuid;
  state: JobState;
  stream: string;
}
/**
 * discovery.answers.save: input.
 *
 * This interface was referenced by `IpcV1`'s JSON-Schema
 * via the `definition` "DiscoveryAnswersSaveInput".
 */
export interface DiscoveryAnswersSaveInput {
  /**
   * The run answered (discovery.profile.get's run_id).
   */
  run_id: string;
  /**
   * Field → its value; null for not needed.
   */
  answers: {
    [k: string]: unknown | undefined;
  };
}
/**
 * discovery.answers.save: result.
 *
 * This interface was referenced by `IpcV1`'s JSON-Schema
 * via the `definition` "DiscoveryAnswersSaveResult".
 */
export interface DiscoveryAnswersSaveResult {
  /**
   * The new profile version, which discovery.profile.get now returns.
   */
  run_id: string;
  answered: number;
}
/**
 * discovery.change.dismiss: input.
 *
 * This interface was referenced by `IpcV1`'s JSON-Schema
 * via the `definition` "DiscoveryChangeDismissInput".
 */
export interface DiscoveryChangeDismissInput {
  field: string;
  /**
   * The proposed value (`to`).
   */
  value: {
    [k: string]: unknown | undefined;
  };
  evidence_hash: string;
}
/**
 * discovery.change.dismiss: result.
 *
 * This interface was referenced by `IpcV1`'s JSON-Schema
 * via the `definition` "DiscoveryChangeDismissResult".
 */
export interface DiscoveryChangeDismissResult {
  dismissed: true;
}
/**
 * A proposed profile field (Discovery Spec §7, §17).
 *
 * This interface was referenced by `IpcV1`'s JSON-Schema
 * via the `definition` "DiscoveryField".
 */
export interface DiscoveryField {
  /**
   * null when candidates conflict or nothing decides it.
   */
  value: {
    [k: string]: unknown | undefined;
  };
  provenance: "detected" | "inferred" | "default" | "user";
  confidence: "high" | "medium" | "low";
  because: {
    source: {
      file: string | null;
      pointer: string | null;
      line: number | null;
    };
    detector: string;
  }[];
  candidates: {
    value: unknown;
    provenance: "detected" | "inferred" | "default" | "user";
    confidence: "high" | "medium" | "low";
    because: {
      source: {
        file: string | null;
        pointer: string | null;
        line: number | null;
      };
      detector: string;
    }[];
  }[];
  requires_confirmation: boolean;
  reasons: string[];
}
/**
 * discovery.profile.get: input.
 *
 * This interface was referenced by `IpcV1`'s JSON-Schema
 * via the `definition` "DiscoveryProfileGetInput".
 */
export interface DiscoveryProfileGetInput {
  run_id?: Uuid;
}
/**
 * discovery.profile.get: result.
 *
 * This interface was referenced by `IpcV1`'s JSON-Schema
 * via the `definition` "DiscoveryProfileGetResult".
 */
export interface DiscoveryProfileGetResult {
  run_id: string;
  /**
   * The commit, or null if it couldn't be read (see warnings).
   */
  head: string | null;
  /**
   * Whether the project folder had uncommitted changes.
   */
  dirty: boolean;
  versions: {
    engine: string;
    packs: {
      [k: string]: string | undefined;
    };
    catalogue: string | null;
  };
  summary: {
    language: unknown;
    framework: unknown;
    framework_version: unknown;
    app_type: unknown;
  };
  fields: {
    [k: string]: DiscoveryField | undefined;
  };
  requires_confirmation: string[];
  proposal: {};
  /**
   * Proposed changes to the app's own files (Discovery Spec §9.2a): written only after the user confirms, and only if the file still has base_sha256.
   */
  code_changes: {
    id: string;
    file: string;
    base_sha256: string;
    description: string;
    diff: string;
    content: string;
  }[];
  warnings: {
    code: string;
    explanation_id: string;
    message: string;
    detector?: string;
  }[];
  skipped: {
    path: string;
    reason: "size_limit" | "link_outside";
  }[];
  /**
   * The file index summary (Discovery Spec §5.3).
   */
  index: {};
  monorepo: {
    tools: string[];
    patterns: string[];
    candidates: {
      path: string;
      name: string | null;
      kind: "node" | "php";
      runs: string[];
      framework: unknown;
    }[];
    other_packages: number;
  } | null;
  /**
   * A fingerprint of discovery's input files; opening the project compares it to start a re-run (E14-07).
   */
  inputs: {
    fingerprint: string;
  };
  /**
   * What `changes` compares with: the latest confirmed profile, else the previous run; null for a first run (E14-07).
   */
  baseline: ("confirmed" | "previous_run") | null;
  /**
   * Proposals as diffs since the baseline (Discovery Spec §16): new, changed, removed, or drift from a confirmed value. Confirmed values are never changed without acceptance. Dismissed ones are left out.
   */
  changes: {
    field: string;
    from: unknown;
    to: unknown;
    kind: "new" | "changed" | "removed" | "drift";
    evidence_hash: string;
  }[];
  /**
   * How many changes were left out because the user dismissed them on the same evidence.
   */
  dismissed: number;
}
/**
 * discovery.run: input.
 *
 * This interface was referenced by `IpcV1`'s JSON-Schema
 * via the `definition` "DiscoveryRunInput".
 */
export interface DiscoveryRunInput {}
/**
 * discovery.run: result.
 *
 * This interface was referenced by `IpcV1`'s JSON-Schema
 * via the `definition` "DiscoveryRunResult".
 */
export interface DiscoveryRunResult {
  job_id: Uuid;
  state: JobState;
  stream: string;
}
/**
 * engine.debug_logging: input.
 *
 * This interface was referenced by `IpcV1`'s JSON-Schema
 * via the `definition` "EngineDebugLoggingInput".
 */
export interface EngineDebugLoggingInput {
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
 * engine.hello: input.
 *
 * This interface was referenced by `IpcV1`'s JSON-Schema
 * via the `definition` "EngineHelloInput".
 */
export interface EngineHelloInput {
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
 * engine.shutdown: input.
 *
 * This interface was referenced by `IpcV1`'s JSON-Schema
 * via the `definition` "EngineShutdownInput".
 */
export interface EngineShutdownInput {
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
 * data of a `state` event on the `engine` topic.
 *
 * This interface was referenced by `IpcV1`'s JSON-Schema
 * via the `definition` "EngineStateData".
 */
export interface EngineStateData {
  state: LifecycleState;
}
/**
 * engine.status: input.
 *
 * This interface was referenced by `IpcV1`'s JSON-Schema
 * via the `definition` "EngineStatusInput".
 */
export interface EngineStatusInput {}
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
  git: GitStatus;
  runtime: RuntimeStatus;
}
/**
 * Git detection (Engine Spec §10.1): the `git` field of engine.status and the data of the `git` event on the `engine` topic. "checking" until start-up detection finishes. When unavailable, code is GIT_NOT_INSTALLED or GIT_TOO_OLD and guidance lists ways to install or update Git on this OS, most usual first. Never includes a path.
 *
 * This interface was referenced by `IpcV1`'s JSON-Schema
 * via the `definition` "GitStatus".
 */
export interface GitStatus {
  state: "checking" | "ready" | "unavailable";
  /**
   * The Git version found (ready, or GIT_TOO_OLD).
   */
  version?: string;
  code?: "GIT_NOT_INSTALLED" | "GIT_TOO_OLD";
  message?: string;
  guidance?: ("xcode_command_line_tools" | "homebrew" | "git_for_windows" | "winget" | "package_manager")[];
}
/**
 * Container runtime detection (Engine Spec §10.2): the `runtime` field of engine.status and the data of the `runtime` event on the `engine` topic. "checking" until start-up detection finishes; ready with what the runtime reports and whether it was detected or chosen in Settings; unavailable with RUNTIME_NOT_FOUND, or RUNTIME_API_TOO_OLD when the runtime found speaks an API older than 1.41. Never includes a path.
 *
 * This interface was referenced by `IpcV1`'s JSON-Schema
 * via the `definition` "RuntimeStatus".
 */
export interface RuntimeStatus {
  state: "checking" | "ready" | "unavailable";
  source?: "detected" | "selected";
  product?: string;
  version?: string;
  api_version?: string;
  os?: string;
  arch?: string;
  code?: "RUNTIME_NOT_FOUND" | "RUNTIME_API_TOO_OLD";
  message?: string;
}
/**
 * environment.compare: input.
 *
 * This interface was referenced by `IpcV1`'s JSON-Schema
 * via the `definition` "EnvironmentCompareInput".
 */
export interface EnvironmentCompareInput {
  a: string;
  b: string;
}
/**
 * environment.compare: result.
 *
 * This interface was referenced by `IpcV1`'s JSON-Schema
 * via the `definition` "EnvironmentCompareResult".
 */
export interface EnvironmentCompareResult {
  a: string;
  b: string;
  variables: {
    name: string;
    a: string | null;
    b: string | null;
  }[];
  secrets: {
    name: string;
    required: boolean;
    a_declared: boolean;
    b_declared: boolean;
    a_set: boolean;
    b_set: boolean;
  }[];
  settings: {
    key: string;
    a: string | null;
    b: string | null;
  }[];
  missing: string[];
}
/**
 * environment.get: input.
 *
 * This interface was referenced by `IpcV1`'s JSON-Schema
 * via the `definition` "EnvironmentGetInput".
 */
export interface EnvironmentGetInput {
  name: string;
}
/**
 * environment.get: result.
 *
 * This interface was referenced by `IpcV1`'s JSON-Schema
 * via the `definition` "EnvironmentGetResult".
 */
export interface EnvironmentGetResult {
  state: string;
  environment: {} | null;
  findings: ConfigFinding[];
  defaults: {} | null;
  server: EnvironmentServer | null;
}
/**
 * The server an environment's target means on this computer (E27-03).
 *
 * This interface was referenced by `IpcV1`'s JSON-Schema
 * via the `definition` "EnvironmentServer".
 */
export interface EnvironmentServer {
  server_id: string;
  label: string;
  host: string;
  how: string;
  ready: boolean | null;
}
/**
 * environment.list: input.
 *
 * This interface was referenced by `IpcV1`'s JSON-Schema
 * via the `definition` "EnvironmentListInput".
 */
export interface EnvironmentListInput {}
/**
 * environment.list: result.
 *
 * This interface was referenced by `IpcV1`'s JSON-Schema
 * via the `definition` "EnvironmentListResult".
 */
export interface EnvironmentListResult {
  environments: {
    name: string;
    state: string;
    kind: string | null;
    target: string | null;
    local: boolean;
    domains: string[];
    errors: number;
    server: EnvironmentServer | null;
    reason: string | null;
  }[];
}
/**
 * environment.save: input.
 *
 * This interface was referenced by `IpcV1`'s JSON-Schema
 * via the `definition` "EnvironmentSaveInput".
 */
export interface EnvironmentSaveInput {
  name: string;
  environment: {};
  base: {} | null;
  overwrite?: boolean;
}
/**
 * environment.save: result.
 *
 * This interface was referenced by `IpcV1`'s JSON-Schema
 * via the `definition` "EnvironmentSaveResult".
 */
export interface EnvironmentSaveResult {
  written: string[];
  config_hash: string;
  approved_changes: number;
}
/**
 * environment.target.bind: input.
 *
 * This interface was referenced by `IpcV1`'s JSON-Schema
 * via the `definition` "EnvironmentTargetBindInput".
 */
export interface EnvironmentTargetBindInput {
  target: string;
  server_id?: string;
}
/**
 * environment.target.bind: result.
 *
 * This interface was referenced by `IpcV1`'s JSON-Schema
 * via the `definition` "EnvironmentTargetBindResult".
 */
export interface EnvironmentTargetBindResult {
  target: string;
  server: EnvironmentServer | null;
}
/**
 * environment.validate: input.
 *
 * This interface was referenced by `IpcV1`'s JSON-Schema
 * via the `definition` "EnvironmentValidateInput".
 */
export interface EnvironmentValidateInput {
  name: string;
  environment: {};
}
/**
 * environment.validate: result.
 *
 * This interface was referenced by `IpcV1`'s JSON-Schema
 * via the `definition` "EnvironmentValidateResult".
 */
export interface EnvironmentValidateResult {
  valid: boolean;
  findings: ConfigFinding[];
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
  correlation_id?: Uuid;
  /**
   * Key of the catalogue entry with the plain-language explanation and fix.
   */
  explanation_id: string;
}
/**
 * params of the `event` notification.
 *
 * This interface was referenced by `IpcV1`'s JSON-Schema
 * via the `definition` "Event".
 */
export interface Event {
  topic: Topic;
  /**
   * Monotonic per topic within an epoch.
   */
  seq: number;
  ts: Timestamp;
  /**
   * A UUID in lowercase hyphenated form (UUIDv7 for VELTRIX IDs).
   */
  epoch: string;
  /**
   * state, progress, log, log_gap, … On the engine topic also job (data: JobData), recovered, git (data: common.json#/$defs/GitStatus) and runtime (data: common.json#/$defs/RuntimeStatus). On the engine topic also approval (data: approval_id, subject_type, state) when an approval is requested, decided or ends (E24-02). On the engine topic also schedule_missed (data: project_id, pipeline_name, cron, missed, caught_up) when a schedule's moments passed while VELTRIX or the computer was off (E23-04). On a project topic (project/<id>), run (data: run_id, number, state) when one of its runs changes state (E22-01).
   */
  type: string;
  data: {};
}
/**
 * events.subscribe: input.
 *
 * This interface was referenced by `IpcV1`'s JSON-Schema
 * via the `definition` "EventsSubscribeInput".
 */
export interface EventsSubscribeInput {
  /**
   * @minItems 1
   * @maxItems 256
   */
  topics: [
    {
      topic: Topic;
      /**
       * Replay events after this seq first.
       */
      after_seq?: number;
      /**
       * A UUID in lowercase hyphenated form (UUIDv7 for VELTRIX IDs).
       */
      epoch?: string;
    },
    ...{
      topic: Topic;
      /**
       * Replay events after this seq first.
       */
      after_seq?: number;
      /**
       * A UUID in lowercase hyphenated form (UUIDv7 for VELTRIX IDs).
       */
      epoch?: string;
    }[]
  ];
}
/**
 * events.subscribe: result.
 *
 * This interface was referenced by `IpcV1`'s JSON-Schema
 * via the `definition` "EventsSubscribeResult".
 */
export interface EventsSubscribeResult {
  epoch: Uuid;
  topics: {
    topic: Topic;
    /**
     * Events queued for replay; they follow this result.
     */
    replayed: number;
    /**
     * False if older events weren't available or the replay limit (10,000) was reached: page with logs.read.
     */
    complete: boolean;
    last_seq: number;
  }[];
}
/**
 * events.unsubscribe: input.
 *
 * This interface was referenced by `IpcV1`'s JSON-Schema
 * via the `definition` "EventsUnsubscribeInput".
 */
export interface EventsUnsubscribeInput {
  /**
   * @minItems 1
   * @maxItems 256
   */
  topics: [Topic, ...Topic[]];
}
/**
 * events.unsubscribe: result.
 *
 * This interface was referenced by `IpcV1`'s JSON-Schema
 * via the `definition` "EventsUnsubscribeResult".
 */
export interface EventsUnsubscribeResult {}
/**
 * generate.apply: input.
 *
 * This interface was referenced by `IpcV1`'s JSON-Schema
 * via the `definition` "GenerateApplyInput".
 */
export interface GenerateApplyInput {
  run_id: string;
  skip_changes?: string[];
}
/**
 * generate.apply: result.
 *
 * This interface was referenced by `IpcV1`'s JSON-Schema
 * via the `definition` "GenerateApplyResult".
 */
export interface GenerateApplyResult {
  written: string[];
  skipped: {
    path: string;
    reason: string;
  }[];
  config_hash: string;
  /**
   * Whether the written files can be committed from VELTRIX (E17-04): ready in a trusted repository, untrusted when the repository's Git settings aren't trusted, unavailable when Git can't read it; with the suggested message.
   */
  commit_offer: {
    state: "ready" | "untrusted" | "unavailable";
    message: string;
  };
}
/**
 * generate.preview: input.
 *
 * This interface was referenced by `IpcV1`'s JSON-Schema
 * via the `definition` "GeneratePreviewInput".
 */
export interface GeneratePreviewInput {}
/**
 * generate.preview: result.
 *
 * This interface was referenced by `IpcV1`'s JSON-Schema
 * via the `definition` "GeneratePreviewResult".
 */
export interface GeneratePreviewResult {
  run_id: string;
  /**
   * Whether nothing stops confirming.
   */
  ready: boolean;
  findings: string[];
  files: {
    path: string;
    kind: "config" | "generated" | "code";
    status: "new" | "changed" | "unchanged" | "waiting" | "edited" | "theirs" | "stale";
    diff: string | null;
    reason: string | null;
    /**
     * For a proposed code change: its ID, for skip_changes.
     */
    change: string | null;
  }[];
}
/**
 * git.commit: input.
 *
 * This interface was referenced by `IpcV1`'s JSON-Schema
 * via the `definition` "GitCommitInput".
 */
export interface GitCommitInput {
  message: string;
  /**
   * @minItems 1
   * @maxItems 200
   */
  paths: [string, ...string[]];
  /**
   * Whether the content was generated by VELTRIX (the trailer is added). False for what the user wrote in an editor.
   */
  generated?: boolean;
}
/**
 * git.commit: result.
 *
 * This interface was referenced by `IpcV1`'s JSON-Schema
 * via the `definition` "GitCommitResult".
 */
export interface GitCommitResult {
  /**
   * The new commit; null when none of the paths had changes.
   */
  sha: string | null;
}
/**
 * git.hooks.install: input.
 *
 * This interface was referenced by `IpcV1`'s JSON-Schema
 * via the `definition` "GitHooksInstallInput".
 */
export interface GitHooksInstallInput {
  /**
   * @minItems 1
   * @maxItems 3
   */
  events:
    | ["post-commit" | "post-merge" | "pre-push"]
    | ["post-commit" | "post-merge" | "pre-push", "post-commit" | "post-merge" | "pre-push"]
    | [
        "post-commit" | "post-merge" | "pre-push",
        "post-commit" | "post-merge" | "pre-push",
        "post-commit" | "post-merge" | "pre-push"
      ];
}
/**
 * git.hooks.install: result.
 *
 * This interface was referenced by `IpcV1`'s JSON-Schema
 * via the `definition` "GitHooksInstallResult".
 */
export interface GitHooksInstallResult {
  hooks_dir: string;
  launcher: string;
  /**
   * Installing needs a trusted repository (hooks run code).
   */
  trusted: boolean;
  events: {
    event: "post-commit" | "post-merge" | "pre-push";
    state: "installed" | "not_installed" | "managed" | "disabled";
    manager: ("husky" | "lefthook" | "pre-commit" | "hooks_path") | null;
    hooks_path: string | null;
    snippet: string | null;
    other_content: boolean;
  }[];
}
/**
 * git.hooks.remove: input.
 *
 * This interface was referenced by `IpcV1`'s JSON-Schema
 * via the `definition` "GitHooksRemoveInput".
 */
export interface GitHooksRemoveInput {
  /**
   * @minItems 1
   * @maxItems 3
   */
  events:
    | ["post-commit" | "post-merge" | "pre-push"]
    | ["post-commit" | "post-merge" | "pre-push", "post-commit" | "post-merge" | "pre-push"]
    | [
        "post-commit" | "post-merge" | "pre-push",
        "post-commit" | "post-merge" | "pre-push",
        "post-commit" | "post-merge" | "pre-push"
      ];
}
/**
 * git.hooks.remove: result.
 *
 * This interface was referenced by `IpcV1`'s JSON-Schema
 * via the `definition` "GitHooksRemoveResult".
 */
export interface GitHooksRemoveResult {
  hooks_dir: string;
  launcher: string;
  /**
   * Installing needs a trusted repository (hooks run code).
   */
  trusted: boolean;
  events: {
    event: "post-commit" | "post-merge" | "pre-push";
    state: "installed" | "not_installed" | "managed" | "disabled";
    manager: ("husky" | "lefthook" | "pre-commit" | "hooks_path") | null;
    hooks_path: string | null;
    snippet: string | null;
    other_content: boolean;
  }[];
}
/**
 * git.hooks.status: input.
 *
 * This interface was referenced by `IpcV1`'s JSON-Schema
 * via the `definition` "GitHooksStatusInput".
 */
export interface GitHooksStatusInput {}
/**
 * git.hooks.status: result.
 *
 * This interface was referenced by `IpcV1`'s JSON-Schema
 * via the `definition` "GitHooksStatusResult".
 */
export interface GitHooksStatusResult {
  hooks_dir: string;
  launcher: string;
  /**
   * Installing needs a trusted repository (hooks run code).
   */
  trusted: boolean;
  events: {
    event: "post-commit" | "post-merge" | "pre-push";
    state: "installed" | "not_installed" | "managed" | "disabled";
    manager: ("husky" | "lefthook" | "pre-commit" | "hooks_path") | null;
    hooks_path: string | null;
    snippet: string | null;
    other_content: boolean;
  }[];
}
/**
 * A job record (Engine Spec §6.1).
 *
 * This interface was referenced by `IpcV1`'s JSON-Schema
 * via the `definition` "Job".
 */
export interface Job {
  job_id: Uuid;
  kind: string;
  state: JobState;
  parent_id: Uuid | null;
  project_id: Uuid | null;
  attempt: number;
  /**
   * 1 + the retries declared (§6.3).
   */
  max_attempts: number;
  correlation_id: Uuid;
  created_at: Timestamp;
  started_at: Timestamp | null;
  /**
   * When the current attempt runs out of time (§6.3).
   */
  timeout_at: Timestamp | null;
  finished_at: Timestamp | null;
  /**
   * The job's result, once succeeded.
   */
  result: {
    [k: string]: unknown | undefined;
  };
  /**
   * The RpcError-shaped error, once failed.
   */
  error: {
    [k: string]: unknown | undefined;
  };
}
/**
 * job.cancel: input.
 *
 * This interface was referenced by `IpcV1`'s JSON-Schema
 * via the `definition` "JobCancelInput".
 */
export interface JobCancelInput {
  job_id: Uuid;
}
/**
 * job.cancel: result.
 *
 * This interface was referenced by `IpcV1`'s JSON-Schema
 * via the `definition` "JobCancelResult".
 */
export interface JobCancelResult {
  state: JobState;
}
/**
 * data of a `job` event on the `engine` topic: a job was created (from null) or changed state. Sent for every job transition so clients see new and finished jobs without subscribing to job/<id>; not replayed after a restart (use job.list).
 *
 * This interface was referenced by `IpcV1`'s JSON-Schema
 * via the `definition` "JobData".
 */
export interface JobData {
  job_id: Uuid;
  kind: string;
  state: JobState;
  from: JobState | null;
  project_id: Uuid | null;
  parent_id: Uuid | null;
}
/**
 * job.get: input.
 *
 * This interface was referenced by `IpcV1`'s JSON-Schema
 * via the `definition` "JobGetInput".
 */
export interface JobGetInput {
  job_id: Uuid;
}
/**
 * job.get: result.
 *
 * This interface was referenced by `IpcV1`'s JSON-Schema
 * via the `definition` "JobGetResult".
 */
export interface JobGetResult {
  job: Job;
}
/**
 * job.list: input.
 *
 * This interface was referenced by `IpcV1`'s JSON-Schema
 * via the `definition` "JobListInput".
 */
export interface JobListInput {
  /**
   * @minItems 1
   * @maxItems 11
   */
  states?:
    | [JobState]
    | [JobState, JobState]
    | [JobState, JobState, JobState]
    | [JobState, JobState, JobState, JobState]
    | [JobState, JobState, JobState, JobState, JobState]
    | [JobState, JobState, JobState, JobState, JobState, JobState]
    | [JobState, JobState, JobState, JobState, JobState, JobState, JobState]
    | [JobState, JobState, JobState, JobState, JobState, JobState, JobState, JobState]
    | [JobState, JobState, JobState, JobState, JobState, JobState, JobState, JobState, JobState]
    | [JobState, JobState, JobState, JobState, JobState, JobState, JobState, JobState, JobState, JobState]
    | [JobState, JobState, JobState, JobState, JobState, JobState, JobState, JobState, JobState, JobState, JobState];
  kind?: string;
  project_id?: Uuid;
  before_job_id?: Uuid;
  limit?: number;
}
/**
 * job.list: result.
 *
 * This interface was referenced by `IpcV1`'s JSON-Schema
 * via the `definition` "JobListResult".
 */
export interface JobListResult {
  jobs: Job[];
  next_before_job_id: Uuid | null;
}
/**
 * job.resume: input.
 *
 * This interface was referenced by `IpcV1`'s JSON-Schema
 * via the `definition` "JobResumeInput".
 */
export interface JobResumeInput {
  job_id: Uuid;
}
/**
 * job.resume: result.
 *
 * This interface was referenced by `IpcV1`'s JSON-Schema
 * via the `definition` "JobResumeResult".
 */
export interface JobResumeResult {
  state: JobState;
}
/**
 * data of a `log` event: lines batched every 50 ms or 200 lines.
 *
 * This interface was referenced by `IpcV1`'s JSON-Schema
 * via the `definition` "LogData".
 */
export interface LogData {
  lines: LogLine[];
}
/**
 * One line of job output (Engine Spec §9.3), masked (§12.2) and cut at 16 KiB.
 *
 * This interface was referenced by `IpcV1`'s JSON-Schema
 * via the `definition` "LogLine".
 */
export interface LogLine {
  ts: Timestamp;
  stream: "stdout" | "stderr" | "system";
  /**
   * The step that wrote it, if any.
   */
  step: string | null;
  line: string;
}
/**
 * data of a `log_gap` event: log events dropped because the client fell behind; read them with logs.read.
 *
 * This interface was referenced by `IpcV1`'s JSON-Schema
 * via the `definition` "LogGapData".
 */
export interface LogGapData {
  from_seq: number;
  to_seq: number;
}
/**
 * A stored log line: a LogLine with its event seq.
 *
 * This interface was referenced by `IpcV1`'s JSON-Schema
 * via the `definition` "LogRecord".
 */
export interface LogRecord {
  /**
   * The seq of the log event that carried the line on job/<id>.
   */
  seq: number;
  ts: Timestamp;
  stream: "stdout" | "stderr" | "system";
  /**
   * The step that wrote it, if any.
   */
  step: string | null;
  line: string;
}
/**
 * logs.export: input.
 *
 * This interface was referenced by `IpcV1`'s JSON-Schema
 * via the `definition` "LogsExportInput".
 */
export interface LogsExportInput {
  job_id: Uuid;
  /**
   * Absolute path of a new file; never overwritten.
   */
  path: string;
}
/**
 * logs.export: result.
 *
 * This interface was referenced by `IpcV1`'s JSON-Schema
 * via the `definition` "LogsExportResult".
 */
export interface LogsExportResult {
  path: string;
  lines: number;
  /**
   * Output past the job's log cap had been dropped.
   */
  truncated: boolean;
}
/**
 * logs.read: input.
 *
 * This interface was referenced by `IpcV1`'s JSON-Schema
 * via the `definition` "LogsReadInput".
 */
export interface LogsReadInput {
  job_id: Uuid;
  from_seq?: number;
  limit?: number;
}
/**
 * logs.read: result.
 *
 * This interface was referenced by `IpcV1`'s JSON-Schema
 * via the `definition` "LogsReadResult".
 */
export interface LogsReadResult {
  lines: LogRecord[];
  /**
   * from_seq for the next page; null when this is the end so far.
   */
  next_seq: number | null;
  /**
   * Output past the 200 MB cap was dropped.
   */
  truncated: boolean;
}
/**
 * data of a `log_truncated` event on job/<id>: the job reached its log cap (200 MB); later output is dropped (Engine Spec §9.3).
 *
 * This interface was referenced by `IpcV1`'s JSON-Schema
 * via the `definition` "LogTruncatedData".
 */
export interface LogTruncatedData {
  limit_bytes: number;
}
/**
 * pipeline.gate.approve: input.
 *
 * This interface was referenced by `IpcV1`'s JSON-Schema
 * via the `definition` "PipelineGateApproveInput".
 */
export interface PipelineGateApproveInput {
  /**
   * The run, from pipeline.gate.list or pipeline.run.start.
   */
  run_id: string;
  /**
   * The manual_approval stage's id.
   */
  stage_id: string;
}
/**
 * pipeline.gate.approve: result.
 *
 * This interface was referenced by `IpcV1`'s JSON-Schema
 * via the `definition` "PipelineGateApproveResult".
 */
export interface PipelineGateApproveResult {
  approval_id: string;
  decision: "approved" | "rejected";
  decided_at: string;
}
/**
 * pipeline.gate.list: input.
 *
 * This interface was referenced by `IpcV1`'s JSON-Schema
 * via the `definition` "PipelineGateListInput".
 */
export interface PipelineGateListInput {}
/**
 * pipeline.gate.list: result.
 *
 * This interface was referenced by `IpcV1`'s JSON-Schema
 * via the `definition` "PipelineGateListResult".
 */
export interface PipelineGateListResult {
  gates: {
    approval_id: string;
    gate_job_id: string;
    run_id: string;
    run_number: number;
    stage_id: string;
    stage_name: string;
    instructions: string | null;
    self_approval: "allowed" | "allowed_when_solo" | "forbidden";
    commit: string;
    ref: string | null;
    requested_at: string;
    /**
     * 24 hours after the request; undecided by then, the gate fails (PIPELINE_GATE_EXPIRED).
     */
    expires_at: string | null;
  }[];
}
/**
 * pipeline.gate.reject: input.
 *
 * This interface was referenced by `IpcV1`'s JSON-Schema
 * via the `definition` "PipelineGateRejectInput".
 */
export interface PipelineGateRejectInput {
  /**
   * The run, from pipeline.gate.list or pipeline.run.start.
   */
  run_id: string;
  /**
   * The manual_approval stage's id.
   */
  stage_id: string;
}
/**
 * pipeline.gate.reject: result.
 *
 * This interface was referenced by `IpcV1`'s JSON-Schema
 * via the `definition` "PipelineGateRejectResult".
 */
export interface PipelineGateRejectResult {
  approval_id: string;
  decision: "approved" | "rejected";
  decided_at: string;
}
/**
 * pipeline.get: input.
 *
 * This interface was referenced by `IpcV1`'s JSON-Schema
 * via the `definition` "PipelineGetInput".
 */
export interface PipelineGetInput {}
/**
 * pipeline.get: result.
 *
 * This interface was referenced by `IpcV1`'s JSON-Schema
 * via the `definition` "PipelineGetResult".
 */
export interface PipelineGetResult {
  state: "present" | "missing" | "unreadable";
  pipeline: {} | null;
  layout: {
    nodes: {
      [k: string]:
        | {
            x: number;
            y: number;
          }
        | undefined;
    };
  } | null;
  /**
   * Why the layout file was ignored; null when it was used or is absent.
   */
  layout_note: ("unreadable" | "not_json" | "unknown_version" | "invalid") | null;
  findings: ConfigFinding[];
}
/**
 * pipeline.plan: input.
 *
 * This interface was referenced by `IpcV1`'s JSON-Schema
 * via the `definition` "PipelinePlanInput".
 */
export interface PipelinePlanInput {
  ref?: string;
  /**
   * How the run would start (default manual).
   */
  trigger?: "manual" | "git_poll" | "git_hook" | "schedule";
}
/**
 * pipeline.plan: result.
 *
 * This interface was referenced by `IpcV1`'s JSON-Schema
 * via the `definition` "PipelinePlanResult".
 */
export interface PipelinePlanResult {
  commit: string;
  /**
   * The branch the commit was named by, or HEAD's; null otherwise.
   */
  branch: string | null;
  trigger: string;
  config_hash: string;
  valid: boolean;
  findings: ConfigFinding[];
  gate: null | {
    needed: boolean;
    first: boolean;
    changes: SensitiveChange[];
  };
  pipeline_name: string | null;
  stages: {
    id: string;
    name?: string | null;
    type: string;
    depends_on: string[];
    /**
     * 0 for stages with no dependencies; one more than the deepest dependency otherwise.
     */
    layer: number;
    decision: "planned" | "skipped";
    /**
     * Why a stage is skipped: the when.branches or when.events it didn't meet.
     */
    reason: string | null;
    /**
     * Conditions decided when the run gets there (E20-02).
     */
    deferred: ("status" | "paths_changed")[];
    allow_failure: boolean;
  }[];
  layers: string[][];
  /**
   * What a run started while another is active does (Config Spec §5.4).
   */
  concurrency: "queue" | "cancel_previous" | "skip";
}
/**
 * A security-sensitive configuration change (Engine Spec §6.5).
 *
 * This interface was referenced by `IpcV1`'s JSON-Schema
 * via the `definition` "SensitiveChange".
 */
export interface SensitiveChange {
  kind:
    | "stage_secret_added"
    | "secret_exposure_widened"
    | "egress_with_secrets"
    | "image_outside_catalogue"
    | "commands_with_egress"
    | "environment_target"
    | "environment_promote_from"
    | "environment_domains"
    | "production_policy_relaxed"
    | "pipeline_secret_added"
    | "secret_scan_ignore_added";
  file: string;
  /**
   * RFC 6901 JSON Pointer in the new configuration.
   */
  pointer: string;
  message: string;
}
/**
 * pipeline.run.get: input.
 *
 * This interface was referenced by `IpcV1`'s JSON-Schema
 * via the `definition` "PipelineRunGetInput".
 */
export interface PipelineRunGetInput {
  run_id?: string;
  number?: number;
}
/**
 * pipeline.run.get: result.
 *
 * This interface was referenced by `IpcV1`'s JSON-Schema
 * via the `definition` "PipelineRunGetResult".
 */
export interface PipelineRunGetResult {
  run: {
    run_id: string;
    number: number;
    state: string;
    /**
     * Why it's in its state: config_review or pipeline_gate while held, the error code when failed.
     */
    reason: string | null;
    trigger: string;
    branch: string | null;
    commit: string;
    config_hash: string;
    pipeline_name: string;
    created_at: string;
    started_at: string | null;
    finished_at: string | null;
    release: {
      release_id: string;
      rid: string;
      digest: string;
      smoke_test: string;
      platform: string;
    } | null;
    /**
     * Why it failed, in words.
     */
    message: string | null;
    /**
     * The run this one re-runs (E22-05).
     */
    rerun_of: {
      run_id: string;
      number: number;
      /**
       * The stages it ran (re-run of failed stages); null when all ran.
       */
      only: string[] | null;
    } | null;
  };
  pipeline: {} | null;
  stages: {
    id: string;
    name: string;
    type: unknown;
    depends_on: unknown[];
    /**
     * The step's state (job states), skipped, not_run, or pending for one not started yet. reused: not run in a re-run of failed stages, it passed in the run re-run (E22-05).
     */
    state: string;
    reason: string | null;
    job_id: string | null;
    started_at: string | null;
    finished_at: string | null;
    exit_code: number | null;
    /**
     * The test reports' one-line summary, when there were reports (E20-05).
     */
    summary: string | null;
  }[];
  /**
   * The run's test reports, and the previous finished run's on the same branch, for comparing (E22-04).
   */
  tests: {
    reports: {
      stage_id: string;
      kind: "junit" | "coverage";
      /**
       * As the step parsed it (E20-05): JUnit counts, duration, assertions and up to 50 failed tests {name, class, kind, message}; or coverage lines and branches with their percentages. Both with file and text.
       */
      summary: {};
    }[];
    previous: {
      run_id: string;
      number: number;
      state: string;
      reports: {
        stage_id: string;
        kind: "junit" | "coverage";
        /**
         * As the step parsed it (E20-05): JUnit counts, duration, assertions and up to 50 failed tests {name, class, kind, message}; or coverage lines and branches with their percentages. Both with file and text.
         */
        summary: {};
      }[];
    } | null;
  };
}
/**
 * pipeline.run.list: input.
 *
 * This interface was referenced by `IpcV1`'s JSON-Schema
 * via the `definition` "PipelineRunListInput".
 */
export interface PipelineRunListInput {
  /**
   * @maxItems 10
   */
  states?:
    | []
    | [
        | "queued"
        | "preparing"
        | "running"
        | "waiting_approval"
        | "cancelling"
        | "succeeded"
        | "failed"
        | "cancelled"
        | "interrupted"
      ]
    | [
        (
          | "queued"
          | "preparing"
          | "running"
          | "waiting_approval"
          | "cancelling"
          | "succeeded"
          | "failed"
          | "cancelled"
          | "interrupted"
        ),
        (
          | "queued"
          | "preparing"
          | "running"
          | "waiting_approval"
          | "cancelling"
          | "succeeded"
          | "failed"
          | "cancelled"
          | "interrupted"
        )
      ]
    | [
        (
          | "queued"
          | "preparing"
          | "running"
          | "waiting_approval"
          | "cancelling"
          | "succeeded"
          | "failed"
          | "cancelled"
          | "interrupted"
        ),
        (
          | "queued"
          | "preparing"
          | "running"
          | "waiting_approval"
          | "cancelling"
          | "succeeded"
          | "failed"
          | "cancelled"
          | "interrupted"
        ),
        (
          | "queued"
          | "preparing"
          | "running"
          | "waiting_approval"
          | "cancelling"
          | "succeeded"
          | "failed"
          | "cancelled"
          | "interrupted"
        )
      ]
    | [
        (
          | "queued"
          | "preparing"
          | "running"
          | "waiting_approval"
          | "cancelling"
          | "succeeded"
          | "failed"
          | "cancelled"
          | "interrupted"
        ),
        (
          | "queued"
          | "preparing"
          | "running"
          | "waiting_approval"
          | "cancelling"
          | "succeeded"
          | "failed"
          | "cancelled"
          | "interrupted"
        ),
        (
          | "queued"
          | "preparing"
          | "running"
          | "waiting_approval"
          | "cancelling"
          | "succeeded"
          | "failed"
          | "cancelled"
          | "interrupted"
        ),
        (
          | "queued"
          | "preparing"
          | "running"
          | "waiting_approval"
          | "cancelling"
          | "succeeded"
          | "failed"
          | "cancelled"
          | "interrupted"
        )
      ]
    | [
        (
          | "queued"
          | "preparing"
          | "running"
          | "waiting_approval"
          | "cancelling"
          | "succeeded"
          | "failed"
          | "cancelled"
          | "interrupted"
        ),
        (
          | "queued"
          | "preparing"
          | "running"
          | "waiting_approval"
          | "cancelling"
          | "succeeded"
          | "failed"
          | "cancelled"
          | "interrupted"
        ),
        (
          | "queued"
          | "preparing"
          | "running"
          | "waiting_approval"
          | "cancelling"
          | "succeeded"
          | "failed"
          | "cancelled"
          | "interrupted"
        ),
        (
          | "queued"
          | "preparing"
          | "running"
          | "waiting_approval"
          | "cancelling"
          | "succeeded"
          | "failed"
          | "cancelled"
          | "interrupted"
        ),
        (
          | "queued"
          | "preparing"
          | "running"
          | "waiting_approval"
          | "cancelling"
          | "succeeded"
          | "failed"
          | "cancelled"
          | "interrupted"
        )
      ]
    | [
        (
          | "queued"
          | "preparing"
          | "running"
          | "waiting_approval"
          | "cancelling"
          | "succeeded"
          | "failed"
          | "cancelled"
          | "interrupted"
        ),
        (
          | "queued"
          | "preparing"
          | "running"
          | "waiting_approval"
          | "cancelling"
          | "succeeded"
          | "failed"
          | "cancelled"
          | "interrupted"
        ),
        (
          | "queued"
          | "preparing"
          | "running"
          | "waiting_approval"
          | "cancelling"
          | "succeeded"
          | "failed"
          | "cancelled"
          | "interrupted"
        ),
        (
          | "queued"
          | "preparing"
          | "running"
          | "waiting_approval"
          | "cancelling"
          | "succeeded"
          | "failed"
          | "cancelled"
          | "interrupted"
        ),
        (
          | "queued"
          | "preparing"
          | "running"
          | "waiting_approval"
          | "cancelling"
          | "succeeded"
          | "failed"
          | "cancelled"
          | "interrupted"
        ),
        (
          | "queued"
          | "preparing"
          | "running"
          | "waiting_approval"
          | "cancelling"
          | "succeeded"
          | "failed"
          | "cancelled"
          | "interrupted"
        )
      ]
    | [
        (
          | "queued"
          | "preparing"
          | "running"
          | "waiting_approval"
          | "cancelling"
          | "succeeded"
          | "failed"
          | "cancelled"
          | "interrupted"
        ),
        (
          | "queued"
          | "preparing"
          | "running"
          | "waiting_approval"
          | "cancelling"
          | "succeeded"
          | "failed"
          | "cancelled"
          | "interrupted"
        ),
        (
          | "queued"
          | "preparing"
          | "running"
          | "waiting_approval"
          | "cancelling"
          | "succeeded"
          | "failed"
          | "cancelled"
          | "interrupted"
        ),
        (
          | "queued"
          | "preparing"
          | "running"
          | "waiting_approval"
          | "cancelling"
          | "succeeded"
          | "failed"
          | "cancelled"
          | "interrupted"
        ),
        (
          | "queued"
          | "preparing"
          | "running"
          | "waiting_approval"
          | "cancelling"
          | "succeeded"
          | "failed"
          | "cancelled"
          | "interrupted"
        ),
        (
          | "queued"
          | "preparing"
          | "running"
          | "waiting_approval"
          | "cancelling"
          | "succeeded"
          | "failed"
          | "cancelled"
          | "interrupted"
        ),
        (
          | "queued"
          | "preparing"
          | "running"
          | "waiting_approval"
          | "cancelling"
          | "succeeded"
          | "failed"
          | "cancelled"
          | "interrupted"
        )
      ]
    | [
        (
          | "queued"
          | "preparing"
          | "running"
          | "waiting_approval"
          | "cancelling"
          | "succeeded"
          | "failed"
          | "cancelled"
          | "interrupted"
        ),
        (
          | "queued"
          | "preparing"
          | "running"
          | "waiting_approval"
          | "cancelling"
          | "succeeded"
          | "failed"
          | "cancelled"
          | "interrupted"
        ),
        (
          | "queued"
          | "preparing"
          | "running"
          | "waiting_approval"
          | "cancelling"
          | "succeeded"
          | "failed"
          | "cancelled"
          | "interrupted"
        ),
        (
          | "queued"
          | "preparing"
          | "running"
          | "waiting_approval"
          | "cancelling"
          | "succeeded"
          | "failed"
          | "cancelled"
          | "interrupted"
        ),
        (
          | "queued"
          | "preparing"
          | "running"
          | "waiting_approval"
          | "cancelling"
          | "succeeded"
          | "failed"
          | "cancelled"
          | "interrupted"
        ),
        (
          | "queued"
          | "preparing"
          | "running"
          | "waiting_approval"
          | "cancelling"
          | "succeeded"
          | "failed"
          | "cancelled"
          | "interrupted"
        ),
        (
          | "queued"
          | "preparing"
          | "running"
          | "waiting_approval"
          | "cancelling"
          | "succeeded"
          | "failed"
          | "cancelled"
          | "interrupted"
        ),
        (
          | "queued"
          | "preparing"
          | "running"
          | "waiting_approval"
          | "cancelling"
          | "succeeded"
          | "failed"
          | "cancelled"
          | "interrupted"
        )
      ]
    | [
        (
          | "queued"
          | "preparing"
          | "running"
          | "waiting_approval"
          | "cancelling"
          | "succeeded"
          | "failed"
          | "cancelled"
          | "interrupted"
        ),
        (
          | "queued"
          | "preparing"
          | "running"
          | "waiting_approval"
          | "cancelling"
          | "succeeded"
          | "failed"
          | "cancelled"
          | "interrupted"
        ),
        (
          | "queued"
          | "preparing"
          | "running"
          | "waiting_approval"
          | "cancelling"
          | "succeeded"
          | "failed"
          | "cancelled"
          | "interrupted"
        ),
        (
          | "queued"
          | "preparing"
          | "running"
          | "waiting_approval"
          | "cancelling"
          | "succeeded"
          | "failed"
          | "cancelled"
          | "interrupted"
        ),
        (
          | "queued"
          | "preparing"
          | "running"
          | "waiting_approval"
          | "cancelling"
          | "succeeded"
          | "failed"
          | "cancelled"
          | "interrupted"
        ),
        (
          | "queued"
          | "preparing"
          | "running"
          | "waiting_approval"
          | "cancelling"
          | "succeeded"
          | "failed"
          | "cancelled"
          | "interrupted"
        ),
        (
          | "queued"
          | "preparing"
          | "running"
          | "waiting_approval"
          | "cancelling"
          | "succeeded"
          | "failed"
          | "cancelled"
          | "interrupted"
        ),
        (
          | "queued"
          | "preparing"
          | "running"
          | "waiting_approval"
          | "cancelling"
          | "succeeded"
          | "failed"
          | "cancelled"
          | "interrupted"
        ),
        (
          | "queued"
          | "preparing"
          | "running"
          | "waiting_approval"
          | "cancelling"
          | "succeeded"
          | "failed"
          | "cancelled"
          | "interrupted"
        )
      ]
    | [
        (
          | "queued"
          | "preparing"
          | "running"
          | "waiting_approval"
          | "cancelling"
          | "succeeded"
          | "failed"
          | "cancelled"
          | "interrupted"
        ),
        (
          | "queued"
          | "preparing"
          | "running"
          | "waiting_approval"
          | "cancelling"
          | "succeeded"
          | "failed"
          | "cancelled"
          | "interrupted"
        ),
        (
          | "queued"
          | "preparing"
          | "running"
          | "waiting_approval"
          | "cancelling"
          | "succeeded"
          | "failed"
          | "cancelled"
          | "interrupted"
        ),
        (
          | "queued"
          | "preparing"
          | "running"
          | "waiting_approval"
          | "cancelling"
          | "succeeded"
          | "failed"
          | "cancelled"
          | "interrupted"
        ),
        (
          | "queued"
          | "preparing"
          | "running"
          | "waiting_approval"
          | "cancelling"
          | "succeeded"
          | "failed"
          | "cancelled"
          | "interrupted"
        ),
        (
          | "queued"
          | "preparing"
          | "running"
          | "waiting_approval"
          | "cancelling"
          | "succeeded"
          | "failed"
          | "cancelled"
          | "interrupted"
        ),
        (
          | "queued"
          | "preparing"
          | "running"
          | "waiting_approval"
          | "cancelling"
          | "succeeded"
          | "failed"
          | "cancelled"
          | "interrupted"
        ),
        (
          | "queued"
          | "preparing"
          | "running"
          | "waiting_approval"
          | "cancelling"
          | "succeeded"
          | "failed"
          | "cancelled"
          | "interrupted"
        ),
        (
          | "queued"
          | "preparing"
          | "running"
          | "waiting_approval"
          | "cancelling"
          | "succeeded"
          | "failed"
          | "cancelled"
          | "interrupted"
        ),
        (
          | "queued"
          | "preparing"
          | "running"
          | "waiting_approval"
          | "cancelling"
          | "succeeded"
          | "failed"
          | "cancelled"
          | "interrupted"
        )
      ];
  branch?: string;
  trigger?: "manual" | "git_poll" | "git_hook" | "schedule" | "rerun";
  before?: number;
  limit?: number;
}
/**
 * pipeline.run.list: result.
 *
 * This interface was referenced by `IpcV1`'s JSON-Schema
 * via the `definition` "PipelineRunListResult".
 */
export interface PipelineRunListResult {
  runs: {
    run_id: string;
    number: number;
    trigger: string;
    branch: string | null;
    commit: string;
    pipeline_name: string;
    state: string;
    created_at: string;
    started_at: string | null;
    finished_at: string | null;
    /**
     * The release ID (rid) the run produced, if any.
     */
    release: string | null;
  }[];
  next_before: number | null;
}
/**
 * pipeline.run.rerun: input.
 *
 * This interface was referenced by `IpcV1`'s JSON-Schema
 * via the `definition` "PipelineRunRerunInput".
 */
export interface PipelineRunRerunInput {
  run_id: string;
  only_failed?: boolean;
}
/**
 * pipeline.run.rerun: result.
 *
 * This interface was referenced by `IpcV1`'s JSON-Schema
 * via the `definition` "PipelineRunRerunResult".
 */
export interface PipelineRunRerunResult {
  job_id: Uuid;
  /**
   * null when skipped.
   */
  run_id: Uuid | null;
  number: number | null;
  state: JobState;
  stream: string;
  skipped: boolean;
  /**
   * The run that made this one skip.
   */
  active_run: Uuid | null;
  /**
   * Runs cancelled by cancel_previous.
   */
  cancelled: {
    run_id: Uuid;
    number: number;
  }[];
  /**
   * The stages the re-run runs; null when it runs them all.
   */
  stages: string[] | null;
}
/**
 * pipeline.run.start: input.
 *
 * This interface was referenced by `IpcV1`'s JSON-Schema
 * via the `definition` "PipelineRunStartInput".
 */
export interface PipelineRunStartInput {
  ref?: string;
}
/**
 * pipeline.run.start: result.
 *
 * This interface was referenced by `IpcV1`'s JSON-Schema
 * via the `definition` "PipelineRunStartResult".
 */
export interface PipelineRunStartResult {
  job_id: Uuid;
  /**
   * null when skipped.
   */
  run_id: Uuid | null;
  number: number | null;
  state: JobState;
  stream: string;
  skipped: boolean;
  /**
   * The run that made this one skip.
   */
  active_run: Uuid | null;
  /**
   * Runs cancelled by cancel_previous.
   */
  cancelled: {
    run_id: Uuid;
    number: number;
  }[];
}
/**
 * pipeline.save: input.
 *
 * This interface was referenced by `IpcV1`'s JSON-Schema
 * via the `definition` "PipelineSaveInput".
 */
export interface PipelineSaveInput {
  /**
   * The draft pipeline.json, parsed.
   */
  pipeline: {};
  /**
   * pipeline.json as the draft started from it (pipeline.get), or null.
   */
  base: {} | null;
  /**
   * Node positions for .veltrix/ui/pipeline.layout.json; omitted or null leaves it as it is.
   */
  layout?: {
    nodes: {
      [k: string]:
        | {
            x: number;
            y: number;
          }
        | undefined;
    };
  } | null;
  /**
   * Save even though pipeline.json changed on disk since base.
   */
  overwrite?: boolean;
}
/**
 * pipeline.save: result.
 *
 * This interface was referenced by `IpcV1`'s JSON-Schema
 * via the `definition` "PipelineSaveResult".
 */
export interface PipelineSaveResult {
  /**
   * The files written, relative to the project's folder (none when nothing changed).
   */
  written: string[];
  config_hash: string;
  /**
   * How many sensitive changes were confirmed and approved.
   */
  approved_changes: number;
}
/**
 * pipeline.validate: input.
 *
 * This interface was referenced by `IpcV1`'s JSON-Schema
 * via the `definition` "PipelineValidateInput".
 */
export interface PipelineValidateInput {
  /**
   * The draft pipeline.json, parsed.
   */
  pipeline: {};
}
/**
 * pipeline.validate: result.
 *
 * This interface was referenced by `IpcV1`'s JSON-Schema
 * via the `definition` "PipelineValidateResult".
 */
export interface PipelineValidateResult {
  /**
   * No errors (warnings may remain).
   */
  valid: boolean;
  findings: ConfigFinding[];
}
/**
 * A project (FR-01; E11-02): a folder in a Git repository, in a workspace.
 *
 * This interface was referenced by `IpcV1`'s JSON-Schema
 * via the `definition` "Project".
 */
export interface Project {
  project_id: Uuid;
  workspace_id: Uuid;
  name: string;
  /**
   * Lowercase letters, digits and hyphens; unique among projects.
   */
  slug: string;
  /**
   * The project's folder (absolute).
   */
  path: string;
  /**
   * The repository's top folder (absolute, canonical).
   */
  repository: string;
  /**
   * The folder relative to the repository's top folder, with / between names; . when it is the top folder.
   */
  root: string;
  /**
   * What discovery found (E14); null until then.
   */
  stack: {
    language: ("php" | "node") | null;
    framework: string | null;
    app_type: ("server" | "ssr" | "static") | null;
  };
  /**
   * Its environments, oldest first; empty until it has some.
   */
  environments: {
    name: string;
    kind: "local" | "development" | "testing" | "staging" | "production";
  }[];
  status: "active" | "archived";
  created_at: Timestamp;
  archived_at: Timestamp | null;
  /**
   * The repository's trust as last recorded: untrusted while it waits for a decision or was declined (reduced trust).
   */
  git_trust: "none_needed" | "trusted" | "untrusted";
}
/**
 * project.add: input.
 *
 * This interface was referenced by `IpcV1`'s JSON-Schema
 * via the `definition` "ProjectAddInput".
 */
export interface ProjectAddInput {
  /**
   * Absolute path of the folder.
   */
  path: string;
  workspace_id: Uuid;
  /**
   * Shown as written, without leading or trailing spaces; the folder's name when left out.
   */
  name?: string;
  /**
   * Run git init in the folder when it isn't in a repository.
   */
  init_git?: boolean;
}
/**
 * project.add: result.
 *
 * This interface was referenced by `IpcV1`'s JSON-Schema
 * via the `definition` "ProjectAddResult".
 */
export interface ProjectAddResult {
  project: Project;
  /**
   * The repository's trust, as repository.inspect answers it.
   */
  trust: {
    /**
     * The top folder, canonical.
     */
    repository: string;
    /**
     * SHA-256 of the executable keys and values; null when there are none.
     */
    config_hash: string | null;
    /**
     * none_needed: no executable keys; trusted / declined: decided for this hash; undecided: ask the user.
     */
    trust: "none_needed" | "trusted" | "declined" | "undecided";
    /**
     * A decision exists, but for an earlier configuration.
     */
    changed: boolean;
    keys: {
      key: string;
      value: string;
      scope: "local" | "worktree";
      origin: string;
    }[];
  };
}
/**
 * project.archive: input.
 *
 * This interface was referenced by `IpcV1`'s JSON-Schema
 * via the `definition` "ProjectArchiveInput".
 */
export interface ProjectArchiveInput {}
/**
 * project.archive: result.
 *
 * This interface was referenced by `IpcV1`'s JSON-Schema
 * via the `definition` "ProjectArchiveResult".
 */
export interface ProjectArchiveResult {
  project: Project;
}
/**
 * project.caches.clear: input.
 *
 * This interface was referenced by `IpcV1`'s JSON-Schema
 * via the `definition` "ProjectCachesClearInput".
 */
export interface ProjectCachesClearInput {}
/**
 * project.caches.clear: result.
 *
 * This interface was referenced by `IpcV1`'s JSON-Schema
 * via the `definition` "ProjectCachesClearResult".
 */
export interface ProjectCachesClearResult {
  /**
   * Cache volumes removed.
   */
  volumes: number;
  /**
   * Derived job images removed.
   */
  images: number;
}
/**
 * project.config.approve: input.
 *
 * This interface was referenced by `IpcV1`'s JSON-Schema
 * via the `definition` "ProjectConfigApproveInput".
 */
export interface ProjectConfigApproveInput {
  /**
   * SHA-256, lowercase hex, from project.config.review.
   */
  config_hash: string;
}
/**
 * project.config.approve: result.
 *
 * This interface was referenced by `IpcV1`'s JSON-Schema
 * via the `definition` "ProjectConfigApproveResult".
 */
export interface ProjectConfigApproveResult {
  approved_hash: string;
  /**
   * How many sensitive changes were approved.
   */
  changes: number;
}
/**
 * project.config.review: input.
 *
 * This interface was referenced by `IpcV1`'s JSON-Schema
 * via the `definition` "ProjectConfigReviewInput".
 */
export interface ProjectConfigReviewInput {}
/**
 * project.config.review: result.
 *
 * This interface was referenced by `IpcV1`'s JSON-Schema
 * via the `definition` "ProjectConfigReviewResult".
 */
export interface ProjectConfigReviewResult {
  /**
   * The configuration under review: 64 lowercase hex digits (Config Spec §3.8).
   */
  config_hash: string;
  /**
   * The last approved configuration hash; null before the first approval.
   */
  approved_hash: string | null;
  /**
   * No approval yet: compared with an empty configuration, so every sensitive part is listed.
   */
  first: boolean;
  changes: SensitiveChange[];
}
/**
 * project.delete: input.
 *
 * This interface was referenced by `IpcV1`'s JSON-Schema
 * via the `definition` "ProjectDeleteInput".
 */
export interface ProjectDeleteInput {
  /**
   * The project's name, typed by the user to confirm.
   */
  confirm_name: string;
}
/**
 * project.delete: result.
 *
 * This interface was referenced by `IpcV1`'s JSON-Schema
 * via the `definition` "ProjectDeleteResult".
 */
export interface ProjectDeleteResult {
  project_id: string;
  name: string;
  /**
   * The repository's record and trust decision were forgotten too: no other project uses it.
   */
  repository_forgotten: boolean;
  /**
   * Rows removed, by kind (runs, jobs, discovery_results, ...); kinds with none are left out.
   */
  removed: {
    [k: string]: number | undefined;
  };
  /**
   * Build caches were cleared (false when no container runtime was running).
   */
  caches_cleared: boolean;
}
/**
 * project.get: input.
 *
 * This interface was referenced by `IpcV1`'s JSON-Schema
 * via the `definition` "ProjectGetInput".
 */
export interface ProjectGetInput {}
/**
 * project.get: result.
 *
 * This interface was referenced by `IpcV1`'s JSON-Schema
 * via the `definition` "ProjectGetResult".
 */
export interface ProjectGetResult {
  project: Project;
  git:
    | {
        state: "ready";
        /**
         * The current branch; null when HEAD is detached.
         */
        branch: string | null;
        /**
         * The newest commit that touches the project's folder; null before the first commit.
         */
        commit: {
          sha: string;
          subject: string;
          author: string;
          /**
           * The author date, strict ISO 8601.
           */
          committed_at: string;
        } | null;
        /**
         * Changed, unmerged and untracked paths in the project's folder.
         */
        changes: number;
        upstream: string | null;
        ahead: number;
        behind: number;
      }
    | {
        state: "unavailable";
        code: string;
        message: string;
      };
  /**
   * The project's .veltrix/ folder, checked as it is on disk at each call (E13-05; owner decisions 2026-12-09): every file except ui/, committed or not. Edits made outside VELTRIX are seen here; errors block runs until fixed.
   */
  config:
    | {
        /**
         * No .veltrix/ folder yet.
         */
        state: "missing";
      }
    | {
        /**
         * invalid: at least one error; runs are blocked.
         */
        state: "valid" | "invalid";
        /**
         * The configuration hash (Config Spec §3.8); null if the folder couldn't be read.
         */
        hash: string | null;
        errors: number;
        warnings: number;
        findings: ConfigFinding[];
        /**
         * Rules that weren't run, because what they need (the catalogue, for example) isn't available.
         */
        not_checked: {
          rule: string;
          reason: string;
        }[];
        /**
         * Against the last approved configuration (E13-06); null when the files can't all be read.
         */
        review: {
          /**
           * Sensitive changes wait for approval: runs that use this configuration are held.
           */
          needed: boolean;
          first: boolean;
          changes: number;
        } | null;
      };
  next_action: {
    /**
     * review_trust: the repository's Git settings wait for a trust decision. analyse: discovery hasn't analysed it. review_discovery: discovery's latest result has questions to answer (E17-01). write_files: the answers are saved; the files wait to be previewed and written (E17-03).
     */
    id: "review_trust" | "analyse" | "review_discovery" | "write_files";
    /**
     * false when the story that does it isn't built yet: say what's next without a button.
     */
    available: boolean;
  } | null;
  /**
   * Where discovery stands (E14-07; owner decision 2026-12-10): none (never run), current, running, rerunning (its input files changed since the last run, so a run was started; job_id is it), or stale (changed, but no run could start).
   */
  discovery: {
    state: "none" | "current" | "running" | "rerunning" | "stale";
    job_id?: Uuid;
  };
}
/**
 * project.list: input.
 *
 * This interface was referenced by `IpcV1`'s JSON-Schema
 * via the `definition` "ProjectListInput".
 */
export interface ProjectListInput {
  /**
   * A UUID in lowercase hyphenated form (UUIDv7 for VELTRIX IDs).
   */
  workspace_id?: string;
  /**
   * Also archived projects, after the active ones.
   */
  include_archived?: boolean;
}
/**
 * project.list: result.
 *
 * This interface was referenced by `IpcV1`'s JSON-Schema
 * via the `definition` "ProjectListResult".
 */
export interface ProjectListResult {
  projects: Project[];
}
/**
 * project.move: input.
 *
 * This interface was referenced by `IpcV1`'s JSON-Schema
 * via the `definition` "ProjectMoveInput".
 */
export interface ProjectMoveInput {
  workspace_id: Uuid;
}
/**
 * project.move: result.
 *
 * This interface was referenced by `IpcV1`'s JSON-Schema
 * via the `definition` "ProjectMoveResult".
 */
export interface ProjectMoveResult {
  project: Project;
}
/**
 * project.rename: input.
 *
 * This interface was referenced by `IpcV1`'s JSON-Schema
 * via the `definition` "ProjectRenameInput".
 */
export interface ProjectRenameInput {
  /**
   * Shown as written, without leading or trailing spaces.
   */
  name: string;
}
/**
 * project.rename: result.
 *
 * This interface was referenced by `IpcV1`'s JSON-Schema
 * via the `definition` "ProjectRenameResult".
 */
export interface ProjectRenameResult {
  project: Project;
}
/**
 * project.restore: input.
 *
 * This interface was referenced by `IpcV1`'s JSON-Schema
 * via the `definition` "ProjectRestoreInput".
 */
export interface ProjectRestoreInput {}
/**
 * project.restore: result.
 *
 * This interface was referenced by `IpcV1`'s JSON-Schema
 * via the `definition` "ProjectRestoreResult".
 */
export interface ProjectRestoreResult {
  project: Project;
}
/**
 * project.root.set: input.
 *
 * This interface was referenced by `IpcV1`'s JSON-Schema
 * via the `definition` "ProjectRootSetInput".
 */
export interface ProjectRootSetInput {
  root: string;
}
/**
 * project.root.set: result.
 *
 * This interface was referenced by `IpcV1`'s JSON-Schema
 * via the `definition` "ProjectRootSetResult".
 */
export interface ProjectRootSetResult {
  project: Project;
  discovery: {
    job_id: Uuid;
    state: JobState;
    stream: string;
  } | null;
}
/**
 * A project's own settings (FR-15 rule 3; E09-07), stored in the project's scope. Each overrides the global setting of the same name; null follows the global one.
 *
 * This interface was referenced by `IpcV1`'s JSON-Schema
 * via the `definition` "ProjectSettings".
 */
export interface ProjectSettings {
  /**
   * Guided or advanced for this project, or null to follow the global mode. Switching never changes configuration.
   */
  mode: ("guided" | "advanced") | null;
}
/**
 * data of a `recovered` event on the `engine` topic: what restart recovery did (Engine Spec §8.3). Sent once at start-up when there was anything to recover; the jobs stay findable with job.list.
 *
 * This interface was referenced by `IpcV1`'s JSON-Schema
 * via the `definition` "RecoveredData".
 */
export interface RecoveredData {
  interrupted_jobs: Uuid[];
  interrupted_runs: Uuid[];
  failed_change_plans: Uuid[];
  requeued: number;
  /**
   * Queued jobs whose kind has no runner: left queued.
   */
  unscheduled: Uuid[];
}
/**
 * release.get: input.
 *
 * This interface was referenced by `IpcV1`'s JSON-Schema
 * via the `definition` "ReleaseGetInput".
 */
export interface ReleaseGetInput {
  rid: string;
}
/**
 * release.get: result.
 *
 * This interface was referenced by `IpcV1`'s JSON-Schema
 * via the `definition` "ReleaseGetResult".
 */
export interface ReleaseGetResult {
  release: {
    release_id: string;
    rid: string;
    commit_sha: string;
    subject: string | null;
    branch: string | null;
    run_number: number;
    run_id: string;
    run_state: string;
    digest: string;
    digest_kind: string;
    platform: string;
    smoke_test: string;
    author: string;
    created_at: string;
    config_hash: string;
    dependencies_hash: string;
    catalogue_version: string;
    resolved_images: unknown;
    sbom: boolean;
    registry_digest: string | null;
    live: string[];
    previous: {} | null;
    commits_since_previous: unknown[];
    dependencies: unknown[];
    tests: unknown[];
    deployments: unknown[];
  };
}
/**
 * release.list: input.
 *
 * This interface was referenced by `IpcV1`'s JSON-Schema
 * via the `definition` "ReleaseListInput".
 */
export interface ReleaseListInput {}
/**
 * release.list: result.
 *
 * This interface was referenced by `IpcV1`'s JSON-Schema
 * via the `definition` "ReleaseListResult".
 */
export interface ReleaseListResult {
  releases: {
    release_id: string;
    rid: string;
    commit_sha: string;
    subject: string | null;
    branch: string | null;
    run_number: number;
    run_id: string;
    run_state: string;
    digest: string;
    digest_kind: string;
    platform: string;
    smoke_test: string;
    author: string;
    created_at: string;
    config_hash: string;
    dependencies_hash: string;
    catalogue_version: string;
    resolved_images: unknown;
    sbom: boolean;
    registry_digest: string | null;
    live: string[];
  }[];
}
/**
 * release.sbom.export: input.
 *
 * This interface was referenced by `IpcV1`'s JSON-Schema
 * via the `definition` "ReleaseSbomExportInput".
 */
export interface ReleaseSbomExportInput {
  rid: string;
  path: string;
}
/**
 * release.sbom.export: result.
 *
 * This interface was referenced by `IpcV1`'s JSON-Schema
 * via the `definition` "ReleaseSbomExportResult".
 */
export interface ReleaseSbomExportResult {
  path: string;
  bytes: number;
}
/**
 * release.transfer: input.
 *
 * This interface was referenced by `IpcV1`'s JSON-Schema
 * via the `definition` "ReleaseTransferInput".
 */
export interface ReleaseTransferInput {
  rid: string;
  environment: string;
}
/**
 * release.transfer: result.
 *
 * This interface was referenced by `IpcV1`'s JSON-Schema
 * via the `definition` "ReleaseTransferResult".
 */
export interface ReleaseTransferResult {
  job_id: Uuid;
  state: JobState;
  stream: string;
  server: EnvironmentServer;
  app_root: string;
}
/**
 * repository.inspect: input.
 *
 * This interface was referenced by `IpcV1`'s JSON-Schema
 * via the `definition` "RepositoryInspectInput".
 */
export interface RepositoryInspectInput {
  /**
   * Absolute path of the repository's top folder.
   */
  path: string;
}
/**
 * repository.inspect: result.
 *
 * This interface was referenced by `IpcV1`'s JSON-Schema
 * via the `definition` "RepositoryInspectResult".
 */
export interface RepositoryInspectResult {
  /**
   * The top folder, canonical.
   */
  repository: string;
  /**
   * SHA-256 of the executable keys and values; null when there are none.
   */
  config_hash: string | null;
  /**
   * none_needed: no executable keys; trusted / declined: decided for this hash; undecided: ask the user.
   */
  trust: "none_needed" | "trusted" | "declined" | "undecided";
  /**
   * A decision exists, but for an earlier configuration.
   */
  changed: boolean;
  keys: {
    key: string;
    value: string;
    scope: "local" | "worktree";
    origin: string;
  }[];
}
/**
 * repository.trust: input.
 *
 * This interface was referenced by `IpcV1`'s JSON-Schema
 * via the `definition` "RepositoryTrustInput".
 */
export interface RepositoryTrustInput {
  /**
   * Absolute path of the repository's top folder.
   */
  path: string;
  /**
   * SHA-256, lowercase hex.
   */
  config_hash: string;
  decision: "trust" | "decline";
}
/**
 * repository.trust: result.
 *
 * This interface was referenced by `IpcV1`'s JSON-Schema
 * via the `definition` "RepositoryTrustResult".
 */
export interface RepositoryTrustResult {
  repository: string;
  trust: "trusted" | "declined";
}
/**
 * params.meta (Engine Spec §4.4). operation_id is required for every operation that isn't class read; idempotency_key for idempotent ones; confirmation_token when repeating a call after approval.confirm (§4.11).
 *
 * This interface was referenced by `IpcV1`'s JSON-Schema
 * via the `definition` "RequestMeta".
 */
export interface RequestMeta {
  /**
   * A UUID in lowercase hyphenated form (UUIDv7 for VELTRIX IDs).
   */
  operation_id?: string;
  /**
   * A UUID in lowercase hyphenated form (UUIDv7 for VELTRIX IDs).
   */
  correlation_id?: string;
  project_id?: Uuid;
  idempotency_key?: string;
  timeout_ms?: number;
  /**
   * The single-use token from approval.confirm, sent when the call that returned CONFIRM_REQUIRED is repeated.
   */
  confirmation_token?: string;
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
/**
 * One item of the runtime capability check (Engine Spec §10.2). "not_run" is never "passed".
 *
 * This interface was referenced by `IpcV1`'s JSON-Schema
 * via the `definition` "RuntimeCapability".
 */
export interface RuntimeCapability {
  id:
    | "api_version"
    | "architecture"
    | "image_pull"
    | "networks_internal"
    | "volumes"
    | "resource_limits"
    | "bind_mount"
    | "dns_isolation"
    | "save_load"
    | "build"
    | "buildkit"
    | "cross_platform";
  /**
   * yes; no; tests: test steps need it; cross_target: needed when a target server's architecture differs; info: informational.
   */
  required: "yes" | "no" | "tests" | "cross_target" | "info";
  status: "passed" | "failed" | "not_run" | "info";
  detail: string;
  guidance?:
    | "update_runtime"
    | "check_network"
    | "enable_cgroups"
    | "share_data_folder"
    | "dns_fallback"
    | "install_cli"
    | "install_buildx"
    | "enable_emulation";
}
/**
 * runtime.check: input.
 *
 * This interface was referenced by `IpcV1`'s JSON-Schema
 * via the `definition` "RuntimeCheckInput".
 */
export interface RuntimeCheckInput {}
/**
 * runtime.check: result.
 *
 * This interface was referenced by `IpcV1`'s JSON-Schema
 * via the `definition` "RuntimeCheckResult".
 */
export interface RuntimeCheckResult {
  job_id: Uuid;
  state: JobState;
  stream: string;
}
/**
 * runtime.detect: input.
 *
 * This interface was referenced by `IpcV1`'s JSON-Schema
 * via the `definition` "RuntimeDetectInput".
 */
export interface RuntimeDetectInput {}
/**
 * runtime.detect: result.
 *
 * This interface was referenced by `IpcV1`'s JSON-Schema
 * via the `definition` "RuntimeDetectResult".
 */
export interface RuntimeDetectResult {
  runtime: RuntimeStatus;
  /**
   * The endpoint in use.
   */
  endpoint: string | null;
  /**
   * The endpoint chosen in Settings; null for automatic detection.
   */
  selected_endpoint: string | null;
  candidates: {
    endpoint: string;
    /**
     * DOCKER_HOST, context:<name>, a product name, or selected.
     */
    source: string;
    status: "available" | "too_old" | "unreachable" | "missing" | "unsupported";
    info?: RuntimeInfo;
    message?: string;
  }[];
  /**
   * The cached capability check of the runtime in use; null until one has run.
   */
  capabilities: RuntimeReport | null;
}
/**
 * What a container runtime reports about itself (/version).
 *
 * This interface was referenced by `IpcV1`'s JSON-Schema
 * via the `definition` "RuntimeInfo".
 */
export interface RuntimeInfo {
  product: string;
  version: string;
  api_version: string;
  os: string;
  arch: string;
}
/**
 * A runtime capability check (Engine Spec §10.2): the job result of runtime.check, cached per runtime product, version and API version.
 *
 * This interface was referenced by `IpcV1`'s JSON-Schema
 * via the `definition` "RuntimeReport".
 */
export interface RuntimeReport {
  runtime: {
    product: string;
    version: string;
    api_version: string;
  };
  checked_at: Timestamp;
  /**
   * Every required ("yes") capability passed.
   */
  usable: boolean;
  capabilities: RuntimeCapability[];
}
/**
 * runtime.guide: input.
 *
 * This interface was referenced by `IpcV1`'s JSON-Schema
 * via the `definition` "RuntimeGuideInput".
 */
export interface RuntimeGuideInput {}
/**
 * runtime.guide: result.
 *
 * This interface was referenced by `IpcV1`'s JSON-Schema
 * via the `definition` "RuntimeGuideResult".
 */
export interface RuntimeGuideResult {
  state: "missing" | "too_old" | "unchecked" | "unusable" | "ready";
  title: string;
  explanation: string;
  /**
   * The runtime in use, or the one that is too old; null when none answers.
   */
  runtime: {
    product: string;
    version: string;
    /**
     * Where it was found: a product name, DOCKER_HOST, context:<name> or selected.
     */
    source: string;
  } | null;
  /**
   * Licence terms of the runtime in use, when they can require payment (Docker Desktop, OrbStack).
   */
  licence_note?: string;
  /**
   * Runtimes to install on this OS, free and open-source first.
   */
  options: {
    id: string;
    name: string;
    licence: "open_source" | "free_personal" | "paid_for_larger_organisations";
    licence_note: string;
    url: string;
    install: string;
  }[];
  /**
   * One per failed capability with guidance, with steps for the product in use.
   */
  fixes: {
    capability: string;
    required: string;
    guidance: string;
    title: string;
    detail: string;
    steps: string[];
  }[];
}
/**
 * runtime.select: input.
 *
 * This interface was referenced by `IpcV1`'s JSON-Schema
 * via the `definition` "RuntimeSelectInput".
 */
export interface RuntimeSelectInput {
  endpoint: string | null;
}
/**
 * runtime.select: result.
 *
 * This interface was referenced by `IpcV1`'s JSON-Schema
 * via the `definition` "RuntimeSelectResult".
 */
export interface RuntimeSelectResult {
  runtime: RuntimeStatus;
  /**
   * The endpoint in use.
   */
  endpoint: string | null;
  /**
   * The endpoint chosen in Settings; null for automatic detection.
   */
  selected_endpoint: string | null;
  candidates: {
    endpoint: string;
    /**
     * DOCKER_HOST, context:<name>, a product name, or selected.
     */
    source: string;
    status: "available" | "too_old" | "unreachable" | "missing" | "unsupported";
    info?: RuntimeInfo;
    message?: string;
  }[];
  /**
   * The cached capability check of the runtime in use; null until one has run.
   */
  capabilities: RuntimeReport | null;
}
/**
 * secret.delete: input.
 *
 * This interface was referenced by `IpcV1`'s JSON-Schema
 * via the `definition` "SecretDeleteInput".
 */
export interface SecretDeleteInput {
  scope: "pipeline" | "environment";
  /**
   * The environment, for scope environment.
   */
  environment?: string;
  name: string;
}
/**
 * secret.delete: result.
 *
 * This interface was referenced by `IpcV1`'s JSON-Schema
 * via the `definition` "SecretDeleteResult".
 */
export interface SecretDeleteResult {
  name: string;
  deleted: boolean;
}
/**
 * secret.list: input.
 *
 * This interface was referenced by `IpcV1`'s JSON-Schema
 * via the `definition` "SecretListInput".
 */
export interface SecretListInput {
  scope: "pipeline" | "environment";
  /**
   * The environment, for scope environment.
   */
  environment?: string;
}
/**
 * secret.list: result.
 *
 * This interface was referenced by `IpcV1`'s JSON-Schema
 * via the `definition` "SecretListResult".
 */
export interface SecretListResult {
  secrets: {
    name: string;
    description: string | null;
    version: number;
    created_at: string;
    updated_at: string;
  }[];
}
/**
 * secret.set: input.
 *
 * This interface was referenced by `IpcV1`'s JSON-Schema
 * via the `definition` "SecretSetInput".
 */
export interface SecretSetInput {
  scope: "pipeline" | "environment";
  /**
   * The environment, for scope environment.
   */
  environment?: string;
  name: string;
  value?: string;
  generate?: boolean;
}
/**
 * secret.set: result.
 *
 * This interface was referenced by `IpcV1`'s JSON-Schema
 * via the `definition` "SecretSetResult".
 */
export interface SecretSetResult {
  name: string;
  version: number;
  replaced: boolean;
  generated: boolean;
}
/**
 * server.add: input.
 *
 * This interface was referenced by `IpcV1`'s JSON-Schema
 * via the `definition` "ServerAddInput".
 */
export interface ServerAddInput {
  label: string;
  host: string;
  port?: number;
  login_user: string;
  expected_fingerprint?: string;
}
/**
 * server.add: result.
 *
 * This interface was referenced by `IpcV1`'s JSON-Schema
 * via the `definition` "ServerAddResult".
 */
export interface ServerAddResult {
  server_id: string;
  label: string;
  host: string;
  port: number;
  login_user: string | null;
  expected_fingerprint: string | null;
  os_id: string | null;
  os_version: string | null;
  arch: ("x86_64" | "arm64") | null;
  created_at: string;
  host_key: {
    fingerprint: string;
    key_type: string;
    trusted_at: string;
  } | null;
  key: {
    fingerprint: string;
    key_type: string;
    public_key: string | null;
  } | null;
}
/**
 * server.check: input.
 *
 * This interface was referenced by `IpcV1`'s JSON-Schema
 * via the `definition` "ServerCheckInput".
 */
export interface ServerCheckInput {
  server_id: string;
}
/**
 * server.check: result.
 *
 * This interface was referenced by `IpcV1`'s JSON-Schema
 * via the `definition` "ServerCheckResult".
 */
export interface ServerCheckResult {
  os_id: string | null;
  os_version: string | null;
  os_name: string | null;
  arch: ("x86_64" | "arm64") | null;
  machine: string;
  kex: string;
  server: {
    server_id: string;
    label: string;
    host: string;
    port: number;
    login_user: string | null;
    expected_fingerprint: string | null;
    os_id: string | null;
    os_version: string | null;
    arch: ("x86_64" | "arm64") | null;
    created_at: string;
    host_key: {
      fingerprint: string;
      key_type: string;
      trusted_at: string;
    } | null;
    key: {
      fingerprint: string;
      key_type: string;
      public_key: string | null;
    } | null;
  };
}
/**
 * server.hostkey.list: input.
 *
 * This interface was referenced by `IpcV1`'s JSON-Schema
 * via the `definition` "ServerHostkeyListInput".
 */
export interface ServerHostkeyListInput {
  server_id: string;
}
/**
 * server.hostkey.list: result.
 *
 * This interface was referenced by `IpcV1`'s JSON-Schema
 * via the `definition` "ServerHostkeyListResult".
 */
export interface ServerHostkeyListResult {
  keys: {
    fingerprint: string;
    key_type: string;
    trusted_at: string;
    superseded_at: string | null;
    current: boolean;
  }[];
}
/**
 * server.hostkey.probe: input.
 *
 * This interface was referenced by `IpcV1`'s JSON-Schema
 * via the `definition` "ServerHostkeyProbeInput".
 */
export interface ServerHostkeyProbeInput {
  server_id: string;
}
/**
 * server.hostkey.probe: result.
 *
 * This interface was referenced by `IpcV1`'s JSON-Schema
 * via the `definition` "ServerHostkeyProbeResult".
 */
export interface ServerHostkeyProbeResult {
  presented: {
    fingerprint: string;
    key_type: string;
    algorithm: string;
    host_key_algorithm: string;
  };
  state: "pinned" | "unknown" | "changed" | "pinned_from_expected";
  pinned: {
    fingerprint: string;
    key_type: string;
    trusted_at: string;
    superseded_at: string | null;
    current: boolean;
  } | null;
  expected_fingerprint: string | null;
  shared_with: {
    server_id: string;
    label: string;
  }[];
}
/**
 * server.hostkey.trust: input.
 *
 * This interface was referenced by `IpcV1`'s JSON-Schema
 * via the `definition` "ServerHostkeyTrustInput".
 */
export interface ServerHostkeyTrustInput {
  server_id: string;
  /**
   * The fingerprint the user is trusting (from server.hostkey.probe); refused if the server now presents another.
   */
  fingerprint: string;
}
/**
 * server.hostkey.trust: result.
 *
 * This interface was referenced by `IpcV1`'s JSON-Schema
 * via the `definition` "ServerHostkeyTrustResult".
 */
export interface ServerHostkeyTrustResult {
  key: {
    fingerprint: string;
    key_type: string;
    trusted_at: string;
    superseded_at: string | null;
    current: boolean;
  };
}
/**
 * server.inspect: input.
 *
 * This interface was referenced by `IpcV1`'s JSON-Schema
 * via the `definition` "ServerInspectInput".
 */
export interface ServerInspectInput {
  server_id: string;
}
/**
 * server.inspection.get: input.
 *
 * This interface was referenced by `IpcV1`'s JSON-Schema
 * via the `definition` "ServerInspectionGetInput".
 */
export interface ServerInspectionGetInput {
  server_id: string;
}
/**
 * server.inspection.get: result.
 *
 * This interface was referenced by `IpcV1`'s JSON-Schema
 * via the `definition` "ServerInspectionGetResult".
 */
export interface ServerInspectionGetResult {
  report: {
    report_id: string;
    inspection_hash: string;
    facts: {};
    verdicts: {
      id: string;
      verdict: "passed" | "failed" | "warning" | "unknown";
      detail: string;
    }[];
    created_at: string;
  } | null;
}
/**
 * server.inspect: result.
 *
 * This interface was referenced by `IpcV1`'s JSON-Schema
 * via the `definition` "ServerInspectResult".
 */
export interface ServerInspectResult {
  job_id: Uuid;
  state: JobState;
  stream: string;
}
/**
 * server.key.generate: input.
 *
 * This interface was referenced by `IpcV1`'s JSON-Schema
 * via the `definition` "ServerKeyGenerateInput".
 */
export interface ServerKeyGenerateInput {
  server_id: string;
  replace?: boolean;
}
/**
 * server.key.generate: result.
 *
 * This interface was referenced by `IpcV1`'s JSON-Schema
 * via the `definition` "ServerKeyGenerateResult".
 */
export interface ServerKeyGenerateResult {
  key: {
    credential_id: string;
    public_key: string;
    fingerprint: string;
    key_type: string;
  };
}
/**
 * server.key.get: input.
 *
 * This interface was referenced by `IpcV1`'s JSON-Schema
 * via the `definition` "ServerKeyGetInput".
 */
export interface ServerKeyGetInput {
  server_id: string;
}
/**
 * server.key.get: result.
 *
 * This interface was referenced by `IpcV1`'s JSON-Schema
 * via the `definition` "ServerKeyGetResult".
 */
export interface ServerKeyGetResult {
  key: {
    credential_id: string;
    public_key: string;
    fingerprint: string;
    key_type: string;
  } | null;
  login_user: string | null;
}
/**
 * server.key.import: input.
 *
 * This interface was referenced by `IpcV1`'s JSON-Schema
 * via the `definition` "ServerKeyImportInput".
 */
export interface ServerKeyImportInput {
  server_id: string;
  private_key: string;
  passphrase?: string;
  replace?: boolean;
}
/**
 * server.key.import: result.
 *
 * This interface was referenced by `IpcV1`'s JSON-Schema
 * via the `definition` "ServerKeyImportResult".
 */
export interface ServerKeyImportResult {
  key: {
    credential_id: string;
    public_key: string;
    fingerprint: string;
    key_type: string;
  };
}
/**
 * server.key.install: input.
 *
 * This interface was referenced by `IpcV1`'s JSON-Schema
 * via the `definition` "ServerKeyInstallInput".
 */
export interface ServerKeyInstallInput {
  server_id: string;
  password: string;
}
/**
 * server.key.install: result.
 *
 * This interface was referenced by `IpcV1`'s JSON-Schema
 * via the `definition` "ServerKeyInstallResult".
 */
export interface ServerKeyInstallResult {
  installed: boolean;
  already_present: boolean;
  verified: boolean;
  user: string;
}
/**
 * server.list: input.
 *
 * This interface was referenced by `IpcV1`'s JSON-Schema
 * via the `definition` "ServerListInput".
 */
export interface ServerListInput {}
/**
 * server.list: result.
 *
 * This interface was referenced by `IpcV1`'s JSON-Schema
 * via the `definition` "ServerListResult".
 */
export interface ServerListResult {
  servers: {
    server_id: string;
    label: string;
    host: string;
    port: number;
    login_user: string | null;
    expected_fingerprint: string | null;
    os_id: string | null;
    os_version: string | null;
    arch: ("x86_64" | "arm64") | null;
    created_at: string;
    host_key: {
      fingerprint: string;
      key_type: string;
      trusted_at: string;
    } | null;
    key: {
      fingerprint: string;
      key_type: string;
      public_key: string | null;
    } | null;
  }[];
}
/**
 * server.remove: input.
 *
 * This interface was referenced by `IpcV1`'s JSON-Schema
 * via the `definition` "ServerRemoveInput".
 */
export interface ServerRemoveInput {
  server_id: string;
}
/**
 * server.remove: result.
 *
 * This interface was referenced by `IpcV1`'s JSON-Schema
 * via the `definition` "ServerRemoveResult".
 */
export interface ServerRemoveResult {
  removed: boolean;
}
/**
 * App settings in the global scope (Engine Spec §4.12; E09-05, E09-06). settings.get returns every key, with its default when it was never set.
 *
 * This interface was referenced by `IpcV1`'s JSON-Schema
 * via the `definition` "Settings".
 */
export interface Settings {
  /**
   * Anonymous usage telemetry (NFR-16). Opt-in: false until the user turns it on.
   */
  telemetry: boolean;
  /**
   * Guided or advanced mode (UX §7). Guided for new installs; switching never changes configuration.
   */
  mode: "guided" | "advanced";
  /**
   * The user finished onboarding (UX S-01). False until then, so the app opens onboarding.
   */
  onboarding_completed: boolean;
  /**
   * Light or dark appearance, or the system's (default).
   */
  theme: "system" | "light" | "dark";
  /**
   * Container steps running at once across all projects (Engine Spec §6.2). null: half the logical CPUs, at least 1 (default).
   */
  limit_container_steps: number | null;
  /**
   * Pipeline runs at once per project (default 1).
   */
  limit_pipeline_runs: number;
  /**
   * SSH connections at once per server (default 2).
   */
  limit_ssh_per_server: number;
  /**
   * Git network operations at once (default 4).
   */
  limit_git_network: number;
  /**
   * Discovery runs at once (default 2).
   */
  limit_discovery: number;
  /**
   * Device authentication for high-risk confirmations where supported (SR-07; default true). Read-only here: settings.security.set changes it, with device authentication.
   */
  device_auth: boolean;
  /**
   * Check for updates at start-up and daily, and offer to install them (FR-26; E10-04). On unless turned off.
   */
  updates_enabled: boolean;
  /**
   * Which releases to offer: stable, or beta (which also gets stable ones). Stable unless chosen (E10-04).
   */
  update_channel: "stable" | "beta";
  /**
   * The workspace the app shows (E11-01); null or an archived or unknown one means the first active workspace.
   */
  current_workspace: Uuid | null;
}
/**
 * The settings to change, at least one; keys left out keep their value. Security settings aren't here (settings.security.set).
 *
 * This interface was referenced by `IpcV1`'s JSON-Schema
 * via the `definition` "SettingsChange".
 */
export interface SettingsChange {
  /**
   * Anonymous usage telemetry (NFR-16). Opt-in: false until the user turns it on.
   */
  telemetry?: boolean;
  /**
   * Guided or advanced mode (UX §7). Guided for new installs; switching never changes configuration.
   */
  mode?: "guided" | "advanced";
  /**
   * The user finished onboarding (UX S-01). False until then, so the app opens onboarding.
   */
  onboarding_completed?: boolean;
  /**
   * Light or dark appearance, or the system's (default).
   */
  theme?: "system" | "light" | "dark";
  /**
   * Container steps running at once across all projects (Engine Spec §6.2). null: half the logical CPUs, at least 1 (default).
   */
  limit_container_steps?: number | null;
  /**
   * Pipeline runs at once per project (default 1).
   */
  limit_pipeline_runs?: number;
  /**
   * SSH connections at once per server (default 2).
   */
  limit_ssh_per_server?: number;
  /**
   * Git network operations at once (default 4).
   */
  limit_git_network?: number;
  /**
   * Discovery runs at once (default 2).
   */
  limit_discovery?: number;
  /**
   * Check for updates at start-up and daily, and offer to install them (FR-26; E10-04). On unless turned off.
   */
  updates_enabled?: boolean;
  /**
   * Which releases to offer: stable, or beta (which also gets stable ones). Stable unless chosen (E10-04).
   */
  update_channel?: "stable" | "beta";
  /**
   * The workspace the app shows (E11-01); null or an archived or unknown one means the first active workspace.
   */
  current_workspace?: Uuid | null;
}
/**
 * settings.get: input.
 *
 * This interface was referenced by `IpcV1`'s JSON-Schema
 * via the `definition` "SettingsGetInput".
 */
export interface SettingsGetInput {}
/**
 * settings.get: result.
 *
 * This interface was referenced by `IpcV1`'s JSON-Schema
 * via the `definition` "SettingsGetResult".
 */
export interface SettingsGetResult {
  settings: Settings;
  project?: ProjectSettings1;
}
/**
 * Only when meta.project_id names a project.
 */
export interface ProjectSettings1 {
  /**
   * Guided or advanced for this project, or null to follow the global mode. Switching never changes configuration.
   */
  mode: ("guided" | "advanced") | null;
}
/**
 * settings.project.set: input.
 *
 * This interface was referenced by `IpcV1`'s JSON-Schema
 * via the `definition` "SettingsProjectSetInput".
 */
export interface SettingsProjectSetInput {
  mode: ("guided" | "advanced") | null;
}
/**
 * settings.project.set: result.
 *
 * This interface was referenced by `IpcV1`'s JSON-Schema
 * via the `definition` "SettingsProjectSetResult".
 */
export interface SettingsProjectSetResult {
  project: ProjectSettings;
}
/**
 * settings.security.set: input.
 *
 * This interface was referenced by `IpcV1`'s JSON-Schema
 * via the `definition` "SettingsSecuritySetInput".
 */
export interface SettingsSecuritySetInput {
  device_auth: boolean;
}
/**
 * settings.security.set: result.
 *
 * This interface was referenced by `IpcV1`'s JSON-Schema
 * via the `definition` "SettingsSecuritySetResult".
 */
export interface SettingsSecuritySetResult {
  settings: Settings;
}
/**
 * settings.set: input.
 *
 * This interface was referenced by `IpcV1`'s JSON-Schema
 * via the `definition` "SettingsSetInput".
 */
export interface SettingsSetInput {
  values: SettingsChange;
}
/**
 * settings.set: result.
 *
 * This interface was referenced by `IpcV1`'s JSON-Schema
 * via the `definition` "SettingsSetResult".
 */
export interface SettingsSetResult {
  settings: Settings;
}
/**
 * trigger.check: input.
 *
 * This interface was referenced by `IpcV1`'s JSON-Schema
 * via the `definition` "TriggerCheckInput".
 */
export interface TriggerCheckInput {}
/**
 * trigger.check: result.
 *
 * This interface was referenced by `IpcV1`'s JSON-Schema
 * via the `definition` "TriggerCheckResult".
 */
export interface TriggerCheckResult {
  project_id: string;
  triggers: {
    key: string;
    remote: string;
    branches: string[];
    interval_seconds: number;
    last_checked_at: string | null;
    next_check_at: string | null;
    failures: number;
    last_error: string | null;
    seen: {
      branch: string;
      commit: string | null;
      last_run_at: string | null;
    }[];
  }[];
  /**
   * The project's schedules (E23-04): the next moment, the last run started, and the runs missed in all while VELTRIX or the computer was off.
   */
  schedules: {
    key: string;
    cron: string;
    ref: string;
    catch_up: boolean;
    next_run_at: string | null;
    last_run_at: string | null;
    missed: number;
  }[];
}
/**
 * trigger.fire: input.
 *
 * This interface was referenced by `IpcV1`'s JSON-Schema
 * via the `definition` "TriggerFireInput".
 */
export interface TriggerFireInput {
  repo: string;
  event: "post-commit" | "post-merge" | "pre-push";
}
/**
 * trigger.fire: result.
 *
 * This interface was referenced by `IpcV1`'s JSON-Schema
 * via the `definition` "TriggerFireResult".
 */
export interface TriggerFireResult {
  started: boolean;
  reason:
    | "started"
    | "skipped"
    | "not_a_project"
    | "no_matching_trigger"
    | "generated_commit"
    | "detached_head"
    | "invalid_config";
  /**
   * The runs started (one per project in the repository whose trigger matched).
   */
  runs: {
    project_id: string;
    run_id: string;
    number: number;
  }[];
}
/**
 * trigger.status: input.
 *
 * This interface was referenced by `IpcV1`'s JSON-Schema
 * via the `definition` "TriggerStatusInput".
 */
export interface TriggerStatusInput {}
/**
 * trigger.status: result.
 *
 * This interface was referenced by `IpcV1`'s JSON-Schema
 * via the `definition` "TriggerStatusResult".
 */
export interface TriggerStatusResult {
  project_id: string;
  triggers: {
    key: string;
    remote: string;
    branches: string[];
    interval_seconds: number;
    last_checked_at: string | null;
    next_check_at: string | null;
    failures: number;
    last_error: string | null;
    seen: {
      branch: string;
      commit: string | null;
      last_run_at: string | null;
    }[];
  }[];
  /**
   * The project's schedules (E23-04): the next moment, the last run started, and the runs missed in all while VELTRIX or the computer was off.
   */
  schedules: {
    key: string;
    cron: string;
    ref: string;
    catch_up: boolean;
    next_run_at: string | null;
    last_run_at: string | null;
    missed: number;
  }[];
}
/**
 * A workspace (FR-01; E11-01): a named group of projects.
 *
 * This interface was referenced by `IpcV1`'s JSON-Schema
 * via the `definition` "Workspace".
 */
export interface Workspace {
  workspace_id: Uuid;
  name: string;
  created_at: Timestamp;
  /**
   * When it was archived; null while active.
   */
  archived_at: Timestamp | null;
  /**
   * Its projects that aren't archived.
   */
  active_projects: number;
}
/**
 * workspace.archive: input.
 *
 * This interface was referenced by `IpcV1`'s JSON-Schema
 * via the `definition` "WorkspaceArchiveInput".
 */
export interface WorkspaceArchiveInput {
  workspace_id: Uuid;
}
/**
 * workspace.archive: result.
 *
 * This interface was referenced by `IpcV1`'s JSON-Schema
 * via the `definition` "WorkspaceArchiveResult".
 */
export interface WorkspaceArchiveResult {
  workspace: Workspace;
}
/**
 * workspace.create: input.
 *
 * This interface was referenced by `IpcV1`'s JSON-Schema
 * via the `definition` "WorkspaceCreateInput".
 */
export interface WorkspaceCreateInput {
  /**
   * Shown as written, without leading or trailing spaces; unique among active workspaces, ignoring case.
   */
  name: string;
}
/**
 * workspace.create: result.
 *
 * This interface was referenced by `IpcV1`'s JSON-Schema
 * via the `definition` "WorkspaceCreateResult".
 */
export interface WorkspaceCreateResult {
  workspace: Workspace;
}
/**
 * workspace.list: input.
 *
 * This interface was referenced by `IpcV1`'s JSON-Schema
 * via the `definition` "WorkspaceListInput".
 */
export interface WorkspaceListInput {
  include_archived?: boolean;
}
/**
 * workspace.list: result.
 *
 * This interface was referenced by `IpcV1`'s JSON-Schema
 * via the `definition` "WorkspaceListResult".
 */
export interface WorkspaceListResult {
  workspaces: Workspace[];
}
/**
 * workspace.rename: input.
 *
 * This interface was referenced by `IpcV1`'s JSON-Schema
 * via the `definition` "WorkspaceRenameInput".
 */
export interface WorkspaceRenameInput {
  workspace_id: Uuid;
  /**
   * Shown as written, without leading or trailing spaces; unique among active workspaces, ignoring case.
   */
  name: string;
}
/**
 * workspace.rename: result.
 *
 * This interface was referenced by `IpcV1`'s JSON-Schema
 * via the `definition` "WorkspaceRenameResult".
 */
export interface WorkspaceRenameResult {
  workspace: Workspace;
}
/**
 * workspace.restore: input.
 *
 * This interface was referenced by `IpcV1`'s JSON-Schema
 * via the `definition` "WorkspaceRestoreInput".
 */
export interface WorkspaceRestoreInput {
  workspace_id: Uuid;
}
/**
 * workspace.restore: result.
 *
 * This interface was referenced by `IpcV1`'s JSON-Schema
 * via the `definition` "WorkspaceRestoreResult".
 */
export interface WorkspaceRestoreResult {
  workspace: Workspace;
}
