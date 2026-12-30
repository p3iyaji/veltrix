//! Release history (UX S-15; FR-10; E28-01, owner decisions 2026-12-29).
//!
//! Releases are recorded when a build stage succeeds (E20-07) and never change. This module
//! reads them for the screens:
//!
//! - [`list`]: a project's releases, newest first, with the run that built each.
//! - [`get`]: one release's record: everything recorded at build time, the dependency versions
//!   from the configuration snapshot it was built with, the run and its test reports, and the
//!   **previous build**: the release built before it from the same branch. Once deployments
//!   exist (E29), each deployment also records the release it replaced in its environment.
//! - [`sbom_path`]: where its SBOM is in the artefact store, for `release.sbom.export`.

use crate::db::{Database, DbError};
use crate::ipc::secret::uuid_string;
use serde_json::{Value, json};

/// The most releases [`list`] returns.
pub const LIST_LIMIT: i64 = 100;

const COLUMNS: &str = "r.id, r.rid, r.commit_sha, r.digest, r.digest_kind, r.platform, r.smoke_test, \
     r.author, r.created_at, p.number, p.ref_name, r.config_hash, r.dependencies_hash, \
     r.catalogue_version, r.resolved_images, r.sbom_artifact_id, r.registry_digest, p.id, p.state";

fn row(r: &rusqlite::Row<'_>) -> rusqlite::Result<Value> {
    let id: Vec<u8> = r.get(0)?;
    let run: Vec<u8> = r.get(17)?;
    Ok(json!({
        "release_id": uuid_string(&<[u8; 16]>::try_from(id).unwrap_or([0; 16])),
        "rid": r.get::<_, String>(1)?,
        "commit_sha": r.get::<_, String>(2)?,
        "digest": r.get::<_, String>(3)?,
        "digest_kind": r.get::<_, String>(4)?,
        "platform": r.get::<_, String>(5)?,
        "smoke_test": r.get::<_, String>(6)?,
        "author": r.get::<_, String>(7)?,
        "created_at": r.get::<_, String>(8)?,
        "run_number": r.get::<_, i64>(9)?,
        "branch": r.get::<_, Option<String>>(10)?,
        "config_hash": r.get::<_, String>(11)?,
        "dependencies_hash": r.get::<_, String>(12)?,
        "catalogue_version": r.get::<_, String>(13)?,
        "resolved_images": serde_json::from_str::<Value>(&r.get::<_, String>(14)?).unwrap_or(Value::Null),
        "sbom": r.get::<_, Option<Vec<u8>>>(15)?.is_some(),
        "registry_digest": r.get::<_, Option<String>>(16)?,
        "run_id": uuid_string(&<[u8; 16]>::try_from(run).unwrap_or([0; 16])),
        "run_state": r.get::<_, String>(18)?,
    }))
}

/// The project's releases, newest first (at most [`LIST_LIMIT`]).
pub async fn list(db: &Database, project: [u8; 16]) -> Result<Vec<Value>, DbError> {
    db.read(move |c| {
        let mut stmt = c.prepare(&format!(
            "SELECT {COLUMNS} FROM releases r JOIN pipeline_runs p ON p.id = r.run_id
              WHERE r.project_id = ?1 ORDER BY r.created_at DESC, r.rid DESC LIMIT ?2"
        ))?;
        stmt.query_map(rusqlite::params![project.as_slice(), LIST_LIMIT], row)?
            .collect()
    })
    .await
}

/// Release `rid` of `project`, as [`list`] shows it, if there is one.
pub async fn one(db: &Database, project: [u8; 16], rid: &str) -> Result<Option<Value>, DbError> {
    let rid = rid.to_owned();
    db.read(move |c| {
        use rusqlite::OptionalExtension;
        c.query_row(
            &format!(
                "SELECT {COLUMNS} FROM releases r JOIN pipeline_runs p ON p.id = r.run_id
                  WHERE r.project_id = ?1 AND r.rid = ?2"
            ),
            rusqlite::params![project.as_slice(), rid],
            row,
        )
        .optional()
    })
    .await
}

/// The release built before `release` from the same branch, if any: `{rid, commit_sha}`.
pub async fn previous(
    db: &Database,
    project: [u8; 16],
    release: &Value,
) -> Result<Option<Value>, DbError> {
    let (at, rid, branch) = (
        release["created_at"]
            .as_str()
            .unwrap_or_default()
            .to_owned(),
        release["rid"].as_str().unwrap_or_default().to_owned(),
        release["branch"].as_str().map(str::to_owned),
    );
    db.read(move |c| {
        use rusqlite::OptionalExtension;
        c.query_row(
            "SELECT r.rid, r.commit_sha FROM releases r JOIN pipeline_runs p ON p.id = r.run_id
              WHERE r.project_id = ?1 AND p.ref_name IS ?2
                AND (r.created_at < ?3 OR (r.created_at = ?3 AND r.rid < ?4))
              ORDER BY r.created_at DESC, r.rid DESC LIMIT 1",
            rusqlite::params![project.as_slice(), branch, at, rid],
            |r| Ok(json!({ "rid": r.get::<_, String>(0)?, "commit_sha": r.get::<_, String>(1)? })),
        )
        .optional()
    })
    .await
}

/// The runtime and service versions the release was built with, from the configuration
/// snapshot for its hash: `[{kind, name, version}]`. Empty when the snapshot was pruned.
pub async fn dependencies(db: &Database, config_hash: &str) -> Result<Vec<Value>, DbError> {
    let Some(snapshot) = crate::config::drift::snapshot(db, config_hash).await? else {
        return Ok(Vec::new());
    };
    let deps = snapshot
        .get(crate::config::rules::DEPENDENCIES)
        .cloned()
        .unwrap_or(Value::Null);
    let mut out = Vec::new();
    if let Some(runtimes) = deps["runtimes"].as_object() {
        for (name, r) in runtimes {
            out.push(json!({ "kind": "runtime", "name": name, "version": r["selected"] }));
        }
    }
    for s in deps["services"].as_array().into_iter().flatten() {
        let name = s["name"].as_str().unwrap_or_default();
        let engine = s["engine"].as_str().unwrap_or(name);
        let label = if engine == name {
            name.to_owned()
        } else {
            format!("{name} ({engine})")
        };
        out.push(json!({ "kind": "service", "name": label, "version": s["version"] }));
    }
    Ok(out)
}

/// The SBOM artefact's file for release `rid`, if it has one still in the store.
pub async fn sbom_path(
    db: &Database,
    project: [u8; 16],
    rid: &str,
) -> Result<Option<String>, DbError> {
    let rid = rid.to_owned();
    db.read(move |c| {
        use rusqlite::OptionalExtension;
        c.query_row(
            "SELECT a.local_path FROM releases r JOIN artifacts a ON a.id = r.sbom_artifact_id
              WHERE r.project_id = ?1 AND r.rid = ?2",
            rusqlite::params![project.as_slice(), rid],
            |r| r.get::<_, Option<String>>(0),
        )
        .optional()
        .map(Option::flatten)
    })
    .await
}

/// Whether `rid` looks like a release ID (`YYYYMMDD-HHMMSS-<8 hex>`, Deployment Spec §6.1).
pub fn rid_ok(rid: &str) -> bool {
    let p: Vec<&str> = rid.split('-').collect();
    p.len() == 3
        && p[0].len() == 8
        && p[1].len() == 6
        && p[0].bytes().chain(p[1].bytes()).all(|b| b.is_ascii_digit())
        && (1..=64).contains(&p[2].len())
        && p[2].bytes().all(|b| b.is_ascii_hexdigit())
}

#[cfg(test)]
pub(crate) mod tests;
