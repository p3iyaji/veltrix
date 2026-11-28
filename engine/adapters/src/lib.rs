//! Adapter traits and their real implementations.
//!
//! Domain crates depend only on the traits defined here, never on `bollard`, `russh`, `gix` or
//! `keyring` directly (Engine Service Specification §5.1). Fakes for every trait live in
//! `veltrix-testkit`.
//!
//! Skeleton crate: traits arrive with backlog epics E04 (container runtime), E05 (storage),
//! E06 (Git), E27 (SSH) and E29 (vault).
