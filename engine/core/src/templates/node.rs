//! The Node.js Dockerfile and `.dockerignore` (Catalogue Spec §17.2–§17.4; E16-05, owner
//! decisions 2026-12-10).
//!
//! - **Stages:** `deps` (the frozen install from the lock file, through Corepack for pnpm and
//!   Yarn, with Python, make and g++ for native modules that must compile, 1.0.1); `build` (the source, the `build` script, then, when [`Inputs::prune`], the
//!   development dependencies removed); the runtime on the same pinned Node.js image.
//! - **Runtime:** `NODE_ENV=production`, `PORT`, the non-root `node` user with the code owned by
//!   root, `EXPOSE`, a health check through Node.js's `fetch`, OCI labels.
//!   - **Server apps** copy the built app and run `processes.web.command`.
//!   - **Next.js** copies its standalone server (`.next/standalone`, `.next/static`, `public/`)
//!     and runs `node server.js` on `HOSTNAME=0.0.0.0`; it needs `output: 'standalone'`, which
//!     discovery proposes (E16-03).
//!   - **Nuxt** copies `.output` and runs `node .output/server/index.mjs` on `HOST=0.0.0.0`.
//! - **Static sites** have no image: the pipeline's `static_build` makes the archive, and Caddy
//!   serves it (§17.3; its site template is E33-01's).
//! - **Development dependencies** are pruned unless a migration release task needs its CLI,
//!   which is often a development dependency (owner decision).
//! - **SQLite** lives in [`SQLITE_DIR`], owned by `node`, for a named volume.

use serde::Serialize;

use super::laravel::PackageManager;
use super::{Error, File, Generated, Image, Var, Vars, render};

pub const TEMPLATE: &str = "nodejs/dockerfile";
pub const VERSION: &str = "1.0.1";
const DOCKERFILE: &str = include_str!("../../../../packs/nodejs/templates/dockerfile.tmpl");
const DOCKERIGNORE: &str = include_str!("../../../../packs/nodejs/templates/dockerignore.tmpl");

/// Where a Node.js image keeps a SQLite database: the directory a named volume mounts.
pub const SQLITE_DIR: &str = "/app/data";

/// The kind of app the image runs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    /// Express, Fastify, NestJS, Koa or a generic Node.js server.
    Server,
    /// Next.js's standalone server.
    Nextjs,
    /// Nuxt's Nitro server.
    Nuxt,
}

/// Everything the template needs.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Inputs {
    pub project: String,
    pub kind: Kind,
    /// `catalogue:node-<major>`.
    pub node: Image,
    pub manager: PackageManager,
    /// The `package.json` build script, if the app builds (`build.script`).
    pub build_script: Option<String>,
    /// `processes.web.command`, for a server app (Next.js and Nuxt have their own).
    pub command: Vec<String>,
    pub port: u16,
    pub health_path: String,
    /// Remove development dependencies after the build.
    pub prune: bool,
    pub sqlite: bool,
}

impl Inputs {
    /// A server app on `port`, npm, no build, pruned, health on `/`.
    pub fn new(project: &str, kind: Kind, node: Image, port: u16) -> Inputs {
        Inputs {
            project: project.to_owned(),
            kind,
            node,
            manager: PackageManager::Npm,
            build_script: None,
            command: Vec::new(),
            port,
            health_path: "/".into(),
            prune: true,
            sqlite: false,
        }
    }
}

fn check(ok: bool, input: &'static str, reason: &'static str) -> Result<(), Error> {
    if ok {
        Ok(())
    } else {
        Err(Error::Input { input, reason })
    }
}

fn validate(i: &Inputs) -> Result<(), Error> {
    check(
        !i.project.is_empty()
            && i.project.len() <= 64
            && i.project
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b)),
        "project",
        "letters, digits, '.', '_' and '-' only",
    )?;
    check(i.node.valid(), "node", "an image pinned by digest")?;
    if let Some(s) = &i.build_script {
        check(
            super::laravel::script_ok(s),
            "build_script",
            "a script name of letters, digits and ':_.-'",
        )?;
    }
    if i.kind == Kind::Server {
        check(
            !i.command.is_empty()
                && i.command
                    .iter()
                    .all(|a| !a.is_empty() && a.len() <= 4096 && !a.chars().any(char::is_control)),
            "command",
            "the start command, without control characters",
        )?;
    }
    check(i.port >= 1, "port", "a port from 1 to 65535")?;
    check(
        i.health_path.starts_with('/')
            && i.health_path.len() <= 200
            && i.health_path
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"/_.~-".contains(&b)),
        "health_path",
        "a path of letters, digits and '/_.~-'",
    )?;
    Ok(())
}

fn text(s: &str) -> Var {
    Var::Text(s.to_owned())
}

/// The Dockerfile and `.dockerignore` for a Node.js server or SSR app.
pub fn generate(inputs: &Inputs) -> Result<Generated, Error> {
    validate(inputs)?;
    let (manifests, install, run) = inputs.manager.commands();
    let command: Vec<String> = match inputs.kind {
        Kind::Server => inputs.command.clone(),
        Kind::Nextjs => vec!["node".into(), "server.js".into()],
        Kind::Nuxt => vec!["node".into(), ".output/server/index.mjs".into()],
    };
    // Exec form, as JSON: nothing in it is interpreted by a shell.
    let command = serde_json::to_string(&command).map_err(|e| Error::Template(e.to_string()))?;
    let build = inputs
        .build_script
        .as_ref()
        .map(|s| format!("{run} {s}"))
        .unwrap_or_default();
    let vars: Vars = [
        ("template", text(TEMPLATE)),
        ("version", text(VERSION)),
        ("project", text(&inputs.project)),
        ("node_image", text(&inputs.node.reference)),
        ("corepack", Var::Flag(inputs.manager.corepack())),
        ("manifests", text(manifests)),
        ("install", text(install)),
        ("build", text(&build)),
        (
            "prune",
            text(if inputs.prune {
                inputs.manager.prune()
            } else {
                ""
            }),
        ),
        ("server", Var::Flag(inputs.kind == Kind::Server)),
        ("nextjs", Var::Flag(inputs.kind == Kind::Nextjs)),
        ("nuxt", Var::Flag(inputs.kind == Kind::Nuxt)),
        ("port", text(&inputs.port.to_string())),
        ("health_path", text(&inputs.health_path)),
        ("sqlite", Var::Flag(inputs.sqlite)),
        ("sqlite_dir", text(SQLITE_DIR)),
        ("command", text(&command)),
    ]
    .into_iter()
    .collect();
    let file = |path: &str, template: &str| -> Result<File, Error> {
        Ok(File {
            path: path.to_owned(),
            contents: render(template, &vars).map_err(Error::Template)?,
        })
    };
    Generated::new(
        TEMPLATE,
        VERSION,
        inputs,
        vec![
            file("Dockerfile", DOCKERFILE)?,
            file(".dockerignore", DOCKERIGNORE)?,
        ],
    )
}

#[cfg(test)]
mod tests;
