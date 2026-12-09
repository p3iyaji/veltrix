//! Repository trust: trust-on-add (Engine Spec §10.1, SR-03 / T-GIT-1; E07-04).
//!
//! A repository obtained as a folder (a zip, a copied directory) can carry Git configuration
//! that runs commands. Before the engine relies on it:
//!
//! 1. **Scan.** [`scan`] asks Git for the repository's own configuration (`local` and
//!    `worktree` scopes, following `include.path` / `includeIf`) and keeps the keys that can
//!    run a command ([`is_executable`]). System and global configuration belong to the user
//!    and aren't listed.
//! 2. **Hash.** [`Scan::hash`] is a SHA-256 over those keys and values in order, so unrelated
//!    changes (a new branch, a remote URL) don't ask again; a changed command does.
//! 3. **Decide.** The user trusts or declines that exact hash (`repository.trust`, high-risk,
//!    so a native dialog with device authentication). The decision is stored in
//!    `repositories` with the hash ([`record`]). [`decide`] compares a fresh scan with it.
//! 4. **Open.** [`open`] gives the [`Repo`] that every Git call needs: [`Trust::Full`] for
//!    repositories without executable keys or trusted at the current hash; otherwise
//!    [`Trust::Reduced`], under which the wrapper switches those commands off (see
//!    [`super::cli`]). A trusted repository whose configuration changed is reduced again until
//!    the user decides on the new hash.
//!
//! Between a scan and the Git call that uses it, the configuration could change; the next scan
//! sees it. The threat is an imported folder, not a process racing the engine.

use std::path::{Path, PathBuf};
use std::time::Duration;

use serde_json::{Value, json};
use sha2::{Digest, Sha256};

use super::cli::{GitCli, GitError, Repo, Trust};
use crate::audit::{self, AuditEvent};
use crate::cancel::{CancelReason, CancelToken};
use crate::canonical::canonical_json;
use crate::db::{Database, DbError};
use crate::idempotency::now_millis;
use crate::instance::rfc3339_utc_millis;
use crate::ipc::jsonrpc::RpcError;
use crate::ipc::secret::{hex, uuid_v7_bytes};

/// Longest a scan may take: an `include.path` naming a FIFO would block Git forever.
pub const SCAN_TIMEOUT: Duration = Duration::from_secs(30);

/// Most keys the confirmation dialog lists; the rest are counted.
const DIALOG_KEYS: usize = 15;
/// Longest value the dialog shows, in characters.
const DIALOG_VALUE: usize = 120;

/// A configuration entry that can make Git run a command.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExecKey {
    /// As Git prints it: section and name in lower case, subsection as written.
    pub key: String,
    pub value: String,
    /// `local` or `worktree`.
    pub scope: String,
    /// Where it's set, such as `file:.git/config` or an included file.
    pub origin: String,
}

impl ExecKey {
    fn json(&self) -> Value {
        json!({
            "key": self.key,
            "value": self.value,
            "scope": self.scope,
            "origin": self.origin,
        })
    }
}

/// What a scan found.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Scan {
    /// The repository's top folder, canonical.
    pub repository: PathBuf,
    /// Executable keys, in configuration order.
    pub keys: Vec<ExecKey>,
}

impl Scan {
    /// The hash the user's decision is bound to; `None` when there's nothing to trust.
    pub fn hash(&self) -> Option<String> {
        if self.keys.is_empty() {
            return None;
        }
        let pairs: Vec<Value> = self.keys.iter().map(|k| json!([k.key, k.value])).collect();
        Some(hex(&Sha256::digest(
            canonical_json(&Value::Array(pairs)).as_bytes(),
        )))
    }

    /// The repository path as stored and shown.
    pub fn path_text(&self) -> String {
        self.repository.to_string_lossy().into_owned()
    }

    /// The trust Git calls get when the configuration isn't trusted.
    pub fn reduced(&self) -> Trust {
        let mut filters: Vec<String> = Vec::new();
        let mut ssh_command = false;
        for k in &self.keys {
            let (section, sub, name) = split_key(&k.key);
            match (section.as_str(), sub) {
                ("filter", Some(driver)) if !filters.iter().any(|f| f == driver) => {
                    filters.push(driver.to_owned())
                }
                ("core", None) if name == "sshcommand" => ssh_command = true,
                _ => {}
            }
        }
        Trust::Reduced {
            filters,
            ssh_command,
        }
    }

    /// The text of the native confirmation dialog. Values come from the repository, so control
    /// characters are replaced and lengths capped: the dialog must say what the engine means.
    pub fn summary(&self) -> String {
        let mut text = format!(
            "Trust the Git configuration of {}?\n\nGit will be allowed to run these commands \
             from it:\n",
            printable(&self.path_text(), 200)
        );
        for k in self.keys.iter().take(DIALOG_KEYS) {
            text.push_str(&format!(
                "\n• {} = {}",
                printable(&k.key, DIALOG_VALUE),
                printable(&k.value, DIALOG_VALUE)
            ));
        }
        if self.keys.len() > DIALOG_KEYS {
            text.push_str(&format!("\n…and {} more", self.keys.len() - DIALOG_KEYS));
        }
        text.push_str("\n\nOnly trust repositories you got from someone you trust.");
        text
    }
}

/// `s` with control characters shown as `�`, cut to `max` characters.
fn printable(s: &str, max: usize) -> String {
    let mut out: String = s
        .chars()
        .take(max)
        .map(|c| if c.is_control() { '\u{fffd}' } else { c })
        .collect();
    if s.chars().count() > max {
        out.push('…');
    }
    out
}

/// `(section, subsection, name)` of a key as Git prints it, section and name lower-cased.
fn split_key(key: &str) -> (String, Option<&str>, String) {
    let first = key.find('.').unwrap_or(key.len());
    let last = key.rfind('.').unwrap_or(key.len());
    let section = key[..first].to_ascii_lowercase();
    if first == key.len() {
        return (section, None, String::new());
    }
    let name = key[last + 1..].to_ascii_lowercase();
    let sub = (last > first).then(|| &key[first + 1..last]);
    (section, sub, name)
}

fn is_bool(value: &str) -> bool {
    matches!(
        value.to_ascii_lowercase().as_str(),
        "true" | "false" | "yes" | "no" | "on" | "off" | "1" | "0"
    )
}

/// Whether `key = value` can make Git run a command (spec §10.1's list). Empty values never
/// do (they reset or switch off); `core.fsmonitor` as a boolean selects Git's built-in daemon.
pub fn is_executable(key: &str, value: &str) -> bool {
    if value.is_empty() {
        return false;
    }
    let (section, sub, name) = split_key(key);
    match (section.as_str(), sub.is_some(), name.as_str()) {
        ("core", false, "fsmonitor") => !is_bool(value),
        (
            "core",
            false,
            "sshcommand" | "pager" | "editor" | "hookspath" | "askpass" | "gitproxy",
        ) => true,
        ("sequence", false, "editor") | ("diff", false, "external") => true,
        ("credential", _, "helper") | ("gpg", _, "program") => true,
        ("filter", true, "clean" | "smudge" | "process") => true,
        ("diff", true, "textconv" | "command") => true,
        ("merge", true, "driver") => true,
        ("remote", true, "uploadpack" | "receivepack") => true,
        ("alias", _, _) => true,
        ("include", false, "path") | ("includeif", true, "path") => true,
        _ => false,
    }
}

/// Parses `git config --list --show-scope --show-origin -z`: `scope NUL origin NUL key LF
/// value NUL` per entry (`key NUL` when there is no value).
pub fn parse_config(out: &[u8]) -> Result<Vec<ExecKey>, GitError> {
    if out.is_empty() {
        return Ok(Vec::new());
    }
    let incomplete = || GitError::Failed("git config printed an incomplete entry".into());
    let body = out.strip_suffix(b"\0").ok_or_else(incomplete)?;
    let fields: Vec<&[u8]> = body.split(|&b| b == 0).collect();
    if !fields.len().is_multiple_of(3) {
        return Err(incomplete());
    }
    let text = |b: &[u8]| String::from_utf8_lossy(b).into_owned();
    Ok(fields
        .as_chunks::<3>()
        .0
        .iter()
        .map(|[scope, origin, kv]| {
            let (key, value) = match kv.iter().position(|&b| b == b'\n') {
                Some(i) => (text(&kv[..i]), text(&kv[i + 1..])),
                None => (text(kv), String::new()),
            };
            ExecKey {
                key,
                value,
                scope: text(scope),
                origin: text(origin),
            }
        })
        .collect())
}

/// A token that times out after [`SCAN_TIMEOUT`].
fn scan_token() -> CancelToken {
    let token = CancelToken::new();
    let t = token.clone();
    tokio::spawn(async move {
        tokio::time::sleep(SCAN_TIMEOUT).await;
        t.cancel(CancelReason::Timeout);
    });
    token
}

/// `path` canonicalised, off the async threads. On Windows a `\\?\C:\…` result becomes
/// `C:\…`: Git and people expect the plain form.
/// `path` made canonical, without the `\\?\` prefix Windows adds to drive paths.
pub fn canonical_sync(path: &Path) -> Option<PathBuf> {
    std::fs::canonicalize(path).ok().map(plain)
}

async fn canonical(path: PathBuf) -> Option<PathBuf> {
    tokio::task::spawn_blocking(move || canonical_sync(&path))
        .await
        .ok()
        .flatten()
}

/// Strips `\\?\` from a drive path (`\\?\C:\x` → `C:\x`); anything else is kept.
fn plain(path: PathBuf) -> PathBuf {
    let stripped = match path.to_string_lossy().strip_prefix(r"\\?\") {
        Some(rest)
            if rest.len() >= 3
                && rest.as_bytes()[0].is_ascii_alphabetic()
                && rest.as_bytes()[1] == b':'
                && rest.as_bytes()[2] == b'\\' =>
        {
            Some(PathBuf::from(rest))
        }
        _ => None,
    };
    stripped.unwrap_or(path)
}

fn not_a_repository(path: &Path, why: &str) -> GitError {
    GitError::NotARepository(format!("{} {why}", path.display()))
}

/// Scans the repository whose top folder is `path` (absolute).
pub async fn scan(cli: &GitCli, path: &Path) -> Result<Scan, GitError> {
    if !path.is_absolute() {
        return Err(not_a_repository(path, "isn't an absolute path"));
    }
    let root = canonical(path.to_path_buf())
        .await
        .ok_or_else(|| not_a_repository(path, "doesn't exist"))?;
    if !root.is_dir() {
        return Err(not_a_repository(path, "isn't a folder"));
    }
    if root.to_str().is_none() {
        return Err(not_a_repository(
            path,
            "has a name that isn't valid Unicode",
        ));
    }
    // Neither command runs anything from the configuration, but nothing is trusted yet.
    let probe = Repo::new(
        &root,
        Trust::Reduced {
            filters: Vec::new(),
            ssh_command: false,
        },
    );
    let token = scan_token();
    let top = cli
        .command(&probe, "rev-parse")
        .flag("--show-toplevel")
        .run(&token)
        .await
        .map_err(|e| match e {
            GitError::Failed(_) => not_a_repository(path, "isn't a Git repository"),
            e => e,
        })?;
    let top = String::from_utf8_lossy(&top)
        .trim_end_matches('\n')
        .to_owned();
    match canonical(PathBuf::from(top)).await {
        Some(t) if t == root => {}
        _ => {
            return Err(not_a_repository(
                path,
                "is inside a Git repository but isn't its top folder",
            ));
        }
    }
    let out = cli
        .command(&probe, "config")
        .flag("--list")
        .flag("--show-scope")
        .flag("--show-origin")
        .flag("--includes")
        .flag("-z")
        .run(&token)
        .await?;
    let keys = parse_config(&out)?
        .into_iter()
        .filter(|e| matches!(e.scope.as_str(), "local" | "worktree"))
        .filter(|e| is_executable(&e.key, &e.value))
        .collect();
    Ok(Scan {
        repository: root,
        keys,
    })
}

/// What the stored decision says about a fresh scan.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Decision {
    /// No executable keys.
    NoneNeeded,
    /// Trusted at this hash.
    Trusted,
    /// Declined at this hash: not asked again until it changes.
    Declined,
    /// Not decided for this hash. `changed`: there was a decision, for another hash.
    Undecided { changed: bool },
}

impl Decision {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::NoneNeeded => "none_needed",
            Self::Trusted => "trusted",
            Self::Declined => "declined",
            Self::Undecided { .. } => "undecided",
        }
    }
}

/// A stored decision: `(trusted, hash)`.
pub type Stored = (bool, Option<String>);

/// The decision stored for `repository`, if any.
pub async fn stored(database: &Database, repository: &str) -> Result<Option<Stored>, DbError> {
    let path = repository.to_owned();
    database
        .read(move |conn| {
            use rusqlite::OptionalExtension;
            conn.query_row(
                "SELECT git_config_trust, git_config_hash FROM repositories WHERE path = ?1",
                [path],
                |r| Ok((r.get::<_, String>(0)? == "trusted", r.get(1)?)),
            )
            .optional()
        })
        .await
}

/// Compares `scan` with the stored decision.
pub fn decide(scan: &Scan, stored: Option<&Stored>) -> Decision {
    let Some(hash) = scan.hash() else {
        return Decision::NoneNeeded;
    };
    match stored {
        Some((trusted, Some(h))) if *h == hash => {
            if *trusted {
                Decision::Trusted
            } else {
                Decision::Declined
            }
        }
        Some((_, Some(_))) => Decision::Undecided { changed: true },
        _ => Decision::Undecided { changed: false },
    }
}

/// The repository at `path`, with the trust its current configuration has.
pub async fn open(
    cli: &GitCli,
    database: &Database,
    path: &Path,
) -> Result<(Repo, Decision), RpcError> {
    let scan = scan(cli, path).await?;
    let decision = decide(
        &scan,
        stored(database, &scan.path_text())
            .await
            .map_err(db_error)?
            .as_ref(),
    );
    let trust = match decision {
        Decision::NoneNeeded | Decision::Trusted => Trust::Full,
        _ => scan.reduced(),
    };
    Ok((Repo::new(&scan.repository, trust), decision))
}

fn db_error(e: DbError) -> RpcError {
    RpcError::veltrix(e.code(), e.to_string(), json!({}))
}

/// `repository.inspect`'s result.
pub fn inspect_json(scan: &Scan, decision: Decision) -> Value {
    json!({
        "repository": scan.path_text(),
        "config_hash": scan.hash(),
        "trust": decision.as_str(),
        "changed": matches!(decision, Decision::Undecided { changed: true }),
        "keys": scan.keys.iter().map(ExecKey::json).collect::<Vec<_>>(),
    })
}

/// Stores the user's decision on `scan` and audits it (`repository.trust` or
/// `repository.decline`; key names only, since values can hold anything).
pub async fn record(
    database: &Database,
    scan: &Scan,
    trusted: bool,
    correlation_id: Option<[u8; 16]>,
) -> Result<(), DbError> {
    let path = scan.path_text();
    let hash = scan.hash();
    let keys: Vec<String> = scan.keys.iter().map(|k| k.key.clone()).collect();
    let new_id = uuid_v7_bytes().map_err(|e| DbError::Sqlite(to_sql_error(e)))?;
    database
        .write(move |tx| {
            let now = rfc3339_utc_millis(now_millis());
            let id: Vec<u8> = tx.query_row(
                "INSERT INTO repositories
                   (id, path, git_config_trust, git_config_hash, trusted_at, created_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6)
                 ON CONFLICT (path) DO UPDATE SET
                   git_config_trust = excluded.git_config_trust,
                   git_config_hash = excluded.git_config_hash,
                   trusted_at = excluded.trusted_at
                 RETURNING id",
                rusqlite::params![
                    new_id.as_slice(),
                    path,
                    if trusted { "trusted" } else { "untrusted" },
                    hash,
                    trusted.then_some(&now),
                    now,
                ],
                |r| r.get(0),
            )?;
            let mut event = AuditEvent::new(
                if trusted {
                    "repository.trust"
                } else {
                    "repository.decline"
                },
                json!({ "path": path, "config_hash": hash, "keys": keys }),
            );
            event.subject_type = Some("repository".into());
            event.subject_id = id.as_slice().try_into().ok();
            event.correlation_id = correlation_id;
            audit::record(tx, &event)?;
            Ok(())
        })
        .await
}

fn to_sql_error(e: std::io::Error) -> rusqlite::Error {
    rusqlite::Error::ToSqlConversionFailure(Box::new(e))
}

#[cfg(test)]
mod tests;
