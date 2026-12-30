//! The VELTRIX engine service (Engine Service Specification).
//!
//! The engine is the only VELTRIX component that executes anything. The desktop UI talks to it
//! over an authenticated local IPC channel and can only call operations on the allow-list (§4).

use std::fmt;

pub mod approvals;
pub mod archive;
pub mod artefacts;
pub mod audit;
pub mod cancel;
pub mod canonical;
pub mod catalogue;
pub mod client;
pub mod compat;
pub mod config;
pub mod confirm;
pub mod db;
pub mod deploy;
pub mod discovery;
pub mod environments;
pub mod events;
pub mod generate;
pub mod git;
pub mod hardening;
pub mod hostkeys;
pub mod idempotency;
pub mod inspect;
pub mod instance;
pub mod ipc;
pub mod joblogs;
pub mod jobs;
pub mod launcher;
pub mod lifecycle;
pub mod logging;
pub mod masking;
pub mod ops;
pub mod os_signals;
pub mod paths;
pub mod pipeline;
pub mod plans;
pub mod projects;
pub mod reconcile;
pub mod registry;
pub mod releases;
pub mod remote;
pub mod runtime;
pub mod sbom;
pub mod secrets;
pub mod secretscan;
pub mod secure_fs;
pub mod selection;
pub mod serve;
pub mod serverkeys;
pub mod servers;
pub mod settings;
pub mod ssh;
pub mod state;
pub mod templates;
#[cfg(test)]
mod test_support;
pub mod transfer;
pub mod trigger;
pub mod validate;
pub mod vault;
pub mod versions;
pub mod vulnaudit;
#[cfg(windows)]
pub mod win_security;
pub mod workspaces;

/// Engine version (SemVer), taken from the crate version.
pub const ENGINE_VERSION: &str = env!("CARGO_PKG_VERSION");

/// Supported IPC protocol range, as `major.minor` (§3.6, §4.10). The MVP ships `1.0`.
pub const IPC_PROTOCOL_MIN: &str = "1.0";
/// Upper end of the supported IPC protocol range.
pub const IPC_PROTOCOL_MAX: &str = "1.0";

/// Engine database schema version (`schemas/sqlite/engine/V1__initial.sql`).
pub const DB_SCHEMA_VERSION: u32 = 6;

/// Process exit codes shared by all subcommands.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum ExitCode {
    /// Success.
    Ok = 0,
    /// Start-up failed: a directory, the lock or `engine.json` couldn't be prepared (§3.3).
    StartupFailed = 1,
    /// The subcommand exists but isn't implemented yet in this build.
    NotImplemented = 2,
    /// Another engine instance already holds `engine.lock` (§3.3).
    AlreadyRunning = 3,
    /// Refused to run as root or with an elevated token (§3.3, SR-11).
    Elevated = 4,
    /// Command-line usage error.
    Usage = 64,
}

impl From<ExitCode> for std::process::ExitCode {
    fn from(code: ExitCode) -> Self {
        std::process::ExitCode::from(code as u8)
    }
}

/// The engine's only entry points (decision E19, §3.1).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Subcommand {
    /// Run the engine service. The default when no subcommand is given.
    Serve,
    /// Git credential helper: `get`, `store` or `erase`.
    GitCredential(String),
    /// Called from installed Git hooks.
    Trigger(Vec<String>),
    /// Environment diagnostics; works without a running engine.
    Doctor,
    /// Print engine version, IPC protocol range and database schema version.
    Version,
}

/// A command-line usage error.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UsageError(pub String);

impl fmt::Display for UsageError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for UsageError {}

/// Parses the arguments that follow the program name.
pub fn parse_args<I, S>(args: I) -> Result<Subcommand, UsageError>
where
    I: IntoIterator<Item = S>,
    S: Into<String>,
{
    let mut args = args.into_iter().map(Into::into);
    let Some(cmd) = args.next() else {
        return Ok(Subcommand::Serve);
    };
    let rest: Vec<String> = args.collect();
    let no_args = |sub: Subcommand| {
        if rest.is_empty() {
            Ok(sub)
        } else {
            Err(UsageError(format!("`{cmd}` takes no arguments")))
        }
    };
    match cmd.as_str() {
        "serve" => no_args(Subcommand::Serve),
        "doctor" => no_args(Subcommand::Doctor),
        "version" | "--version" | "-V" => no_args(Subcommand::Version),
        "git-credential" => match rest.as_slice() {
            [action] if matches!(action.as_str(), "get" | "store" | "erase") => {
                Ok(Subcommand::GitCredential(action.clone()))
            }
            _ => Err(UsageError(
                "usage: veltrix-engine git-credential <get|store|erase>".into(),
            )),
        },
        "trigger" => Ok(Subcommand::Trigger(rest)),
        other => Err(UsageError(format!(
            "unknown subcommand `{other}`; expected serve, git-credential, trigger, doctor or version"
        ))),
    }
}

/// Text printed by `veltrix-engine version`.
pub fn version_text() -> String {
    format!(
        "veltrix-engine {ENGINE_VERSION}\nipc-protocol {IPC_PROTOCOL_MIN}..{IPC_PROTOCOL_MAX}\ndb-schema {DB_SCHEMA_VERSION}\n"
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn no_arguments_means_serve() {
        assert_eq!(parse_args(Vec::<String>::new()), Ok(Subcommand::Serve));
    }

    #[test]
    fn known_subcommands_parse() {
        assert_eq!(parse_args(["version"]), Ok(Subcommand::Version));
        assert_eq!(parse_args(["doctor"]), Ok(Subcommand::Doctor));
        assert_eq!(
            parse_args(["git-credential", "get"]),
            Ok(Subcommand::GitCredential("get".into()))
        );
        assert_eq!(
            parse_args(["trigger", "--repo", "/r", "--event", "post-commit"]),
            Ok(Subcommand::Trigger(vec![
                "--repo".into(),
                "/r".into(),
                "--event".into(),
                "post-commit".into()
            ]))
        );
    }

    #[test]
    fn bad_input_is_a_usage_error() {
        assert!(parse_args(["run-anything"]).is_err());
        assert!(parse_args(["git-credential", "dump"]).is_err());
        assert!(parse_args(["version", "extra"]).is_err());
    }

    #[test]
    fn version_text_lists_all_three_versions() {
        let text = version_text();
        assert!(text.starts_with("veltrix-engine "));
        assert!(text.contains("ipc-protocol 1.0..1.0"));
        assert!(text.contains(&format!("db-schema {DB_SCHEMA_VERSION}")));
    }
}
