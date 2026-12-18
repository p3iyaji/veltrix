//! Releases (FR-10; Deployment Spec §6.1–6.4; E20-07, owner decisions 2026-12-18).
//!
//! A successful `image_build` or `static_build` stage creates the run's release: an immutable
//! `releases` row with the commit, the configuration hash, the dependencies and their hash,
//! the catalogue version, the artefact's identity (the image ID, or the static archive's
//! SHA-256), the platform, the catalogue images it's built from, its SBOM, the image's smoke
//! test, the commit's author and the time. `pipeline_runs.release_id` points at it.
//!
//! - **Platform:** that of the servers the deployment stages using this build point at (their
//!   environments' `target`: the project's binding of that name, else the server so labelled,
//!   with the architecture inspection recorded;
//!   `local` is this computer's). Different architectures fail the stage (multi-architecture
//!   builds are R2). None known means `linux/amd64`, said to be assumed.
//! - **`image_build`:** builds the stage's Dockerfile (else `project.json`'s
//!   `build.dockerfile`; `generated` is `Dockerfile`) in the stage's workspace, with its
//!   `build_secrets` as BuildKit secrets (never build args); tags the image
//!   `veltrix.local/<slug>:<rid>` so cleanup keeps it; smoke-tests it (§6.3), with the first
//!   deployment environment's non-secret variables; and stores its SBOM (`sbom: false` skips
//!   it). A smoke test that fails or can't run doesn't fail the stage: the release records it,
//!   the stage succeeds with a warning, and readiness blocks production (owner decision).
//! - **`static_build`:** its deterministic archive (E18-10) is the release's artefact, with an
//!   SBOM of the app's lock files; there's nothing to smoke-test.
//! - The image tarball and Laravel's release-directory archive are made when a deployment first
//!   needs them (E29; owner decision), not here.

use std::collections::{BTreeMap, BTreeSet};

use serde_json::{Value, json};

use super::{RunContext, Shared, Ws, db_error, deps_of, internal, now, step_failed, uuid_string};
use crate::audit::{self, AuditEvent};
use crate::ipc::jsonrpc::RpcError;
use crate::joblogs::Stream;
use crate::jobs::JobContext;
use crate::runtime::{build, smoke};
use crate::templates::Image;

/// The platform a release is built for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Target {
    pub platform: String,
    /// No deployment target's architecture is known: `linux/amd64` is assumed.
    pub assumed: bool,
    /// The environments the build's deployment stages deploy to.
    pub environments: Vec<String>,
}

/// The deployment stages that deploy what `sid` builds: those naming it in `release_from`, or
/// with no `release_from` and `sid` among their ancestors.
fn deployments_of(pipeline: &Value, sid: &str) -> Vec<Value> {
    let stages: Vec<Value> = pipeline["stages"].as_array().cloned().unwrap_or_default();
    let by_id = |id: &str| stages.iter().find(|s| s["id"] == id).cloned();
    let ancestor = |from: &Value| {
        let mut queue: Vec<String> = deps_of(from);
        let mut seen = BTreeSet::new();
        while let Some(d) = queue.pop() {
            if d == sid {
                return true;
            }
            if seen.insert(d.clone())
                && let Some(s) = by_id(&d)
            {
                queue.extend(deps_of(&s));
            }
        }
        false
    };
    stages
        .iter()
        .filter(|s| s["type"] == "deployment")
        .filter(|s| match s["release_from"].as_str() {
            Some(r) => r == sid,
            None => ancestor(s),
        })
        .cloned()
        .collect()
}

/// Maps an inspected architecture to a platform.
fn platform_of(arch: &str) -> Option<&'static str> {
    match arch {
        "x86_64" | "amd64" => Some("linux/amd64"),
        "arm64" | "aarch64" => Some("linux/arm64"),
        _ => None,
    }
}

/// The platform to build `sid` for (see the module docs).
pub(super) async fn target(
    shared: &Shared,
    run: &RunContext,
    sid: &str,
) -> Result<Target, RpcError> {
    let environments: Vec<String> = deployments_of(&run.pipeline, sid)
        .iter()
        .filter_map(|s| s["environment"].as_str().map(str::to_owned))
        .collect();
    let mut platforms: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for env in &environments {
        let file = &run.files[&format!(".veltrix/environments/{env}.json")];
        let Some(t) = file["target"].as_str() else {
            continue;
        };
        let platform = if t == "local" {
            Some(run.platform.clone())
        } else {
            let (project, name) = (run.project, t.to_owned());
            let arch: Option<String> = shared
                .database
                .read(move |c| {
                    // The project's binding of the target name, else the server so labelled.
                    c.query_row(
                        "SELECT s.arch FROM servers s
                          WHERE s.id = (SELECT server_id FROM deploy_targets
                                         WHERE project_id = ?1 AND target_name = ?2)
                             OR (s.label = ?2 AND NOT EXISTS (SELECT 1 FROM deploy_targets
                                         WHERE project_id = ?1 AND target_name = ?2))
                          LIMIT 1",
                        rusqlite::params![project.as_slice(), name],
                        |r| r.get::<_, Option<String>>(0),
                    )
                    .or_else(|e| match e {
                        rusqlite::Error::QueryReturnedNoRows => Ok(None),
                        e => Err(e),
                    })
                })
                .await
                .map_err(db_error)?;
            arch.as_deref().and_then(platform_of).map(str::to_owned)
        };
        if let Some(p) = platform {
            platforms.entry(p).or_default().push(env.clone());
        }
    }
    match platforms.len() {
        0 => Ok(Target {
            platform: "linux/amd64".into(),
            assumed: true,
            environments,
        }),
        1 => Ok(Target {
            platform: platforms.into_keys().next().unwrap_or_default(),
            assumed: false,
            environments,
        }),
        _ => Err(RpcError::veltrix(
            "PIPELINE_STEP_FAILED",
            format!(
                "{sid} deploys to servers of different architectures ({}), and one build can't serve them all. Multi-architecture builds come in a later version.",
                platforms
                    .iter()
                    .map(|(p, envs)| format!("{p}: {}", envs.join(", ")))
                    .collect::<Vec<_>>()
                    .join("; ")
            ),
            json!({ "stage": sid, "platforms": platforms }),
        )),
    }
}

/// `YYYYMMDD-HHMMSS-<first 8 hex of the digest>` (§6.1), in UTC.
fn rid(at: &str, digest: &str) -> String {
    let d: String = at.chars().filter(char::is_ascii_digit).take(14).collect();
    let hex = digest.strip_prefix("sha256:").unwrap_or(digest);
    format!(
        "{}-{}-{}",
        d.get(..8).unwrap_or(""),
        d.get(8..14).unwrap_or(""),
        hex.get(..8).unwrap_or(hex)
    )
}

/// The catalogue images a Dockerfile is built from: those whose pinned reference it names.
fn resolved_images(dockerfile: &str, images: &Value) -> Vec<Image> {
    let mut out: Vec<Image> = images
        .as_object()
        .into_iter()
        .flatten()
        .filter_map(|(id, _)| Image::from_catalogue(images, id))
        .filter(|i| dockerfile.contains(&i.reference))
        .collect();
    out.sort_by(|a, b| a.id.cmp(&b.id));
    out.dedup_by(|a, b| a.reference == b.reference);
    out
}

fn sha256(bytes: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    Sha256::digest(bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// What a release records, beyond the run's own facts.
struct New<'a> {
    digest: &'a str,
    digest_kind: &'static str,
    target: &'a Target,
    resolved: &'a [Image],
    sbom: Option<[u8; 16]>,
    archive: Option<[u8; 16]>,
    smoke: &'static str,
    created_at: String,
    rid: String,
}

/// Stores the release (immutable), links its artefacts and the run to it, and audits it.
async fn record(
    shared: &Shared,
    ctx: &JobContext,
    run: &RunContext,
    sid: &str,
    n: New<'_>,
) -> Result<Value, RpcError> {
    let id = crate::ipc::secret::uuid_v7_bytes().map_err(internal)?;
    let deps = run
        .files
        .get(".veltrix/dependencies.json")
        .cloned()
        .unwrap_or(Value::Null);
    let deps_hash = sha256(crate::canonical::canonical_json(&deps).as_bytes());
    let catalogue = deps["catalogue_version"].as_str().unwrap_or("").to_owned();
    let resolved = Value::Array(
        n.resolved
            .iter()
            .map(|i| json!({ "id": i.id, "reference": i.reference }))
            .collect(),
    );
    let summary = json!({
        "release_id": uuid_string(&id),
        "rid": n.rid,
        "digest": n.digest,
        "digest_kind": n.digest_kind,
        "platform": n.target.platform,
        "platform_assumed": n.target.assumed,
        "smoke_test": n.smoke,
        "sbom": n.sbom.map(|s| uuid_string(&s)),
        "author": run.author,
        "commit": run.commit.as_str(),
    });
    let (project, run_id) = (run.project, ctx.input_run());
    let row = (
        n.rid.clone(),
        run.commit.as_str().to_owned(),
        run.config_hash.clone(),
        deps_hash,
        catalogue,
        n.digest.to_owned(),
        n.digest_kind,
        n.target.platform.clone(),
        resolved.to_string(),
        n.sbom,
        n.smoke,
        run.author.clone(),
        n.created_at,
    );
    let (archive, audit_data, stage) = (n.archive, summary.clone(), sid.to_owned());
    shared
        .database
        .write(move |tx| {
            tx.execute(
                "INSERT INTO releases (id, project_id, rid, run_id, commit_sha, config_hash,
                   dependencies_hash, catalogue_version, digest, digest_kind, platform,
                   resolved_images, sbom_artifact_id, smoke_test, author, created_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16)",
                rusqlite::params![
                    id.as_slice(),
                    project.as_slice(),
                    row.0,
                    run_id.as_slice(),
                    row.1,
                    row.2,
                    row.3,
                    row.4,
                    row.5,
                    row.6,
                    row.7,
                    row.8,
                    row.9.as_ref().map(|s| s.to_vec()),
                    row.10,
                    row.11,
                    row.12
                ],
            )?;
            for (artifact, role) in [(row.9, "sbom"), (archive, "archive")] {
                if let Some(a) = artifact {
                    tx.execute(
                        "INSERT OR IGNORE INTO release_artifacts (release_id, artifact_id, role)
                         VALUES (?1, ?2, ?3)",
                        rusqlite::params![id.as_slice(), a.as_slice(), role],
                    )?;
                }
            }
            tx.execute(
                "UPDATE pipeline_runs SET release_id = ?1 WHERE id = ?2 AND release_id IS NULL",
                rusqlite::params![id.as_slice(), run_id.as_slice()],
            )?;
            let mut data = audit_data;
            data["stage_id"] = json!(stage);
            let mut event = AuditEvent::new("release.create", data);
            event.subject_type = Some("release".into());
            event.subject_id = Some(id);
            event.project_id = Some(project);
            event.correlation_id = Some(run_id);
            audit::record(tx, &event)?;
            Ok(())
        })
        .await
        .map_err(db_error)?;
    ctx.log(
        Stream::System,
        Some(sid),
        &format!(
            "release {} ({}, {}{})",
            summary["rid"].as_str().unwrap_or(""),
            n.digest,
            n.target.platform,
            if n.target.assumed { ", assumed" } else { "" }
        ),
    );
    Ok(summary)
}

trait RunInput {
    /// The run's ID, from a step's input.
    fn input_run(&self) -> [u8; 16];
}

impl RunInput for JobContext {
    fn input_run(&self) -> [u8; 16] {
        self.input
            .get("run_id")
            .and_then(Value::as_str)
            .and_then(crate::ipc::secret::parse_uuid)
            .unwrap_or([0; 16])
    }
}

fn log_target(ctx: &JobContext, sid: &str, t: &Target) {
    let line = if t.assumed {
        format!(
            "building for {}: no deployment target's architecture is known yet, so it's assumed",
            t.platform
        )
    } else {
        format!(
            "building for {}, the deployment targets' platform",
            t.platform
        )
    };
    ctx.log(Stream::System, Some(sid), &line);
}

/// The SBOM of the app's lock files and `images`, stored; its artefact ID. Problems reading a
/// lock file are logged, not fatal.
#[allow(clippy::too_many_arguments)]
async fn sbom(
    shared: &Shared,
    ctx: &JobContext,
    run: &RunContext,
    sid: &str,
    app_dir: &std::path::Path,
    rid: &str,
    digest: &str,
    platform: &str,
    images: &[Image],
) -> Result<[u8; 16], RpcError> {
    let lock_files = crate::sbom::lock_files(app_dir);
    let timestamp = now();
    let (doc, problems) = crate::sbom::generate(&crate::sbom::Inputs {
        app: &run.slug,
        version: rid,
        image_id: digest,
        platform,
        lock_files: &lock_files,
        images,
        timestamp: &timestamp,
    });
    for p in problems {
        ctx.log(Stream::System, Some(sid), &format!("SBOM: {p}"));
    }
    let store = crate::artefacts::Store::open(&shared.data).map_err(internal)?;
    crate::sbom::store(&store, &shared.database, &doc)
        .await
        .map_err(internal)
}

fn app_dir(run: &RunContext, ws: &Ws) -> std::path::PathBuf {
    if run.root.is_empty() {
        ws.dir.clone()
    } else {
        ws.dir.join(&run.root)
    }
}

/// `image_build`: build, tag, smoke-test, SBOM, release (see the module docs).
pub(super) async fn image_build(
    shared: &Shared,
    ctx: &JobContext,
    run: &RunContext,
    stage: &Value,
    sid: &str,
) -> Result<Value, RpcError> {
    let ws = super::stage_workspace(shared, ctx, run, stage, sid).await?;
    let target = target(shared, run, sid).await?;
    log_target(ctx, sid, &target);
    // The smoke test's labels: the step's job and no run, so its networks are its own (they're
    // named after the run when there is one) and its cleanup takes only what it made.
    let labels = crate::runtime::container::Labels {
        install: shared.install.clone(),
        job: ctx.id,
        run: None,
        project: Some(run.project),
    };
    let project = run
        .files
        .get(".veltrix/project.json")
        .cloned()
        .unwrap_or(Value::Null);
    let app = app_dir(run, &ws);

    // The Dockerfile, inside the build context.
    let context = super::super::clean(stage["context"].as_str().unwrap_or("."));
    let dockerfile = match stage["dockerfile"]
        .as_str()
        .or(project["build"]["dockerfile"].as_str())
    {
        None | Some("generated") => "Dockerfile".to_owned(),
        Some(p) => super::super::clean(p),
    };
    let in_context = if context.is_empty() {
        Some(dockerfile.clone())
    } else {
        dockerfile
            .strip_prefix(&format!("{context}/"))
            .map(str::to_owned)
    };
    let Some(in_context) = in_context else {
        return Err(step_failed(
            stage,
            format!("{dockerfile} isn't inside the build context {context}."),
            json!({ "dockerfile": dockerfile, "context": context }),
        ));
    };
    let context_dir = if context.is_empty() {
        app.clone()
    } else {
        app.join(&context)
    };
    let Ok(text) = std::fs::read_to_string(context_dir.join(&in_context)) else {
        return Err(step_failed(
            stage,
            format!("There's no {dockerfile} to build the image from."),
            json!({ "dockerfile": dockerfile }),
        ));
    };

    // Its secrets, as BuildKit secret mounts only.
    let names: Vec<crate::secrets::Declared> = stage["build_secrets"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .map(|n| crate::secrets::Declared {
            name: n.to_owned(),
            as_file: false,
        })
        .collect();
    let mut secrets = Vec::new();
    if !names.is_empty() {
        let crate::vault::VaultState::Ready(vault) = &*shared.vault else {
            return Err(RpcError::veltrix(
                "VAULT_LOCKED",
                "the build needs secrets, and the vault can't be used",
                json!({}),
            ));
        };
        for r in crate::secrets::release(
            &shared.database,
            vault,
            &run.project,
            &crate::secrets::Scope::Pipeline,
            &names,
            &|n, v| ctx.protect(n, v),
        )
        .await?
        {
            secrets.push(build::BuildSecret {
                name: r.name,
                version: r.version.to_string(),
                value: r.value,
            });
        }
    }
    // A Dockerfile that mounts secrets without the rotation ARG is rebuilt in full (E08-05).
    let no_cache =
        !secrets.is_empty() && build::secret_versions_arg(&text) == build::SecretArg::Missing;
    if no_cache {
        ctx.log(
            Stream::System,
            Some(sid),
            "the Dockerfile doesn't declare VELTRIX_SECRET_VERSIONS, so every step is built again in case a secret changed",
        );
    }

    let worktrees = shared.data.join("worktrees");
    let built = build::build(
        &run.tool,
        &run.endpoint,
        &worktrees,
        &build::Request {
            context: &context_dir,
            dockerfile: Some(&in_context),
            platform: &target.platform,
            tag: None,
            secrets: &secrets,
            no_cache,
            labels: &run.labels,
        },
        &ctx.token,
        ctx,
    )
    .await?;
    let digest = built.image_id;
    let created_at = now();
    let rid = rid(&created_at, &digest);
    run.docker
        .tag_image(
            &digest,
            Some(bollard::query_parameters::TagImageOptions {
                repo: Some(format!("veltrix.local/{}", run.slug)),
                tag: Some(rid.clone()),
            }),
        )
        .await
        .map_err(|e| internal(format!("the image couldn't be tagged: {e}")))?;

    // The smoke test (§6.3), with the first deployment environment's non-secret variables.
    let variables: BTreeMap<String, String> = target
        .environments
        .first()
        .and_then(|e| {
            run.files
                .get(&format!(".veltrix/environments/{e}.json"))
                .and_then(|f| f["variables"].as_object().cloned())
        })
        .into_iter()
        .flatten()
        .filter_map(|(k, v)| match v {
            Value::String(s) => Some((k, s)),
            Value::Number(n) => Some((k, n.to_string())),
            Value::Bool(b) => Some((k, b.to_string())),
            _ => None,
        })
        .collect();
    let deps = run
        .files
        .get(".veltrix/dependencies.json")
        .cloned()
        .unwrap_or(Value::Null);
    let smoke_report = match smoke::plan(&project, &deps, &variables, Some(&run.catalogue.images))?
    {
        Err(why) => json!({ "outcome": "not_run", "cause": why, "steps": [] }),
        Ok(plan) => {
            let log = |l: &str| ctx.log(Stream::System, Some(sid), l);
            smoke::run(
                &run.docker,
                &run.host,
                &worktrees,
                &digest,
                &plan,
                &labels,
                &target.platform,
                None,
                &ctx.token,
                &log,
            )
            .await?
            .json()
        }
    };
    let smoke_outcome: &'static str = match smoke_report["outcome"].as_str() {
        Some("passed") => "passed",
        Some("failed") => "failed",
        _ => "not_run",
    };

    let resolved = resolved_images(&text, &run.catalogue.images);
    let sbom_id = if stage["sbom"] == false {
        None
    } else {
        Some(
            sbom(
                shared,
                ctx,
                run,
                sid,
                &app,
                &rid,
                &digest,
                &target.platform,
                &resolved,
            )
            .await?,
        )
    };
    let release = record(
        shared,
        ctx,
        run,
        sid,
        New {
            digest: &digest,
            digest_kind: "image_id",
            target: &target,
            resolved: &resolved,
            sbom: sbom_id,
            archive: None,
            smoke: smoke_outcome,
            created_at,
            rid,
        },
    )
    .await?;
    let warning = match smoke_outcome {
        "passed" => None,
        "failed" => Some(format!(
            "the image's smoke test failed{}: production deployments of this release are blocked",
            smoke_report["cause"]
                .as_str()
                .map(|c| format!(" ({c})"))
                .unwrap_or_default()
        )),
        _ => Some(format!(
            "the image's smoke test couldn't run{}: production deployments of this release are blocked",
            smoke_report["cause"]
                .as_str()
                .map(|c| format!(" ({c})"))
                .unwrap_or_default()
        )),
    };
    if let Some(w) = &warning {
        ctx.log(Stream::System, Some(sid), w);
    }
    Ok(json!({ "release": release, "smoke_test": smoke_report, "warning": warning }))
}

/// `static_build`'s release, from its archive (already in the store): recorded, with an SBOM of
/// the app's lock files.
pub(super) async fn static_release(
    shared: &Shared,
    ctx: &JobContext,
    run: &RunContext,
    ws: &Ws,
    sid: &str,
    archive: &crate::archive::Archive,
) -> Result<Value, RpcError> {
    let target = target(shared, run, sid).await?;
    let artifact = crate::archive::record(&shared.database, archive).await?;
    let created_at = now();
    let rid = rid(&created_at, &archive.digest);
    let sbom_id = sbom(
        shared,
        ctx,
        run,
        sid,
        &app_dir(run, ws),
        &rid,
        &archive.digest,
        &target.platform,
        &[],
    )
    .await?;
    record(
        shared,
        ctx,
        run,
        sid,
        New {
            digest: &archive.digest,
            digest_kind: "archive_sha256",
            target: &target,
            resolved: &[],
            sbom: Some(sbom_id),
            archive: Some(artifact),
            smoke: "not_run",
            created_at,
            rid,
        },
    )
    .await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn release_ids() {
        assert_eq!(
            rid("2026-12-18T09:08:07.123Z", "sha256:3f2a91bc77"),
            "20261218-090807-3f2a91bc"
        );
    }

    #[test]
    fn deployments_of_a_build() {
        let p = json!({ "stages": [
            { "id": "build", "type": "image_build" },
            { "id": "other", "type": "image_build" },
            { "id": "gate", "type": "manual_approval", "depends_on": ["build"] },
            { "id": "staging", "type": "deployment", "environment": "staging", "depends_on": ["build"] },
            { "id": "prod", "type": "deployment", "environment": "production", "depends_on": ["gate"] },
            { "id": "named", "type": "deployment", "environment": "x", "release_from": "other", "depends_on": ["build", "other"] }
        ] });
        let ids: Vec<String> = deployments_of(&p, "build")
            .iter()
            .map(|s| s["id"].as_str().unwrap().to_owned())
            .collect();
        assert_eq!(ids, ["staging", "prod"]);
        assert_eq!(deployments_of(&p, "other").len(), 1);
    }

    #[test]
    fn images_named_by_the_dockerfile() {
        let images = json!({
            "catalogue:php-8.4-fpm": { "ref": "php:8.4-fpm", "index_digest": format!("sha256:{}", "a".repeat(64)) },
            "catalogue:node-24": { "ref": "node:24", "index_digest": format!("sha256:{}", "b".repeat(64)) },
        });
        let df = format!("FROM php:8.4-fpm@sha256:{} AS app\n", "a".repeat(64));
        let r = resolved_images(&df, &images);
        assert_eq!(r.len(), 1);
        assert_eq!(r[0].id, "catalogue:php-8.4-fpm");
    }
}
