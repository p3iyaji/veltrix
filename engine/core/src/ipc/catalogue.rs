//! The error catalogue (Engine Spec §4.6; `schemas/ipc/error-catalogue.json`): for every code,
//! its JSON-RPC number, whether retrying can help, and the `explanation_id` of its
//! plain-language explanation and fix (UX §11.2). Every error the engine sends is completed
//! from here.

use std::collections::HashMap;
use std::sync::OnceLock;

use serde::Deserialize;

const CATALOGUE: &str = include_str!("../../../../schemas/ipc/error-catalogue.json");

/// One catalogue entry (the fields the engine needs; the texts are for the UI).
#[derive(Debug, Clone, Deserialize)]
pub struct Entry {
    /// JSON-RPC error code.
    pub rpc_code: i64,
    /// Whether retrying can help.
    pub retryable: bool,
    /// Key of the explanation.
    pub explanation_id: String,
}

#[derive(Deserialize)]
struct File {
    errors: HashMap<String, Entry>,
}

fn entries() -> &'static HashMap<String, Entry> {
    static PARSED: OnceLock<HashMap<String, Entry>> = OnceLock::new();
    PARSED.get_or_init(|| {
        serde_json::from_str::<File>(CATALOGUE)
            .map(|f| f.errors)
            .unwrap_or_default()
    })
}

/// The entry for `code`.
pub fn entry(code: &str) -> Option<&'static Entry> {
    entries().get(code)
}

/// Every code in the catalogue.
pub fn codes() -> impl Iterator<Item = &'static str> {
    entries().keys().map(String::as_str)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_catalogue_parses_and_is_complete() {
        assert!(codes().count() >= 60);
        let e = entry("ENGINE_STARTING").unwrap();
        assert!(e.retryable);
        assert_eq!(e.explanation_id, "engine.starting");
        assert_eq!(entry("PROTOCOL_UNKNOWN_METHOD").unwrap().rpc_code, -32601);
    }

    /// Every code string the engine's source can send is in the catalogue.
    #[test]
    fn every_code_the_engine_uses_is_catalogued() {
        let src = concat!(env!("CARGO_MANIFEST_DIR"), "/src");
        let mut stack = vec![std::path::PathBuf::from(src)];
        let prefixes = [
            "PROTOCOL_",
            "AUTH_",
            "VALIDATION_",
            "CONFIRM_",
            "STATE_",
            "LOCK_",
            "GIT_",
            "RUNTIME_",
            "SSH_",
            "VAULT_",
            "DEPLOY_",
            "DB_",
            "JOB_",
            "ENGINE_",
            "AUDIT_",
            "DISCOVERY_",
            "CACHE_",
        ];
        // Environment variables can share a code prefix (GIT_, DB_, SSH_) but aren't error codes.
        let not_codes = [
            "GIT_ASKPASS",
            "GIT_AUTHOR_IDENT",
            "GIT_CEILING_DIRECTORIES",
            "GIT_COMMITTER_IDENT",
            "GIT_CONFIG_COUNT",
            "GIT_CONFIG_NOSYSTEM",
            "GIT_DIR",
            "GIT_LITERAL_PATHSPECS",
            "GIT_OPTIONAL_LOCKS",
            "GIT_PROXY_COMMAND",
            "GIT_SSH_COMMAND",
            "GIT_TERMINAL_PROMPT",
            // Application environment variables that discovery and the templates use (E15-03 to -06).
            "DB_CONNECTION",
            "DB_DATABASE",
            "DB_HOST",
            "DB_PASSWORD",
            "DB_PORT",
            "DB_ROOT_PASSWORD",
            "DB_USERNAME",
            "SSH_PRIVATE_KEY",
        ];
        let mut missing = Vec::new();
        while let Some(dir) = stack.pop() {
            for e in std::fs::read_dir(dir).unwrap() {
                let p = e.unwrap().path();
                if p.is_dir() {
                    stack.push(p);
                    continue;
                }
                if p.extension().is_none_or(|x| x != "rs") || p.ends_with("types.rs") {
                    continue;
                }
                let text = std::fs::read_to_string(&p).unwrap();
                for piece in text.split('"').skip(1).step_by(2) {
                    let is_code = prefixes.iter().any(|pre| piece.starts_with(pre))
                        && piece.len() > 6
                        && !piece.ends_with('_')
                        && piece
                            .bytes()
                            .all(|b| b.is_ascii_uppercase() || b == b'_' || b.is_ascii_digit());
                    if is_code && !not_codes.contains(&piece) && entry(piece).is_none() {
                        missing.push(format!("{}: {piece}", p.display()));
                    }
                }
            }
        }
        assert!(
            missing.is_empty(),
            "codes missing from the catalogue: {missing:?}"
        );
    }
}
