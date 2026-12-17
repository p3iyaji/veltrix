//! A project's versions for the Dependencies screen (UX S-16; Catalogue Spec §10, §11.2;
//! E19-05, owner decisions 2026-12-17).
//!
//! [`get`] (`dependencies.get`) describes each runtime and service of `dependencies.json`: the
//! version selected, the constraint and the file it comes from, the update policy, its
//! catalogue status, end-of-life date and latest patch, and every line it could change to
//! (whether the app's constraint allows it, and for services whether the current version
//! upgrades to it in place). The catalogue is the head (§6.2): "change version" and update
//! proposals use it (§10).
//!
//! **Update proposals** (§11.2), by each subject's `update_policy`:
//! - `patch` (runtimes' default): when the head is newer than the catalogue `dependencies.json`
//!   names and has a newer patch or other images for a selected version, moving
//!   `catalogue_version` to the head is proposed, with those versions as the reasons.
//! - `minor`: also the newest newer line the constraint allows (PHP 8.4 → 8.5), with a Level 2
//!   run recommended first.
//! - `manual` (services' default): nothing unless the user asks (`check: true`, *Check for
//!   updates*), when every policy counts as `minor`.
//! - A selected version that has reached end of life always gets a proposal, whatever the
//!   policy: the recommended line (or newest supported one) the constraint allows.
//!
//! [`set`] (`dependencies.set`) writes new versions, update policies or the catalogue version
//! to `dependencies.json` through the configuration writer, so the file is always valid. A
//! version must be a line of the head catalogue that the app's constraint allows; when the
//! named catalogue lacks it, `catalogue_version` moves to the head too (CC4: the named
//! catalogue fixes the images). The screen then runs Level 1 again and offers the commit.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde_json::{Map, Value, json};

use super::Catalogue;
use crate::config::versions::{Registry, Upgrade, WriteError};
use crate::db::{Database, DbError};
use crate::ipc::jsonrpc::RpcError;
use crate::versions::{composer, npm};

/// The file [`set`] writes, from the project folder.
pub const PATH: &str = ".veltrix/dependencies.json";

fn db_error(e: DbError) -> RpcError {
    RpcError::veltrix(e.code(), e.to_string(), json!({}))
}

fn invalid(message: String) -> RpcError {
    RpcError::veltrix("COMPAT_VERSION_INVALID", message, json!({}))
}

/// `2026.12.1` as numbers, for ordering catalogue versions.
fn catalogue_order(v: &str) -> Vec<u64> {
    v.split('.').map(|p| p.parse().unwrap_or(0)).collect()
}

/// Version lines as numbers (`8.10` after `8.9`).
fn line_order(v: &str) -> Vec<u64> {
    v.split('.').map(|p| p.parse().unwrap_or(0)).collect()
}

/// The head catalogue and the one `dependencies.json` names, when it's installed.
struct Catalogues {
    head: Catalogue,
    named: Option<Catalogue>,
}

async fn catalogues(db: &Database, dependencies: &Value) -> Result<Catalogues, RpcError> {
    let head = crate::catalogue::head(db).await.map_err(db_error)?;
    let Some(head) = head else {
        return Err(RpcError::veltrix(
            "COMPAT_NO_CATALOGUE",
            "No catalogue is installed, so versions can't be judged.",
            json!({}),
        ));
    };
    let head_cat = Catalogue::from_dir(&head.path).ok_or_else(|| {
        RpcError::veltrix(
            "COMPAT_NO_CATALOGUE",
            "The installed catalogue couldn't be read.",
            json!({}),
        )
    })?;
    let named = match dependencies["catalogue_version"].as_str() {
        Some(v) if v == head.version => Some(head_cat.clone()),
        Some(v) => {
            let v = v.to_owned();
            db.read(move |c| {
                use rusqlite::OptionalExtension;
                c.query_row(
                    "SELECT local_path FROM catalogue_versions WHERE version = ?1",
                    [v],
                    |r| r.get::<_, String>(0),
                )
                .optional()
            })
            .await
            .map_err(db_error)?
            .and_then(|p| Catalogue::from_dir(&PathBuf::from(p)))
        }
        None => None,
    };
    Ok(Catalogues {
        head: head_cat,
        named,
    })
}

/// The catalogue file of a runtime (`php`, `node`) or service engine.
fn file<'a>(cat: &'a Catalogue, id: &str) -> Option<&'a Value> {
    cat.runtimes.get(id).or_else(|| cat.services.get(id))
}

/// Whether `line` (its latest patch) satisfies `constraint` in the subject's syntax.
fn allows(file: &Value, line: &Value, constraint: Option<&str>) -> bool {
    let Some(c) = constraint else {
        return true;
    };
    let version = Catalogue::patch(line);
    if file["constraint_syntax"] == "npm" {
        npm::parse(c).is_ok() && npm::satisfies(&version, c)
    } else {
        composer::satisfies(&version, c).unwrap_or(false)
    }
}

/// The images a line uses (a runtime's `images`, a service's `image`), with their digests.
fn image_digests(cat: &Catalogue, line: &Value) -> BTreeMap<String, String> {
    let mut ids: Vec<String> = line["images"]
        .as_object()
        .map(|o| {
            o.values()
                .filter_map(|v| v.as_str().map(str::to_owned))
                .collect()
        })
        .unwrap_or_default();
    if let Some(i) = line["image"].as_str() {
        ids.push(i.to_owned());
    }
    ids.into_iter()
        .map(|id| {
            let d = cat.images[&id]["index_digest"]
                .as_str()
                .unwrap_or("")
                .to_owned();
            (id, d)
        })
        .collect()
}

/// One subject (runtime or service) as the screen shows it.
struct Described {
    json: Value,
    proposals: Vec<Value>,
    /// Why the catalogue should move to the head, for this subject.
    catalogue_reason: Option<String>,
}

#[allow(clippy::too_many_arguments)]
fn describe(
    cats: &Catalogues,
    kind: &str,
    key: &str,
    catalogue_id: &str,
    selected: &str,
    constraint: Option<&str>,
    policy: &str,
    check: bool,
) -> Described {
    let label = super::label(catalogue_id).to_owned();
    let Some(head_file) = file(&cats.head, catalogue_id) else {
        return Described {
            json: json!({ "status": null, "choices": [] }),
            proposals: Vec::new(),
            catalogue_reason: None,
        };
    };
    let line = Catalogue::line_of(head_file, selected);
    let entry = Catalogue::version(head_file, &line);
    let mut choices = Vec::new();
    for v in head_file["versions"].as_array().into_iter().flatten() {
        let Some(version) = v["version"].as_str() else {
            continue;
        };
        let mut c = json!({
            "version": version,
            "status": v["status"],
            "eol": v["eol"],
            "latest_patch": v["latest_patch"],
            "recommended": v["recommended"] == true,
            "allowed": allows(head_file, v, constraint),
        });
        if kind == "service" {
            let in_place = version == line
                || v["upgrade_from"]
                    .as_array()
                    .is_some_and(|a| a.iter().any(|f| f == line.as_str()));
            c["upgrade_in_place"] = json!(in_place);
        }
        choices.push(c);
    }
    let mut proposals = Vec::new();
    let status = entry.map(|e| e["status"].as_str().unwrap_or("").to_owned());
    let effective = if check { "minor" } else { policy };

    // A newer line the constraint allows: always for an end-of-life selection, else by policy.
    let newer = |only_supported: bool| {
        let mut best: Option<&Value> = None;
        for v in head_file["versions"].as_array().into_iter().flatten() {
            let ver = v["version"].as_str().unwrap_or("");
            let st = v["status"].as_str().unwrap_or("");
            if line_order(ver) <= line_order(&line)
                || st == "eol"
                || (only_supported && matches!(st, "preview" | "innovation"))
                || !allows(head_file, v, constraint)
            {
                continue;
            }
            let better = match best {
                None => true,
                Some(b) => {
                    (v["recommended"] == true && b["recommended"] != true)
                        || (v["recommended"] == b["recommended"]
                            && line_order(ver) > line_order(b["version"].as_str().unwrap_or("")))
                }
            };
            if better {
                best = Some(v);
            }
        }
        best.and_then(|b| b["version"].as_str().map(str::to_owned))
    };
    if status.as_deref() == Some("eol") {
        if let Some(to) = newer(true) {
            proposals.push(json!({
                "kind": kind, "key": key, "from": line, "to": to,
                "reason": format!("{label} {line} has reached end of life."),
                "level2_recommended": true,
            }));
        }
    } else if effective == "minor"
        && let Some(to) = newer(true)
    {
        proposals.push(json!({
            "kind": kind, "key": key, "from": line, "to": to,
            "reason": format!("{label} {to} is newer, and the app's constraints allow it."),
            "level2_recommended": true,
        }));
    }

    // Newer patch images in the head than in the named catalogue.
    let mut catalogue_reason = None;
    if matches!(effective, "patch" | "minor")
        && let (Some(entry), Some(named)) = (entry, &cats.named)
        && let Some(old) = file(named, catalogue_id).and_then(|f| Catalogue::version(f, &line))
    {
        let (old_patch, new_patch) = (Catalogue::patch(old), Catalogue::patch(entry));
        if old_patch != new_patch {
            catalogue_reason = Some(format!("{label} {old_patch} → {new_patch}"));
        } else if image_digests(named, old) != image_digests(&cats.head, entry) {
            catalogue_reason = Some(format!("{label} {line}: newer images"));
        }
    }

    Described {
        json: json!({
            "line": line,
            "status": status,
            "eol": entry.map(|e| e["eol"].clone()),
            "latest_patch": entry.map(Catalogue::patch),
            "in_catalogue": entry.is_some(),
            "choices": choices,
        }),
        proposals,
        catalogue_reason,
    }
}

/// `dependencies.get {check?}` for the project folder `dir` (see the module documentation).
pub async fn get(db: &Database, dir: &Path, check: bool) -> Result<Value, RpcError> {
    let (_, dependencies, _) = super::service::config(dir)?;
    let cats = catalogues(db, &dependencies).await?;
    let mut proposals = Vec::new();
    let mut reasons = Vec::new();

    let mut runtimes = Vec::new();
    for id in ["php", "node"] {
        let r = &dependencies["runtimes"][id];
        let Some(selected) = r["selected"].as_str() else {
            continue;
        };
        let policy = r["update_policy"].as_str().unwrap_or("patch");
        let d = describe(
            &cats,
            "runtime",
            id,
            id,
            selected,
            r["constraint"].as_str(),
            policy,
            check,
        );
        let mut j = json!({
            "id": id,
            "selected": selected,
            "constraint": r["constraint"],
            "constraint_source": r["constraint_source"],
            "update_policy": policy,
        });
        if let (Value::Object(a), Value::Object(b)) = (&mut j, d.json) {
            a.extend(b);
        }
        runtimes.push(j);
        proposals.extend(d.proposals);
        reasons.extend(d.catalogue_reason);
    }

    let mut services = Vec::new();
    for s in dependencies["services"].as_array().into_iter().flatten() {
        let (Some(name), Some(engine)) = (s["name"].as_str(), s["engine"].as_str()) else {
            continue;
        };
        let version = s["version"].as_str().unwrap_or("");
        let policy = s["update_policy"].as_str().unwrap_or("manual");
        let mut j = json!({
            "name": name,
            "engine": engine,
            "version": version,
            "role": s["role"],
            "managed": s["managed"] != false,
            "update_policy": policy,
        });
        if engine != "sqlite" {
            let d = describe(&cats, "service", name, engine, version, None, policy, check);
            if let (Value::Object(a), Value::Object(b)) = (&mut j, d.json) {
                a.extend(b);
            }
            proposals.extend(d.proposals);
            reasons.extend(d.catalogue_reason);
        }
        services.push(j);
    }

    let named = dependencies["catalogue_version"]
        .as_str()
        .map(str::to_owned);
    let newest = cats.head.version.clone();
    let behind = named
        .as_deref()
        .is_none_or(|n| catalogue_order(n) < catalogue_order(&newest));
    if behind && (!reasons.is_empty() || cats.named.is_none()) {
        proposals.insert(
            0,
            json!({
                "kind": "catalogue",
                "key": "catalogue_version",
                "from": named,
                "to": newest,
                "reason": if reasons.is_empty() {
                    format!("Catalogue {} isn't installed here; {newest} is.", named.clone().unwrap_or_default())
                } else {
                    format!("Newer images: {}.", reasons.join(", "))
                },
                "level2_recommended": false,
            }),
        );
    }
    Ok(json!({
        "catalogue": {
            "named": named,
            "newest": newest,
            "named_installed": cats.named.is_some(),
        },
        "runtimes": runtimes,
        "services": services,
        "proposals": proposals,
    }))
}

/// The changes `dependencies.set` takes.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Changes {
    /// `php` / `node` → version.
    pub runtimes: BTreeMap<String, String>,
    /// Service name → version.
    pub services: BTreeMap<String, String>,
    /// `php` / `node` / a service's name → `patch`, `minor` or `manual`.
    pub update_policy: BTreeMap<String, String>,
    pub catalogue_version: Option<String>,
}

impl Changes {
    /// From the operation's input.
    pub fn from_input(input: &Map<String, Value>) -> Self {
        let map = |k: &str| -> BTreeMap<String, String> {
            input
                .get(k)
                .and_then(Value::as_object)
                .map(|o| {
                    o.iter()
                        .filter_map(|(k, v)| Some((k.clone(), v.as_str()?.to_owned())))
                        .collect()
                })
                .unwrap_or_default()
        };
        Self {
            runtimes: map("runtimes"),
            services: map("services"),
            update_policy: map("update_policy"),
            catalogue_version: input
                .get("catalogue_version")
                .and_then(Value::as_str)
                .map(str::to_owned),
        }
    }
}

/// Applies `changes` to `dependencies`, checked against the head catalogue; returns the new
/// content and whether `catalogue_version` had to move to the head.
fn apply(
    dependencies: &Value,
    changes: &Changes,
    cats: &Catalogues,
    installed: &dyn Fn(&str) -> bool,
) -> Result<(Value, bool), RpcError> {
    let mut deps = dependencies.clone();
    let mut need_head = false;
    let mut check_line = |id: &str, label: &str, version: &str, constraint: Option<&str>| {
        let file = file(&cats.head, id)
            .ok_or_else(|| invalid(format!("The catalogue has no {label}.")))?;
        let line = Catalogue::line_of(file, version);
        let entry = Catalogue::version(file, &line).ok_or_else(|| {
            invalid(format!(
                "{label} {version} isn't in catalogue {}.",
                cats.head.version
            ))
        })?;
        if !allows(file, entry, constraint) {
            return Err(invalid(format!(
                "{label} {line} doesn't satisfy the app's constraint {}.",
                constraint.unwrap_or_default()
            )));
        }
        let in_named = cats
            .named
            .as_ref()
            .and_then(|n| file_of(n, id))
            .and_then(|f| Catalogue::version(f, &line))
            .is_some();
        if !in_named {
            need_head = true;
        }
        Ok(line)
    };
    for (id, version) in &changes.runtimes {
        if deps["runtimes"][id]["selected"].as_str().is_none() {
            return Err(invalid(format!("The app doesn't use {id}.")));
        }
        let constraint = deps["runtimes"][id]["constraint"]
            .as_str()
            .map(str::to_owned);
        check_line(id, super::label(id), version, constraint.as_deref())?;
        deps["runtimes"][id]["selected"] = json!(version);
    }
    for (name, version) in &changes.services {
        let Some(service) = deps["services"]
            .as_array_mut()
            .and_then(|a| a.iter_mut().find(|s| s["name"] == name.as_str()))
        else {
            return Err(invalid(format!("The app has no service {name}.")));
        };
        let engine = service["engine"].as_str().unwrap_or("").to_owned();
        if engine == "sqlite" {
            return Err(invalid("SQLite has no versions to choose.".into()));
        }
        let line = check_line(&engine, super::label(&engine), version, None)?;
        service["version"] = json!(line);
    }
    for (key, policy) in &changes.update_policy {
        if !matches!(policy.as_str(), "patch" | "minor" | "manual") {
            return Err(invalid(format!("{policy:?} isn't an update policy.")));
        }
        if deps["runtimes"][key].is_object() {
            deps["runtimes"][key]["update_policy"] = json!(policy);
        } else if let Some(service) = deps["services"]
            .as_array_mut()
            .and_then(|a| a.iter_mut().find(|s| s["name"] == key.as_str()))
        {
            if policy == "minor" {
                return Err(invalid(
                    "Services follow patch updates or none (patch, manual).".into(),
                ));
            }
            service["update_policy"] = json!(policy);
        } else {
            return Err(invalid(format!("The app has no runtime or service {key}.")));
        }
    }
    if let Some(v) = &changes.catalogue_version {
        if !installed(v) {
            return Err(invalid(format!("Catalogue {v} isn't installed.")));
        }
        deps["catalogue_version"] = json!(v);
    }
    let moved = need_head && deps["catalogue_version"].as_str() != Some(cats.head.version.as_str());
    if moved {
        deps["catalogue_version"] = json!(cats.head.version);
    }
    Ok((deps, moved))
}

fn file_of<'a>(cat: &'a Catalogue, id: &str) -> Option<&'a Value> {
    file(cat, id)
}

/// `dependencies.set` for the project folder `dir` (see the module documentation): the
/// written file's path, whether it changed, and whether the catalogue moved to the head.
pub async fn set(db: &Database, dir: &Path, changes: &Changes) -> Result<Value, RpcError> {
    let (_, dependencies, _) = super::service::config(dir)?;
    let cats = catalogues(db, &dependencies).await?;
    let versions: Vec<String> = db
        .read(|c| {
            let mut stmt = c.prepare("SELECT version FROM catalogue_versions")?;
            stmt.query_map([], |r| r.get::<_, String>(0))?.collect()
        })
        .await
        .map_err(db_error)?;
    let (new, moved) = apply(&dependencies, changes, &cats, &|v| {
        versions.iter().any(|x| x == v)
    })?;
    let previous = std::fs::read(dir.join(PATH)).ok();
    let written = Registry::production()
        .write(PATH, previous.as_deref(), &new, Upgrade::Keep)
        .map_err(|e| match e {
            WriteError::Invalid(findings) => RpcError::veltrix(
                "VALIDATION_SCHEMA",
                format!(
                    "The new {PATH} wouldn't be valid: {}",
                    findings
                        .iter()
                        .map(|f| format!("{} {}", f.pointer, f.message))
                        .collect::<Vec<_>>()
                        .join("; ")
                ),
                json!({}),
            ),
            WriteError::NeedsUpgrade { message, .. } => {
                RpcError::veltrix("VALIDATION_SCHEMA", message, json!({}))
            }
        })?;
    if written.changed {
        crate::generate::write_in(dir, PATH, &written.bytes).map_err(|e| {
            RpcError::veltrix(
                "ENGINE_INTERNAL",
                format!("{PATH} couldn't be written: {e}"),
                json!({}),
            )
        })?;
    }
    Ok(json!({
        "path": PATH,
        "changed": written.changed,
        "catalogue_moved": moved,
        "catalogue_version": new["catalogue_version"],
    }))
}

#[cfg(test)]
mod tests;
