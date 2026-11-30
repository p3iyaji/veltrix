// The engine IPC contract (Engine Spec §4). Everything here is generated from schemas/ipc/v1:
// run `pnpm generate:ipc` after changing a schema; CI fails if the generated files are stale.
export * from "./generated";
export * from "./methods";
