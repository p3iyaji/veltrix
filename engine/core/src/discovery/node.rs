//! The Node.js package manager (Discovery Spec §10.1; E16-01, owner decision 2026-12-10).
//!
//! - **Evidence:** `package.json`'s `packageManager` (Corepack, `pnpm@9.12.0`), and the lock
//!   files: `package-lock.json` or `npm-shrinkwrap.json` (npm), `pnpm-lock.yaml` (pnpm),
//!   `yarn.lock` (Yarn: classic with the v1 header, Berry with `__metadata` or a `.yarnrc.yml`),
//!   `bun.lock` or `bun.lockb` (Bun, Release 2). An app in a sub-folder with none of its own uses
//!   the repository top's, like the lock-file parsers (E14-06); Corepack's field is read there
//!   too.
//! - **Decision:**
//!   - `packageManager` names the manager (high), with its version. If the lock files point
//!     elsewhere, it's asked, with their manager as a candidate (owner decision): a frozen
//!     install with the wrong manager fails.
//!   - Otherwise exactly one manager's lock file names it (high); several are a conflict to
//!     confirm.
//!   - No lock file: npm (low, confirmed), and `DISCOVERY_NO_LOCKFILE` because installs can't be
//!     frozen.
//!   - Bun gets `DISCOVERY_BUN_UNSUPPORTED`; with no other manager, nothing is proposed.
//! - **Framework and app type** ([`framework`], E16-02, owner decisions 2026-12-10): §10.3's
//!   ten rules in order over the `nodejs.framework` detector's `signal.node.*` facts; frameworks the
//!   MVP doesn't support (Remix, SvelteKit, Astro with server output) leave the framework empty
//!   to confirm, with `DISCOVERY_UNSUPPORTED`; so do Python, Java and Deno projects
//!   ([`unsupported_languages`]).
//! - **Fields:** `package_managers.node` (`npm`, `pnpm` or `yarn`, as `project.json` has it),
//!   `package_managers.node.version` (Corepack's), and `package_managers.node.yarn` (`classic`
//!   or `berry`), which the templates need and `project.json` doesn't hold.

use std::collections::BTreeMap;
use std::path::Path;

use serde_json::{Value, json};

use super::detectors::{Confidence, Fact};
use super::index::Index;
use super::parsers::read_plain;
use super::resolve::{Candidate, Field, Profile, Provenance, Source};

const DETECTOR: &str = "node.package_manager";

/// Lock files, in the order they're looked for, with their manager.
const LOCKS: &[(&str, &str)] = &[
    ("package-lock.json", "npm"),
    ("npm-shrinkwrap.json", "npm"),
    ("pnpm-lock.yaml", "pnpm"),
    ("yarn.lock", "yarn"),
    ("bun.lock", "bun"),
    ("bun.lockb", "bun"),
];

/// Where the project's files are read: its own index, or the repository top for an app in a
/// sub-folder.
struct Files<'a> {
    index: &'a Index,
    /// The repository top, and how to name its files from the project (`../../`).
    top: Option<(&'a Path, String)>,
}

impl Files<'_> {
    /// `name`'s bytes and the path to cite, from the project, else the top.
    fn read(&self, name: &str) -> Option<(Vec<u8>, String)> {
        if self.index.get(name).is_some() {
            return self.index.read(name).map(|b| (b, name.to_owned()));
        }
        None
    }

    fn top_read(&self, name: &str) -> Option<(Vec<u8>, String)> {
        let (top, up) = self.top.as_ref()?;
        let bytes = read_plain(top, name)?.ok()?;
        Some((bytes, format!("{up}{name}")))
    }

    fn exists_here(&self, name: &str) -> bool {
        self.index.get(name).is_some()
    }

    fn exists_top(&self, name: &str) -> bool {
        self.top
            .as_ref()
            .is_some_and(|(top, _)| top.join(name).symlink_metadata().is_ok_and(|m| m.is_file()))
    }
}

fn source(file: &str, pointer: Option<&str>) -> Source {
    Source {
        file: Some(file.to_owned()),
        pointer: pointer.map(str::to_owned),
        line: None,
        detector: DETECTOR.into(),
    }
}

fn new_field(
    value: Option<Value>,
    provenance: Provenance,
    confidence: Confidence,
    sources: Vec<Source>,
) -> Field {
    Field {
        value,
        provenance,
        confidence,
        sources,
        candidates: Vec::new(),
        requires_confirmation: false,
        reasons: Vec::new(),
    }
}

/// `packageManager`'s name and version: `pnpm@9.12.0+sha512.…` → (`pnpm`, `9.12.0`).
fn corepack(text: &str) -> Option<(String, Option<String>)> {
    let (name, rest) = match text.split_once('@') {
        Some((n, r)) => (n, Some(r)),
        None => (text, None),
    };
    let name = name.trim();
    if name.is_empty() || !name.bytes().all(|b| b.is_ascii_lowercase()) {
        return None;
    }
    let version = rest
        .map(|r| r.split('+').next().unwrap_or(r).trim().to_owned())
        .filter(|v| {
            !v.is_empty()
                && v.bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b".-".contains(&b))
        });
    Some((name.to_owned(), version))
}

/// Adds the package manager fields and warnings, for a project with a `package.json`.
pub fn propose(
    top: &Path,
    root: &str,
    index: &Index,
    previous: &BTreeMap<String, Value>,
    p: &mut Profile,
) {
    if index.get("package.json").is_none() {
        return;
    }
    let files = Files {
        index,
        top: (!root.is_empty()).then(|| (top, "../".repeat(root.split('/').count()))),
    };

    // Lock files: the project's own, else the top's.
    let mut found: Vec<(&str, String)> = LOCKS
        .iter()
        .filter(|(f, _)| files.exists_here(f))
        .map(|(f, m)| (*m, (*f).to_owned()))
        .collect();
    if found.is_empty() {
        found = LOCKS
            .iter()
            .filter(|(f, _)| files.exists_top(f))
            .map(|(f, m)| {
                (
                    *m,
                    format!("{}{f}", files.top.as_ref().map_or("", |t| t.1.as_str())),
                )
            })
            .collect();
    }
    let bun: Vec<String> = found
        .iter()
        .filter(|(m, _)| *m == "bun")
        .map(|(_, f)| f.clone())
        .collect();
    let locks: Vec<(&str, String)> = found.into_iter().filter(|(m, _)| *m != "bun").collect();
    let mut managers: Vec<&str> = locks.iter().map(|(m, _)| *m).collect();
    managers.dedup();
    if !bun.is_empty() {
        p.warnings.push((
            "DISCOVERY_BUN_UNSUPPORTED".into(),
            format!(
                "{} is Bun's: Bun arrives in Release 2, so it isn't used.",
                bun.join(", ")
            ),
        ));
    }

    // Corepack's field: the project's package.json, else the top's.
    let pm = files
        .read("package.json")
        .and_then(|(b, f)| {
            let v: Value = serde_json::from_slice(&b).ok()?;
            Some((v["packageManager"].as_str()?.to_owned(), f))
        })
        .or_else(|| {
            let (b, f) = files.top_read("package.json")?;
            let v: Value = serde_json::from_slice(&b).ok()?;
            Some((v["packageManager"].as_str()?.to_owned(), f))
        })
        .and_then(|(text, f)| corepack(&text).map(|c| (c, f)));

    let lock_sources = |m: &str| -> Vec<Source> {
        locks
            .iter()
            .filter(|(lm, _)| *lm == m)
            .map(|(_, f)| source(f, None))
            .collect()
    };
    let lock_provenance = Provenance::Lock;

    let mut field = match &pm {
        Some(((name, _), file)) if name == "bun" => {
            p.warnings.push((
                "DISCOVERY_BUN_UNSUPPORTED".into(),
                format!("{file} asks for Bun: Bun arrives in Release 2."),
            ));
            let mut f = new_field(
                None,
                Provenance::Manifest,
                Confidence::High,
                vec![source(file, Some("/packageManager"))],
            );
            f.confirm("Bun isn't supported yet: choose npm, pnpm or Yarn");
            f
        }
        Some(((name, _), file)) if ["npm", "pnpm", "yarn"].contains(&name.as_str()) => {
            let mut f = new_field(
                Some(json!(name)),
                Provenance::Manifest,
                Confidence::High,
                vec![source(file, Some("/packageManager"))],
            );
            let others: Vec<&&str> = managers.iter().filter(|m| **m != name.as_str()).collect();
            if !locks.is_empty() && !managers.contains(&name.as_str()) {
                for m in others {
                    f.candidates.push(Candidate {
                        value: json!(m),
                        provenance: lock_provenance,
                        confidence: Confidence::High,
                        sources: lock_sources(m),
                    });
                }
                f.confirm(format!(
                    "packageManager says {name}, but the lock file is {}'s",
                    managers.join(" and ")
                ));
            }
            f
        }
        _ => match managers.as_slice() {
            [] if bun.is_empty() => {
                let mut f = new_field(
                    Some(json!("npm")),
                    Provenance::Default,
                    Confidence::Low,
                    Vec::new(),
                );
                f.confirm("there's no lock file, so npm is assumed");
                f
            }
            [] => {
                let mut f = new_field(
                    None,
                    Provenance::Lock,
                    Confidence::High,
                    bun.iter().map(|b| source(b, None)).collect(),
                );
                f.confirm("Bun isn't supported yet: choose npm, pnpm or Yarn");
                f
            }
            [one] => new_field(
                Some(json!(one)),
                lock_provenance,
                Confidence::High,
                lock_sources(one),
            ),
            several => {
                let mut f = new_field(None, lock_provenance, Confidence::High, Vec::new());
                for m in several {
                    f.candidates.push(Candidate {
                        value: json!(m),
                        provenance: lock_provenance,
                        confidence: Confidence::High,
                        sources: lock_sources(m),
                    });
                }
                f.confirm(format!(
                    "lock files for {} were found",
                    several.join(" and ")
                ));
                f
            }
        },
    };
    if locks.is_empty() {
        p.warnings.push((
            "DISCOVERY_NO_LOCKFILE".into(),
            "There's no lock file, so installs can't be frozen: each build may get different dependency versions.".into(),
        ));
    }
    if let Some(v) = previous.get("package_managers.node") {
        field.value = Some(v.clone());
        field.provenance = Provenance::User;
        field.requires_confirmation = false;
        field.reasons.clear();
    }
    let chosen = field
        .value
        .as_ref()
        .and_then(Value::as_str)
        .map(str::to_owned);
    p.fields.insert("package_managers.node".into(), field);

    // Corepack's version, when it names the chosen manager.
    if let Some(((name, Some(version)), file)) = &pm
        && chosen.as_deref() == Some(name.as_str())
    {
        p.fields.insert(
            "package_managers.node.version".into(),
            new_field(
                Some(json!(version)),
                Provenance::Manifest,
                Confidence::High,
                vec![source(file, Some("/packageManager"))],
            ),
        );
    }

    // Yarn classic or Berry: the lock file's header, or a .yarnrc.yml.
    if chosen.as_deref() == Some("yarn") {
        let lock = files
            .read("yarn.lock")
            .or_else(|| files.top_read("yarn.lock"));
        let rc = files.exists_here(".yarnrc.yml") || files.exists_top(".yarnrc.yml");
        let flavour = match &lock {
            Some((b, _))
                if String::from_utf8_lossy(&b[..b.len().min(4096)]).contains("__metadata:") =>
            {
                Some("berry")
            }
            Some((b, _))
                if String::from_utf8_lossy(&b[..b.len().min(4096)])
                    .contains("# yarn lockfile v1") =>
            {
                Some("classic")
            }
            _ if rc => Some("berry"),
            _ => match &pm {
                Some(((_, Some(v)), _)) if v.starts_with('1') => Some("classic"),
                Some(((_, Some(_)), _)) => Some("berry"),
                _ => None,
            },
        };
        if let Some(fl) = flavour {
            let sources = lock
                .map(|(_, f)| vec![source(&f, None)])
                .unwrap_or_default();
            p.fields.insert(
                "package_managers.node.yarn".into(),
                new_field(Some(json!(fl)), Provenance::Lock, Confidence::High, sources),
            );
        }
    }
}

/// What §10.3's rules chose for a Node.js project (E16-02).
#[derive(Debug, Clone, PartialEq)]
pub struct Choice {
    /// `None` for an unsupported framework, with the reason to confirm.
    pub framework: Field,
    pub app_type: Field,
    /// A server app that also builds a Vite frontend: its build script.
    pub build_script: Option<Field>,
    pub warnings: Vec<(String, String)>,
}

/// The `signal.node.*` facts the `nodejs.framework` detector emits, by name.
pub type Signals<'a> = BTreeMap<&'a str, Vec<&'a Fact>>;

fn fact_source(f: &Fact) -> Source {
    Source {
        file: f.file.clone(),
        pointer: f.pointer.clone(),
        line: f.line,
        detector: f.detector.clone(),
    }
}

const SERVERS: &[(&str, &str)] = &[
    ("nestjs", "nestjs"),
    ("fastify", "fastify"),
    ("express", "express"),
    ("koa", "koa"),
];

fn unsupported(name: &str, closest: &str) -> (String, String) {
    (
        "DISCOVERY_UNSUPPORTED".into(),
        format!("{name} isn't supported in this version of VELTRIX.{closest}"),
    )
}

/// §10.3's ten rules, in order: the first that matches decides. `None` when nothing does.
pub fn framework(by_key: &Signals<'_>) -> Option<Choice> {
    let has = |k: &str| by_key.contains_key(format!("signal.node.{k}").as_str());
    let sources = |keys: &[&str]| -> Vec<Source> {
        keys.iter()
            .flat_map(|k| {
                by_key
                    .get(format!("signal.node.{k}").as_str())
                    .into_iter()
                    .flatten()
                    .map(|f| fact_source(f))
            })
            .collect()
    };
    let decided = |fw: Option<&str>,
                   ty: Option<&str>,
                   provenance: Provenance,
                   confidence: Confidence,
                   keys: &[&str]| {
        let s = sources(keys);
        (
            new_field(fw.map(|v| json!(v)), provenance, confidence, s.clone()),
            new_field(ty.map(|v| json!(v)), provenance, confidence, s),
        )
    };
    let mut warnings = Vec::new();
    let mut build_script = None;

    // Frameworks the MVP doesn't support come first: they often carry a server framework too.
    let (mut fw, mut ty) = if has("remix") {
        warnings.push(unsupported("Remix", ""));
        decided(
            None,
            None,
            Provenance::Manifest,
            Confidence::High,
            &["remix"],
        )
    } else if has("sveltekit") {
        warnings.push(unsupported(
            "SvelteKit",
            " Built with @sveltejs/adapter-static, it can be deployed as a static site.",
        ));
        decided(
            None,
            None,
            Provenance::Manifest,
            Confidence::High,
            &["sveltekit"],
        )
    } else if has("next") {
        // 1. Next.js: a static export, read from its config as text, is confirmed.
        if has("next.export") {
            let (f, mut t) = decided(
                Some("nextjs"),
                Some("static"),
                Provenance::Inferred,
                Confidence::Medium,
                &["next", "next.export"],
            );
            t.confirm("output: 'export' was read from next.config as text");
            (f, t)
        } else {
            decided(
                Some("nextjs"),
                Some("ssr"),
                Provenance::Manifest,
                Confidence::High,
                &["next"],
            )
        }
    } else if has("nuxt") {
        // 2. Nuxt: static when generated.
        if has("nuxt.generate_script") || (has("nuxt.ssr_false") && has("nuxt.generate_any")) {
            let (f, mut t) = decided(
                Some("nuxt"),
                Some("static"),
                Provenance::Inferred,
                Confidence::Medium,
                &["nuxt", "nuxt.generate_script", "nuxt.ssr_false"],
            );
            t.confirm("the static build was inferred from nuxt generate and the config");
            (f, t)
        } else {
            decided(
                Some("nuxt"),
                Some("ssr"),
                Provenance::Manifest,
                Confidence::High,
                &["nuxt"],
            )
        }
    } else if has("astro") {
        // 3. Astro: static only.
        if has("astro.ssr") {
            warnings.push(unsupported(
                "Astro with server output",
                " Astro's static output (output: 'static', no SSR adapter) can be deployed as a static site.",
            ));
            decided(
                None,
                None,
                Provenance::Manifest,
                Confidence::High,
                &["astro", "astro.ssr"],
            )
        } else {
            decided(
                Some("astro-static"),
                Some("static"),
                Provenance::Manifest,
                Confidence::High,
                &["astro"],
            )
        }
    } else if let Some((key, name)) = SERVERS.iter().find(|(k, _)| has(k)) {
        // 4–7. Server frameworks; with a Vite SPA as well, the server serves its build.
        if has("vite") && has("ui") {
            let (mut f, t) = decided(
                Some(name),
                Some("server"),
                Provenance::Manifest,
                Confidence::Medium,
                &[key, "vite", "ui"],
            );
            f.confirm("a Vite frontend is here too: the server is taken to serve its build");
            if has("build_script") {
                build_script = Some(new_field(
                    Some(json!("build")),
                    Provenance::Manifest,
                    Confidence::Medium,
                    sources(&["build_script"]),
                ));
            }
            (f, t)
        } else {
            decided(
                Some(name),
                Some("server"),
                Provenance::Manifest,
                Confidence::High,
                &[key],
            )
        }
    } else if has("vite") && has("ui") {
        // 8. A Vite SPA.
        decided(
            Some("vite-static"),
            Some("static"),
            Provenance::Manifest,
            Confidence::High,
            &["vite", "ui"],
        )
    } else if has("start_node") {
        // 9. A start script running node on a file.
        decided(
            Some("node-generic"),
            Some("server"),
            Provenance::Inferred,
            Confidence::Medium,
            &["start_node"],
        )
    } else if has("build_script") && has("index_html") {
        // 10. A build script and an index.html.
        let (mut f, t) = decided(
            Some("static-generic"),
            Some("static"),
            Provenance::Inferred,
            Confidence::Low,
            &["build_script", "index_html"],
        );
        f.confirm("only a build script and an index.html suggest a static site");
        (f, t)
    } else {
        return None;
    };
    if fw.value.is_none() {
        fw.confirm(
            "this framework isn't supported yet: choose a supported one, or use advanced mode",
        );
        ty.confirm("the app type follows the framework");
    }
    Some(Choice {
        framework: fw,
        app_type: ty,
        build_script,
        warnings,
    })
}

/// Projects in a language VELTRIX doesn't support yet (§13), when no language was found.
pub fn unsupported_languages(by_key: &Signals<'_>, node: bool) -> Vec<(String, String)> {
    let has = |k: &str| by_key.contains_key(format!("signal.unsupported.{k}").as_str());
    let mut out = Vec::new();
    if has("python") {
        out.push(unsupported("Python", " Python support arrives in Release 2; until then the project can use Git and custom pipeline stages."));
    }
    if has("java") {
        out.push(unsupported("Java", " Java support arrives in Release 2; until then the project can use Git and custom pipeline stages."));
    }
    if has("deno") && !node {
        out.push(unsupported("Deno", ""));
    }
    out
}

pub mod backend;
pub mod quality;
pub mod web;

#[cfg(test)]
mod tests;
