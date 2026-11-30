// Generated from schemas/ipc/v1 by scripts/generate.mjs. Do not edit; run `pnpm generate:ipc`.
import type {
  AuditExportParams,
  AuditExportResult,
  AuditListParams,
  AuditListResult,
  AuditVerifyParams,
  AuditVerifyResult,
  EngineDebugLoggingParams,
  EngineDebugLoggingResult,
  EngineHelloParams,
  EngineHelloResult,
  EngineShutdownParams,
  EngineShutdownResult,
  EngineStatusParams,
  EngineStatusResult,
} from "./generated";

/** Every IPC method with a schema, and the protocol minor that added it. */
export const METHODS = {
  "audit.export": { since: "1.0" },
  "audit.list": { since: "1.0" },
  "audit.verify": { since: "1.0" },
  "engine.debug_logging": { since: "1.0" },
  "engine.hello": { since: "1.0" },
  "engine.shutdown": { since: "1.0" },
  "engine.status": { since: "1.0" },
} as const;

export type Method = keyof typeof METHODS;

/** Params and result types per method. */
export interface MethodTypes {
  "audit.export": { params: AuditExportParams; result: AuditExportResult };
  "audit.list": { params: AuditListParams; result: AuditListResult };
  "audit.verify": { params: AuditVerifyParams; result: AuditVerifyResult };
  "engine.debug_logging": { params: EngineDebugLoggingParams; result: EngineDebugLoggingResult };
  "engine.hello": { params: EngineHelloParams; result: EngineHelloResult };
  "engine.shutdown": { params: EngineShutdownParams; result: EngineShutdownResult };
  "engine.status": { params: EngineStatusParams; result: EngineStatusResult };
}
