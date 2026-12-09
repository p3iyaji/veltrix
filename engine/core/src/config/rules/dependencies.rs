//! Dependency rules (Config Spec §6.3): D001 to D008, on `dependencies.json`.

use std::collections::BTreeSet;

use serde_json::Value;

use super::{Cx, DEPENDENCIES, items, normalise, tok};
use crate::versions::{composer, npm};

pub(super) fn check(cx: &mut Cx<'_>) {
    let Some(d) = cx.deps else { return };
    let runtimes = d["runtimes"].as_object().cloned().unwrap_or_default();

    for (id, r) in &runtimes {
        let at = format!("/runtimes/{}", tok(id));
        let Some(selected) = r["selected"].as_str() else {
            continue;
        };
        // D001: the selected version satisfies the app's constraint.
        if let Some(constraint) = r["constraint"].as_str() {
            match satisfies(id, selected, constraint) {
                Some(true) => {}
                Some(false) => {
                    cx.hit(
                        DEPENDENCIES,
                        format!("{at}/selected"),
                        "D001",
                        format!(
                            "{} {selected} doesn't satisfy the app's constraint `{constraint}`.",
                            label(id)
                        ),
                    );
                }
                None => {
                    cx.hit(
                        DEPENDENCIES,
                        format!("{at}/constraint"),
                        "D001",
                        format!("The {} constraint `{constraint}` can't be read.", label(id)),
                    );
                }
            }
        }
        // D008: the constraint still matches the manifest.
        if let (Some(repo), Some(constraint), Some(source)) = (
            cx.ctx.repo,
            r["constraint"].as_str(),
            r["constraint_source"].as_str(),
        ) && reads(id, source)
            && let Some(path) = normalise(&cx.root(), source)
        {
            let declared = repo.read(&path).and_then(|b| declared(id, source, &b));
            match declared {
                Some(now) if now == constraint.trim() => {}
                Some(now) => {
                    cx.hit(
                        DEPENDENCIES,
                        format!("{at}/constraint"),
                        "D008",
                        format!(
                            "`{source}` now declares {} `{now}`, not `{constraint}`.",
                            label(id)
                        ),
                    );
                }
                None => {
                    cx.hit(
                        DEPENDENCIES,
                        format!("{at}/constraint"),
                        "D008",
                        format!(
                            "`{source}` no longer declares a {} version (expected `{constraint}`).",
                            label(id)
                        ),
                    );
                }
            }
        }
        // D002, D003: the selection is in the named catalogue, and supported.
        if let Some(bundle) = cx.ctx.catalogue.and_then(|c| c.named.as_ref()) {
            let line = bundle.line_of(id, selected);
            match line.as_deref().and_then(|l| bundle.line(id, l)) {
                None => {
                    cx.hit(
                        DEPENDENCIES,
                        format!("{at}/selected"),
                        "D002",
                        format!(
                            "{} {selected} isn't in catalogue {}.",
                            label(id),
                            bundle.version
                        ),
                    );
                }
                Some(entry) => {
                    let latest = entry["latest_patch"].as_str();
                    if selected.split('.').count() >= 3
                        && latest.is_some_and(|l| composer::version_compare(selected, l).is_gt())
                    {
                        cx.hit(
                            DEPENDENCIES,
                            format!("{at}/selected"),
                            "D002",
                            format!(
                                "{} {selected} isn't in catalogue {}: its newest patch is {}.",
                                label(id),
                                bundle.version,
                                latest.unwrap_or_default()
                            ),
                        );
                    }
                    let eol = entry["eol"].as_str().unwrap_or_default();
                    let today = cx.ctx.today.as_str();
                    if entry["status"] == "eol"
                        || (!eol.is_empty() && !today.is_empty() && eol < today)
                    {
                        cx.hit(
                            DEPENDENCIES,
                            format!("{at}/selected"),
                            "D003",
                            format!("{} {} reached end of life on {eol}: it no longer gets security fixes.", label(id), line.unwrap_or_default()),
                        );
                    }
                }
            }
        }
    }

    // D004: the catalogue version isn't newer than the newest this engine has.
    if let (Some(c), Some(v)) = (cx.ctx.catalogue, d["catalogue_version"].as_str())
        && numbers(v) > numbers(&c.newest)
    {
        cx.hit(
            DEPENDENCIES,
            "/catalogue_version",
            "D004",
            format!("This configuration uses catalogue {v}, newer than this computer's newest ({}). Update the catalogue.", c.newest),
        );
    }

    // D005: service names unique; at most one primary database.
    let mut names = BTreeSet::new();
    let mut primary = false;
    for (i, s) in items(d, "services").iter().enumerate() {
        if let Some(n) = s["name"].as_str()
            && !names.insert(n)
        {
            cx.hit(
                DEPENDENCIES,
                format!("/services/{i}/name"),
                "D005",
                format!("There is already a service named '{n}'."),
            );
        }
        if s["role"] == "primary_database" {
            if primary {
                cx.hit(
                    DEPENDENCIES,
                    format!("/services/{i}/role"),
                    "D005",
                    "Only one service can be the primary database.",
                );
            }
            primary = true;
        }
    }

    // D006: the app's language has a runtime.
    if let Some(lang) = cx.app("language")
        && !runtimes.contains_key(lang)
    {
        cx.hit(
            DEPENDENCIES,
            "/runtimes",
            "D006",
            format!(
                "This is a {} app, but `runtimes` has no `{lang}` entry.",
                label(lang)
            ),
        );
    }

    // D007: PHP extensions the catalogue knows.
    if let Some(bundle) = cx.ctx.catalogue.and_then(|c| c.named.as_ref()) {
        let mut known: BTreeSet<&str> = bundle
            .php_extensions
            .as_array()
            .map(|a| a.iter().filter_map(|e| e["name"].as_str()).collect())
            .unwrap_or_default();
        if let Some(line) = runtimes
            .get("php")
            .and_then(|r| r["selected"].as_str())
            .and_then(|s| bundle.line_of("php", s))
            && let Some(entry) = bundle.line("php", &line)
        {
            known.extend(
                items(entry, "bundled_extensions")
                    .iter()
                    .filter_map(Value::as_str),
            );
        }
        for (i, e) in items(d, "php_extensions").iter().enumerate() {
            if let Some(name) = e.as_str()
                && !known.contains(name)
            {
                cx.hit(
                    DEPENDENCIES,
                    format!("/php_extensions/{i}"),
                    "D007",
                    format!("Catalogue {} doesn't know the PHP extension `{name}`, so the generated image can't install it.", bundle.version),
                );
            }
        }
    }
}

/// The runtime's name for people.
fn label(id: &str) -> &str {
    match id {
        "php" => "PHP",
        "node" => "Node.js",
        other => other,
    }
}

/// `2026.11.1` as numbers, for ordering.
fn numbers(v: &str) -> Vec<u64> {
    v.split('.').map(|p| p.parse().unwrap_or(0)).collect()
}

/// Whether `selected` (an exact version, or a whole line such as `8.4` or `22`) satisfies
/// `constraint`; `None` if either can't be read. A line satisfies it if some version in it does.
pub(super) fn satisfies(id: &str, selected: &str, constraint: &str) -> Option<bool> {
    let whole_line = selected.split(['-', '+']).next()?.split('.').count() < 3;
    if id == "php" {
        let c = composer::parse(constraint).ok()?;
        if whole_line {
            let line = composer::parse(&format!("{selected}.*")).ok()?;
            Some(!line.to_set().intersect(&c.to_set()).is_empty())
        } else {
            Some(c.matches(&composer::normalize(selected).ok()?))
        }
    } else {
        let r = npm::parse(constraint).ok()?;
        if whole_line {
            Some(npm::intersects(
                &npm::parse(&format!("{selected}.x")).ok()?,
                &r,
            ))
        } else {
            Some(r.test(&npm::Version::parse(selected).ok()?))
        }
    }
}

/// Whether D008 can read a `source` of runtime `id`.
fn reads(id: &str, source: &str) -> bool {
    let name = source.rsplit('/').next().unwrap_or(source);
    matches!(
        (id, name),
        ("php", "composer.json") | ("node", "package.json" | ".nvmrc" | ".node-version")
    )
}

/// The constraint `source` (a manifest) declares for runtime `id`: `require.php` in
/// `composer.json`, `engines.node` in `package.json`, or the whole of `.nvmrc` or
/// `.node-version`.
fn declared(id: &str, source: &str, bytes: &[u8]) -> Option<String> {
    let name = source.rsplit('/').next().unwrap_or(source);
    let text = match (id, name) {
        ("php", "composer.json") => {
            let v: Value = serde_json::from_slice(bytes).ok()?;
            v["require"]["php"].as_str()?.to_owned()
        }
        ("node", "package.json") => {
            let v: Value = serde_json::from_slice(bytes).ok()?;
            v["engines"]["node"].as_str()?.to_owned()
        }
        ("node", ".nvmrc" | ".node-version") => std::str::from_utf8(bytes).ok()?.to_owned(),
        _ => return None,
    };
    let text = text.trim().to_owned();
    (!text.is_empty()).then_some(text)
}
