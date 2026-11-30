// Generated from schemas/ipc/v1 by packages/ipc-types/scripts/generate.mjs. Do not edit;
// run `pnpm generate:ipc`.

use super::handshake::ClientKind;
use crate::registry::{Operation, OperationClass};

/// Every operation with a schema (Engine Spec §4.12). Anything else is rejected.
pub const OPERATIONS: &[Operation] = &[
    Operation {
        method: "audit.export",
        since: "1.0",
        class: OperationClass::Read,
        job: false,
        idempotent: false,
        clients: &[ClientKind::Desktop],
        envelope: true,
        input: "AuditExportInput",
    },
    Operation {
        method: "audit.list",
        since: "1.0",
        class: OperationClass::Read,
        job: false,
        idempotent: false,
        clients: &[ClientKind::Desktop],
        envelope: true,
        input: "AuditListInput",
    },
    Operation {
        method: "audit.verify",
        since: "1.0",
        class: OperationClass::Read,
        job: false,
        idempotent: false,
        clients: &[ClientKind::Desktop],
        envelope: true,
        input: "AuditVerifyInput",
    },
    Operation {
        method: "engine.debug_logging",
        since: "1.0",
        class: OperationClass::LocalExec,
        job: false,
        idempotent: false,
        clients: &[ClientKind::Desktop],
        envelope: true,
        input: "EngineDebugLoggingInput",
    },
    Operation {
        method: "engine.hello",
        since: "1.0",
        class: OperationClass::Read,
        job: false,
        idempotent: false,
        clients: &[ClientKind::Desktop, ClientKind::GitCredential, ClientKind::Trigger],
        envelope: false,
        input: "EngineHelloInput",
    },
    Operation {
        method: "engine.shutdown",
        since: "1.0",
        class: OperationClass::LocalExec,
        job: false,
        idempotent: false,
        clients: &[ClientKind::Desktop],
        envelope: true,
        input: "EngineShutdownInput",
    },
    Operation {
        method: "engine.status",
        since: "1.0",
        class: OperationClass::Read,
        job: false,
        idempotent: false,
        clients: &[ClientKind::Desktop],
        envelope: true,
        input: "EngineStatusInput",
    },
];
