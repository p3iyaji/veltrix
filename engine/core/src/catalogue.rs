//! The catalogue (Catalogue Spec §3, §6, §8; E12-02, owner decisions 2026-12-09): signed
//! bundles, verified before use, and the **head** (the newest verified bundle).
//!
//! - **Unpacking** ([`unpack`]) takes a `tar.zst` and writes only the bundle's own files:
//!   regular files with known names, within size limits; anything else rejects the archive.
//! - **Verification** ([`verify`]) follows §6.1's order: the Ed25519 signature over
//!   `manifest.json` (ring), the manifest's schema, each file's SHA-256, each file's schema
//!   (`schemas/catalogue/v1`, embedded, with the engine's own validator), then the rules across
//!   files. Any failure rejects the whole bundle. A newer `schema_version` or `min_engine`
//!   gives `CATALOGUE_TOO_NEW`.
//! - **Trusted keys** are embedded by `key_id` ([`TRUSTED_KEYS`]): the primary and recovery
//!   catalogue keys, made offline (E12-07). Tests sign with keys they generate.
//! - **The head** ([`install`]) moves only to a higher `sequence` (SR-16): lower or equal gives
//!   `CATALOGUE_ROLLBACK`. Pinned (older) bundles for old builds are installed without becoming
//!   the head, and sequence doesn't apply to them (§6.3). Installed bundles live in
//!   `<data>/catalogue/<version>/`, recorded in `catalogue_versions`, whose `is_head` marks the
//!   head (the database is the pointer, rather than a `head` file).
//! - **Expiry** ([`Head::expired`]): a head past `expires_at` keeps working, but is reported as
//!   out of date.
//! - **Revocations** ([`revocations`]) are always read from the head (§6.4).

use std::collections::HashSet;
use std::io::Read;
use std::path::{Component, Path, PathBuf};

use rusqlite::{OptionalExtension, params};
use serde_json::{Value, json};

use crate::db::{Database, DbError};
use crate::idempotency::now_millis;
use crate::instance::rfc3339_utc_millis;

/// The files every bundle has, besides `manifest.json` and `manifest.json.sig`.
pub const BUNDLE_FILES: &[&str] = &[
    "images.json",
    "runtimes/php.json",
    "runtimes/node.json",
    "services/mysql.json",
    "services/mariadb.json",
    "services/postgresql.json",
    "services/redis.json",
    "services/sqlite.json",
    "php-extensions.json",
    "package-managers.json",
    "known-issues.json",
    "revocations.json",
    "NOTICE",
];

/// The bundle format versions this engine reads.
pub const SCHEMA_VERSION: u64 = 1;

/// Trusted catalogue public keys (Ed25519, 32 bytes) by `key_id` (§6.1), made offline on
/// 2026-12-25 (`catalogue/SIGNING.md`). `2026a` is the primary signing key; `2026b` is the
/// recovery key, kept apart, used only if the primary is lost or leaked (a release then drops
/// the old key). Fingerprints (SHA-256 of the raw key, base64):
/// - `veltrix-catalogue-2026a`: `SHA256:ivIfkCgYvF86zu5ffHgkQw9Ktxmz+UZtW52/NLsOm8s`
/// - `veltrix-catalogue-2026b`: `SHA256:iGU1qqKTuAHQ8C+4paJfNps0qWi6BvIOzNYTnuvC2dU`
pub const TRUSTED_KEYS: &[(&str, [u8; 32])] = &[
    (
        "veltrix-catalogue-2026a",
        [
            0x1d, 0xa2, 0x25, 0x69, 0x13, 0x31, 0x8d, 0xd3, 0xf8, 0xdd, 0xf9, 0xf7, 0x59, 0x9b,
            0xd1, 0xb1, 0xa7, 0xd3, 0xb0, 0xcb, 0x42, 0x42, 0x52, 0x3c, 0x37, 0xc1, 0x6b, 0xcd,
            0xaf, 0xd7, 0x6c, 0x76,
        ],
    ),
    (
        "veltrix-catalogue-2026b",
        [
            0x56, 0x1c, 0xf1, 0x0c, 0x9d, 0x1a, 0xfb, 0xaa, 0x23, 0x25, 0x4b, 0x0a, 0xa6, 0x03,
            0x1b, 0x68, 0x8d, 0x24, 0x42, 0xb4, 0x6f, 0x90, 0xf2, 0x81, 0x61, 0x59, 0x2f, 0x3c,
            0xfe, 0xa2, 0x6e, 0x89,
        ],
    ),
];

/// The catalogue bundle built into this engine (§8: the bundle current at build time ships in
/// every installer), if `catalogue/bundles/BASELINE` named a signed bundle at build time
/// (`build.rs`). Installed on start by [`install_baseline`].
#[cfg(veltrix_baseline)]
pub const BASELINE: Option<&[u8]> = Some(include_bytes!(env!("VELTRIX_CATALOGUE_BASELINE")));
#[cfg(not(veltrix_baseline))]
pub const BASELINE: Option<&[u8]> = None;

/// Largest file in a bundle, and the whole unpacked bundle. Bundles are about 100–300 KB (§8).
const MAX_FILE: u64 = 4 << 20;
const MAX_TOTAL: u64 = 32 << 20;

const SCHEMAS: &[(&str, &str)] = &[
    (
        "common.schema.json",
        include_str!("../../../schemas/catalogue/v1/common.schema.json"),
    ),
    (
        "manifest.schema.json",
        include_str!("../../../schemas/catalogue/v1/manifest.schema.json"),
    ),
    (
        "images.schema.json",
        include_str!("../../../schemas/catalogue/v1/images.schema.json"),
    ),
    (
        "runtime.schema.json",
        include_str!("../../../schemas/catalogue/v1/runtime.schema.json"),
    ),
    (
        "service.schema.json",
        include_str!("../../../schemas/catalogue/v1/service.schema.json"),
    ),
    (
        "php-extensions.schema.json",
        include_str!("../../../schemas/catalogue/v1/php-extensions.schema.json"),
    ),
    (
        "package-managers.schema.json",
        include_str!("../../../schemas/catalogue/v1/package-managers.schema.json"),
    ),
    (
        "known-issues.schema.json",
        include_str!("../../../schemas/catalogue/v1/known-issues.schema.json"),
    ),
    (
        "revocations.schema.json",
        include_str!("../../../schemas/catalogue/v1/revocations.schema.json"),
    ),
];

fn schemas() -> &'static [(&'static str, Value)] {
    static PARSED: std::sync::OnceLock<Vec<(&'static str, Value)>> = std::sync::OnceLock::new();
    PARSED.get_or_init(|| {
        SCHEMAS
            .iter()
            .map(|(n, t)| (*n, serde_json::from_str(t).unwrap_or(Value::Bool(false))))
            .collect()
    })
}

/// Why a bundle was refused.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Error {
    /// The archive isn't a bundle: not zstd or tar, an unexpected entry, or too big
    /// (`CATALOGUE_INVALID`).
    Archive(String),
    /// No trusted key has its `key_id`, or the signature doesn't verify
    /// (`CATALOGUE_UNTRUSTED`).
    Untrusted(String),
    /// A schema, hash or rule fails (`CATALOGUE_INVALID`).
    Invalid(Vec<String>),
    /// A newer bundle format or engine is needed (`CATALOGUE_TOO_NEW`).
    TooNew(String),
    /// Its sequence isn't higher than the head's (`CATALOGUE_ROLLBACK`).
    Rollback { sequence: u64, head: u64 },
    /// Reading or writing the bundle's files failed (`CATALOGUE_IO`).
    Io(String),
}

impl Error {
    pub fn code(&self) -> &'static str {
        match self {
            Self::Archive(_) | Self::Invalid(_) => "CATALOGUE_INVALID",
            Self::Untrusted(_) => "CATALOGUE_UNTRUSTED",
            Self::TooNew(_) => "CATALOGUE_TOO_NEW",
            Self::Rollback { .. } => "CATALOGUE_ROLLBACK",
            Self::Io(_) => "CATALOGUE_IO",
        }
    }
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Archive(m) => write!(f, "not a catalogue bundle: {m}"),
            Self::Untrusted(m) => write!(f, "the bundle isn't signed by a trusted key: {m}"),
            Self::Invalid(p) => write!(f, "the bundle is invalid: {}", p.join("; ")),
            Self::TooNew(m) => write!(f, "{m}; update VELTRIX to use this catalogue"),
            Self::Rollback { sequence, head } => write!(
                f,
                "the bundle's sequence {sequence} isn't newer than the current catalogue's {head}"
            ),
            Self::Io(m) => write!(f, "{m}"),
        }
    }
}

fn io(e: std::io::Error) -> Error {
    Error::Io(e.to_string())
}

/// Whether `name` is a file a bundle may contain.
fn allowed(name: &str) -> bool {
    name == "manifest.json" || name == "manifest.json.sig" || BUNDLE_FILES.contains(&name)
}

/// Unpacks the `tar.zst` at `archive` into `into` (which must be empty or not exist). Only
/// the bundle's own files are written, each once; directories are created as needed. Links,
/// devices, unknown names, paths with `..` and oversized files reject the archive.
pub fn unpack(archive: &Path, into: &Path) -> Result<(), Error> {
    let file = std::fs::File::open(archive).map_err(io)?;
    let decoder = zstd::stream::read::Decoder::new(file)
        .map_err(|e| Error::Archive(format!("not zstd: {e}")))?;
    // Never read more than the limit, whatever the archive claims.
    let mut tar = tar::Archive::new(decoder.take(MAX_TOTAL + (1 << 20)));
    std::fs::create_dir_all(into).map_err(io)?;
    let mut seen = HashSet::new();
    let mut total = 0u64;
    for entry in tar
        .entries()
        .map_err(|e| Error::Archive(format!("not tar: {e}")))?
    {
        let mut entry = entry.map_err(|e| Error::Archive(format!("not tar: {e}")))?;
        let path = entry
            .path()
            .map_err(|e| Error::Archive(e.to_string()))?
            .into_owned();
        let name = bundle_name(&path)
            .ok_or_else(|| Error::Archive(format!("unexpected entry {}", path.display())))?;
        let kind = entry.header().entry_type();
        if kind.is_dir() {
            if name == "runtimes" || name == "services" {
                continue;
            }
            return Err(Error::Archive(format!("unexpected folder {name}")));
        }
        if !kind.is_file() {
            return Err(Error::Archive(format!("{name} isn't a regular file")));
        }
        if !allowed(&name) {
            return Err(Error::Archive(format!("unexpected file {name}")));
        }
        if !seen.insert(name.clone()) {
            return Err(Error::Archive(format!("{name} appears twice")));
        }
        let mut bytes = Vec::new();
        (&mut entry)
            .take(MAX_FILE + 1)
            .read_to_end(&mut bytes)
            .map_err(|e| Error::Archive(e.to_string()))?;
        total += bytes.len() as u64;
        if bytes.len() as u64 > MAX_FILE || total > MAX_TOTAL {
            return Err(Error::Archive(format!("{name} is too big")));
        }
        let target = into.join(&name);
        if let Some(parent) = target.parent() {
            std::fs::create_dir_all(parent).map_err(io)?;
        }
        std::fs::write(&target, bytes).map_err(io)?;
    }
    Ok(())
}

/// `path` as a bundle name (`runtimes/php.json`), if it is a plain relative path.
fn bundle_name(path: &Path) -> Option<String> {
    let mut parts = Vec::new();
    for c in path.components() {
        match c {
            Component::Normal(p) => parts.push(p.to_str()?),
            Component::CurDir => {}
            _ => return None,
        }
    }
    (!parts.is_empty()).then(|| parts.join("/"))
}

/// What a verified bundle's manifest says.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Verified {
    pub version: String,
    pub sequence: u64,
    /// As stored: `YYYY-MM-DDTHH:MM:SS.sssZ`.
    pub published_at: String,
    pub expires_at: String,
    pub key_id: String,
    /// SHA-256 of `manifest.json`, hex.
    pub manifest_sha256: String,
}

fn sha256_hex(bytes: &[u8]) -> String {
    use sha2::Digest;
    sha2::Sha256::digest(bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// `a` compared with `b` as `major.minor.patch` versions (anything after the patch ignored).
fn semver_lt(a: &str, b: &str) -> bool {
    let parse = |s: &str| -> Vec<u64> {
        s.split(['-', '+'])
            .next()
            .unwrap_or_default()
            .split('.')
            .map(|p| p.parse().unwrap_or(0))
            .collect()
    };
    parse(a) < parse(b)
}

/// Whether `engine` is older than a bundle's `min_engine`. Development builds (`0.0.0`; release
/// builds take the tag's version) use any bundle.
fn engine_too_old(engine: &str, min_engine: &str) -> bool {
    engine != "0.0.0" && semver_lt(engine, min_engine)
}

fn schema(name: &str) -> &'static Value {
    schemas()
        .iter()
        .find(|(n, _)| *n == name)
        .map_or(&Value::Null, |(_, v)| v)
}

fn violations(schema_name: &str, value: &Value) -> Vec<String> {
    let docs: Vec<(&str, &Value)> = schemas().iter().map(|(n, v)| (*n, v)).collect();
    crate::validate::validate_in(&docs, schema(schema_name), value)
        .into_iter()
        .map(|v| {
            format!(
                "{} {}",
                if v.path.is_empty() { "/" } else { &v.path },
                v.message
            )
        })
        .collect()
}

/// The schema a bundle file follows; `NOTICE` has none.
fn schema_of(file: &str) -> Option<&'static str> {
    Some(match file {
        "images.json" => "images.schema.json",
        "php-extensions.json" => "php-extensions.schema.json",
        "package-managers.json" => "package-managers.schema.json",
        "known-issues.json" => "known-issues.schema.json",
        "revocations.json" => "revocations.schema.json",
        f if f.starts_with("runtimes/") => "runtime.schema.json",
        f if f.starts_with("services/") => "service.schema.json",
        _ => return None,
    })
}

/// Verifies the unpacked bundle in `dir` against `keys` (§6.1).
pub fn verify(dir: &Path, keys: &[(&str, [u8; 32])]) -> Result<Verified, Error> {
    let read = |name: &str| std::fs::read(dir.join(name));
    let manifest_bytes = read("manifest.json")
        .map_err(|_| Error::Invalid(vec!["manifest.json is missing".into()]))?;
    let signature = read("manifest.json.sig")
        .map_err(|_| Error::Untrusted("manifest.json.sig is missing".into()))?;
    let manifest: Value = serde_json::from_slice(&manifest_bytes)
        .map_err(|e| Error::Invalid(vec![format!("manifest.json isn't JSON: {e}")]))?;

    // 1. The signature, with the key the manifest names.
    let key_id = manifest["key_id"].as_str().unwrap_or_default();
    let key = keys
        .iter()
        .find(|(id, _)| *id == key_id)
        .ok_or_else(|| Error::Untrusted(format!("no trusted key has the ID {key_id:?}")))?;
    ring::signature::UnparsedPublicKey::new(&ring::signature::ED25519, &key.1)
        .verify(&manifest_bytes, &signature)
        .map_err(|_| Error::Untrusted("the signature doesn't match manifest.json".into()))?;

    // 2. The manifest: a format and engine this engine can use, then its schema.
    let format = manifest["schema_version"].as_u64().unwrap_or(0);
    if format > SCHEMA_VERSION {
        return Err(Error::TooNew(format!(
            "the bundle uses format {format}, and this engine reads up to {SCHEMA_VERSION}"
        )));
    }
    let min_engine = manifest["min_engine"].as_str().unwrap_or("0.0.0");
    if engine_too_old(crate::ENGINE_VERSION, min_engine) {
        return Err(Error::TooNew(format!(
            "the bundle needs engine {min_engine} or later"
        )));
    }
    let problems = violations("manifest.schema.json", &manifest);
    if !problems.is_empty() {
        return Err(Error::Invalid(
            problems
                .into_iter()
                .map(|p| format!("manifest.json: {p}"))
                .collect(),
        ));
    }

    // 3. Each file's hash, and no other files.
    let mut problems = Vec::new();
    let listed = manifest["files"].as_object().cloned().unwrap_or_default();
    for (name, digest) in &listed {
        match read(name) {
            Ok(bytes) => {
                if digest.as_str() != Some(&format!("sha256:{}", sha256_hex(&bytes))) {
                    problems.push(format!("{name}: hash doesn't match"));
                }
            }
            Err(_) => problems.push(format!("{name}: listed but missing")),
        }
    }
    for name in files_in(dir).map_err(io)? {
        if !allowed(&name) || (!listed.contains_key(&name) && !name.starts_with("manifest.json")) {
            problems.push(format!("{name}: not in the manifest"));
        }
    }
    if !problems.is_empty() {
        return Err(Error::Invalid(problems));
    }

    // 4. Each file's schema.
    let mut files = serde_json::Map::new();
    for name in BUNDLE_FILES {
        let Some(schema_name) = schema_of(name) else {
            continue;
        };
        let bytes = read(name).map_err(io)?;
        match serde_json::from_slice::<Value>(&bytes) {
            Ok(doc) => {
                problems.extend(
                    violations(schema_name, &doc)
                        .into_iter()
                        .map(|p| format!("{name}: {p}")),
                );
                files.insert((*name).to_owned(), doc);
            }
            Err(e) => problems.push(format!("{name}: isn't JSON: {e}")),
        }
    }
    if !problems.is_empty() {
        return Err(Error::Invalid(problems));
    }

    // 5. The rules across files.
    let problems = bundle_rules(&files);
    if !problems.is_empty() {
        return Err(Error::Invalid(problems));
    }

    let time = |k: &str| {
        manifest[k]
            .as_str()
            .and_then(crate::audit::stored_time)
            .ok_or_else(|| Error::Invalid(vec![format!("manifest.json: {k} isn't a UTC time")]))
    };
    Ok(Verified {
        version: manifest["version"].as_str().unwrap_or_default().to_owned(),
        sequence: manifest["sequence"].as_u64().unwrap_or(0),
        published_at: time("published_at")?,
        expires_at: time("expires_at")?,
        key_id: key_id.to_owned(),
        manifest_sha256: sha256_hex(&manifest_bytes),
    })
}

/// Every file under `dir`, relative, with `/` separators.
fn files_in(dir: &Path) -> std::io::Result<Vec<String>> {
    fn walk(base: &Path, at: &Path, out: &mut Vec<String>) -> std::io::Result<()> {
        for entry in std::fs::read_dir(at)? {
            let entry = entry?;
            let path = entry.path();
            if entry.file_type()?.is_dir() {
                walk(base, &path, out)?;
            } else if let Some(name) = path.strip_prefix(base).ok().and_then(bundle_name) {
                out.push(name);
            }
        }
        Ok(())
    }
    let mut out = Vec::new();
    walk(dir, dir, &mut out)?;
    out.sort();
    Ok(out)
}

/// Rules across files that a schema can't express, as `catalogue/tools/validate.mjs` checks
/// them: each runtime or service file's `id` matches its name; every image ID used is pinned in
/// `images.json`; versions, extension names, package-manager IDs and rule IDs are unique; at
/// most one recommended version per runtime, service and package manager.
pub fn bundle_rules(files: &serde_json::Map<String, Value>) -> Vec<String> {
    let mut problems = Vec::new();
    let images = files.get("images.json").and_then(Value::as_object);
    let mut used = |where_: &str, id: &Value| {
        if let Some(id) = id.as_str()
            && !images.is_some_and(|i| i.contains_key(id))
        {
            problems.push(format!("{where_}: {id} isn't in images.json"));
        }
    };
    let mut later = Vec::new();
    for (name, doc) in files {
        if !(name.starts_with("runtimes/") || name.starts_with("services/")) {
            continue;
        }
        let expected = name
            .trim_start_matches("runtimes/")
            .trim_start_matches("services/")
            .trim_end_matches(".json");
        if doc["id"].as_str() != Some(expected) {
            later.push(format!("{name}: id is {}, expected {expected}", doc["id"]));
        }
        let versions = doc["versions"].as_array().cloned().unwrap_or_default();
        later.extend(duplicates(name, versions.iter().map(|v| &v["version"])));
        if versions.iter().filter(|v| v["recommended"] == true).count() > 1 {
            later.push(format!("{name}: more than one recommended version"));
        }
        for v in &versions {
            let at = format!("{name} {}", v["version"].as_str().unwrap_or("?"));
            for id in v["images"]
                .as_object()
                .into_iter()
                .flatten()
                .map(|(_, id)| id)
            {
                used(&at, id);
            }
            used(&at, &v["image"]);
            used(&format!("{at} backup"), &v["backup"]["image"]);
        }
    }
    let managers = files
        .get("package-managers.json")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    for m in &managers {
        let at = format!("package-managers.json {}", m["id"].as_str().unwrap_or("?"));
        used(&at, &m["image"]);
        let versions = m["versions"].as_array().cloned().unwrap_or_default();
        if versions.iter().filter(|v| v["recommended"] == true).count() > 1 {
            later.push(format!("{at}: more than one recommended version"));
        }
        later.extend(duplicates(&at, versions.iter().map(|v| &v["version"])));
    }
    later.extend(duplicates(
        "package-managers.json",
        managers.iter().map(|m| &m["id"]),
    ));
    let list = |f: &str| {
        files
            .get(f)
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default()
    };
    later.extend(duplicates(
        "php-extensions.json",
        list("php-extensions.json").iter().map(|e| &e["name"]),
    ));
    later.extend(duplicates(
        "known-issues.json",
        list("known-issues.json").iter().map(|r| &r["id"]),
    ));
    problems.extend(later);
    problems
}

fn duplicates<'a>(at: &str, values: impl Iterator<Item = &'a Value>) -> Vec<String> {
    let mut seen = HashSet::new();
    values
        .filter_map(Value::as_str)
        .filter(|v| !seen.insert(*v))
        .map(|v| format!("{at}: {v} appears twice"))
        .collect()
}

/// The head as recorded.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Head {
    pub version: String,
    pub sequence: u64,
    pub published_at: String,
    pub expires_at: String,
    pub key_id: String,
    pub source: String,
    pub path: PathBuf,
}

impl Head {
    /// Whether it's past `expires_at` at `now` (stored times compare as text).
    pub fn expired(&self, now: &str) -> bool {
        now >= self.expires_at.as_str()
    }

    pub fn json(&self, now: &str) -> Value {
        json!({
            "version": self.version,
            "sequence": self.sequence,
            "published_at": self.published_at,
            "expires_at": self.expires_at,
            "expired": self.expired(now),
            "source": self.source,
        })
    }
}

/// Where a bundle came from (`catalogue_versions.source`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Source {
    /// Shipped inside the installer.
    Baseline,
    /// Downloaded as the new head.
    Download,
    /// Fetched as a pinned version for an old build (§6.3): never the head.
    Archive,
}

impl Source {
    fn as_str(self) -> &'static str {
        match self {
            Self::Baseline => "baseline",
            Self::Download => "download",
            Self::Archive => "archive",
        }
    }
}

/// Installs the built-in baseline `bundle` (a `tar.zst`) as the head, if it's newer than the
/// head (§8). `None` when a newer head is already installed (a downloaded catalogue), which
/// isn't an error; installing the same baseline again changes nothing. Verified like any
/// bundle, against `keys`.
pub async fn install_baseline(
    database: &Database,
    catalogue_dir: &Path,
    bundle: &[u8],
    keys: &[(&str, [u8; 32])],
) -> Result<Option<Verified>, Error> {
    std::fs::create_dir_all(catalogue_dir).map_err(io)?;
    let archive = catalogue_dir.join(format!(
        ".baseline-{}.tar.zst",
        sha256_hex(&now_millis().to_be_bytes())
    ));
    std::fs::write(&archive, bundle).map_err(io)?;
    let result = install(database, catalogue_dir, &archive, Source::Baseline, keys).await;
    let _ = std::fs::remove_file(&archive);
    match result {
        // Installed before, beside a newer head: that head stays in use.
        Ok(v) => match head(database).await {
            Ok(Some(h)) if h.version != v.version => Ok(None),
            _ => Ok(Some(v)),
        },
        Err(Error::Rollback { .. }) => Ok(None),
        Err(e) => Err(e),
    }
}

/// The head, if there is one.
pub async fn head(database: &Database) -> Result<Option<Head>, DbError> {
    database
        .read(|c| {
            c.query_row(
                "SELECT version, sequence, published_at, expires_at, key_id, source, local_path
                 FROM catalogue_versions WHERE is_head = 1",
                [],
                |r| {
                    Ok(Head {
                        version: r.get(0)?,
                        sequence: r.get::<_, i64>(1)?.max(0) as u64,
                        published_at: r.get(2)?,
                        expires_at: r.get(3)?,
                        key_id: r.get(4)?,
                        source: r.get(5)?,
                        path: PathBuf::from(r.get::<_, String>(6)?),
                    })
                },
            )
            .optional()
        })
        .await
}

/// Unpacks, verifies and installs the bundle at `archive` into `<catalogue_dir>/<version>/`.
/// A `Baseline` or `Download` bundle becomes the head only if its sequence is higher than the
/// head's (else `Rollback`, and nothing changes); an `Archive` bundle is installed beside it.
/// Installing a version that's already there with the same manifest changes nothing.
pub async fn install(
    database: &Database,
    catalogue_dir: &Path,
    archive: &Path,
    source: Source,
    keys: &[(&str, [u8; 32])],
) -> Result<Verified, Error> {
    let staging = catalogue_dir.join(format!(
        ".incoming-{}",
        sha256_hex(&now_millis().to_be_bytes())
    ));
    let result = install_from(database, catalogue_dir, archive, &staging, source, keys).await;
    let _ = std::fs::remove_dir_all(&staging);
    result
}

async fn install_from(
    database: &Database,
    catalogue_dir: &Path,
    archive: &Path,
    staging: &Path,
    source: Source,
    keys: &[(&str, [u8; 32])],
) -> Result<Verified, Error> {
    let _ = std::fs::remove_dir_all(staging);
    unpack(archive, staging)?;
    let verified = verify(staging, keys)?;
    let target = catalogue_dir.join(&verified.version);
    let existing: Option<String> = {
        let v = verified.version.clone();
        database
            .read(move |c| {
                c.query_row(
                    "SELECT manifest_sha256 FROM catalogue_versions WHERE version = ?1",
                    [v],
                    |r| r.get(0),
                )
                .optional()
            })
            .await
            .map_err(|e| Error::Io(e.to_string()))?
    };
    // The same bundle again changes nothing.
    if existing.as_deref() == Some(verified.manifest_sha256.as_str()) {
        return Ok(verified);
    }
    let current = head(database).await.map_err(|e| Error::Io(e.to_string()))?;
    let as_head = source != Source::Archive;
    if as_head
        && let Some(h) = &current
        && verified.sequence <= h.sequence
    {
        return Err(Error::Rollback {
            sequence: verified.sequence,
            head: h.sequence,
        });
    }
    match existing {
        Some(sha) if sha == verified.manifest_sha256 => {}
        Some(_) => {
            return Err(Error::Invalid(vec![format!(
                "another bundle with version {} is already installed",
                verified.version
            )]));
        }
        None => {
            let _ = std::fs::remove_dir_all(&target);
            std::fs::rename(staging, &target).map_err(io)?;
        }
    }
    let v = verified.clone();
    let path = target.to_string_lossy().into_owned();
    database
        .write(move |tx| {
            tx.execute(
                "INSERT INTO catalogue_versions (version, sequence, published_at, expires_at,
                   key_id, manifest_sha256, local_path, is_head, source, fetched_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, 0, ?8, ?9)
                 ON CONFLICT (version) DO NOTHING",
                params![
                    v.version,
                    v.sequence as i64,
                    v.published_at,
                    v.expires_at,
                    v.key_id,
                    v.manifest_sha256,
                    path,
                    source.as_str(),
                    rfc3339_utc_millis(now_millis()),
                ],
            )?;
            if as_head {
                tx.execute(
                    "UPDATE catalogue_versions SET is_head = 0 WHERE is_head = 1",
                    [],
                )?;
                tx.execute(
                    "UPDATE catalogue_versions SET is_head = 1 WHERE version = ?1",
                    [&v.version],
                )?;
            }
            Ok(())
        })
        .await
        .map_err(|e| Error::Io(e.to_string()))?;
    Ok(verified)
}

/// One revocation from the head's `revocations.json` (§6.4).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Revocation {
    /// A revoked image digest (`sha256:…`), or
    pub digest: Option<String>,
    /// a revoked catalogue version.
    pub catalogue_version: Option<String>,
    pub reason: String,
    /// `critical` blocks every environment; `high` blocks production.
    pub severity: String,
}

/// The head's revocations; none when there is no head.
pub async fn revocations(database: &Database) -> Result<Vec<Revocation>, Error> {
    let Some(h) = head(database).await.map_err(|e| Error::Io(e.to_string()))? else {
        return Ok(Vec::new());
    };
    let bytes = std::fs::read(h.path.join("revocations.json")).map_err(io)?;
    let list: Vec<Value> =
        serde_json::from_slice(&bytes).map_err(|e| Error::Invalid(vec![e.to_string()]))?;
    Ok(list
        .iter()
        .map(|r| Revocation {
            digest: r["digest"].as_str().map(str::to_owned),
            catalogue_version: r["catalogue_version"].as_str().map(str::to_owned),
            reason: r["reason"].as_str().unwrap_or_default().to_owned(),
            severity: r["severity"].as_str().unwrap_or("high").to_owned(),
        })
        .collect())
}

/// The revocation of `digest` or `catalogue_version`, if the list has one.
pub fn revoked<'a>(
    list: &'a [Revocation],
    digest: Option<&str>,
    catalogue_version: Option<&str>,
) -> Option<&'a Revocation> {
    list.iter().find(|r| {
        (digest.is_some() && r.digest.as_deref() == digest)
            || (catalogue_version.is_some() && r.catalogue_version.as_deref() == catalogue_version)
    })
}

/// The time now, as stored (for [`Head::expired`]).
pub fn now() -> String {
    rfc3339_utc_millis(now_millis())
}

#[cfg(test)]
mod tests;
