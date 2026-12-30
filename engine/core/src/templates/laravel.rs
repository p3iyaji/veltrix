//! The Laravel Dockerfile and `.dockerignore` (Catalogue Spec §17.1 and §17.4, with spike S10's
//! requirements; E15-04, owner decisions 2026-12-10).
//!
//! - **Stages:** `base` (FrankenPHP, the app's extensions through the pinned
//!   `install-php-extensions`, `php.ini-production` plus the upload limits); `vendor`
//!   (`composer install` from the lock on `base`, so platform checks are real, never `update`);
//!   `assets` when there's a frontend build (on `base` with Node.js copied in from the catalogue's
//!   Node.js image, since Vite plugins may run `php artisan`; owner decision 2026-12-27); then
//!   the runtime image.
//! - **Runtime:** a non-root user (UID 10001); only `storage/`, `bootstrap/cache/`, FrankenPHP's
//!   `/data` and `/config` and, for SQLite, [`SQLITE_DIR`] are writable; `SERVER_NAME=:8080`;
//!   `EXPOSE 8080`; a health check on the web health path; OCI labels.
//! - **Start:** the entrypoint `veltrix-start` runs `php artisan optimize`, then `exec`s the
//!   process's command, so web, workers, the scheduler and release tasks all start the same way.
//!   The default command serves `public/` with FrankenPHP in classic mode.
//! - **Upload limits** are inputs, PHP's defaults (2M and 8M) until the project setting arrives
//!   with the edge's body limit (owner decision 2026-12-10).

use std::collections::BTreeSet;

use serde::Serialize;

use super::{Error, File, Generated, Image, Var, Vars, render};

pub const TEMPLATE: &str = "laravel/dockerfile";
pub const VERSION: &str = "1.1.0";
const DOCKERFILE: &str = include_str!("../../../../packs/laravel/templates/dockerfile.tmpl");
const DOCKERIGNORE: &str = include_str!("../../../../packs/laravel/templates/dockerignore.tmpl");

/// Where the image keeps a SQLite database: the directory a named volume mounts, owned by the
/// app user so a new volume inherits that ownership (S10 §4.5). Outside `database/`, so the
/// volume doesn't hide the migrations.
pub const SQLITE_DIR: &str = "/app/database/data";

/// The Node.js package manager that builds the frontend (§10.1, E16-01).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum PackageManager {
    Npm,
    Pnpm,
    /// Yarn 1.
    Yarn,
    /// Yarn 2 and later.
    YarnBerry,
}

impl PackageManager {
    /// (manifests to copy before installing, install, the runner for a script), Discovery Spec
    /// §14.3.
    pub(crate) fn commands(self) -> (&'static str, &'static str, &'static str) {
        match self {
            PackageManager::Npm => ("package.json package-lock.json", "npm ci", "npm run"),
            PackageManager::Pnpm => (
                "package.json pnpm-lock.yaml",
                "pnpm install --frozen-lockfile",
                "pnpm run",
            ),
            PackageManager::Yarn => (
                "package.json yarn.lock",
                "yarn install --frozen-lockfile",
                "yarn run",
            ),
            // Berry's settings and release can live anywhere under .yarn/: copy everything.
            PackageManager::YarnBerry => (".", "yarn install --immutable", "yarn run"),
        }
    }

    /// Removes development dependencies after a build (E16-05).
    pub(crate) fn prune(self) -> &'static str {
        match self {
            PackageManager::Npm => "npm prune --omit=dev",
            PackageManager::Pnpm => "pnpm prune --prod",
            PackageManager::Yarn => {
                "yarn install --production --frozen-lockfile --ignore-scripts --prefer-offline"
            }
            PackageManager::YarnBerry => "yarn workspaces focus --all --production",
        }
    }

    /// Whether it runs through Corepack.
    pub(crate) fn corepack(self) -> bool {
        self != PackageManager::Npm
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Frontend {
    pub manager: PackageManager,
    /// `catalogue:node-<major>`.
    pub node: Image,
    /// The `package.json` script that builds the assets (`build.frontend.script`): `build`, or
    /// `production` for Laravel Mix.
    pub script: String,
}

/// A `package.json` script name that's safe on a command line.
pub(crate) fn script_ok(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 100
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b":_.-".contains(&b))
        && !s.starts_with('-')
}

/// Everything the template needs.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Inputs {
    /// The project's ID, for the image's label.
    pub project: String,
    /// `catalogue:frankenphp-1-php<v>`.
    pub runtime: Image,
    /// `catalogue:composer-2`.
    pub composer: Image,
    /// `catalogue:php-extension-installer-2`.
    pub installer: Image,
    /// From `php_extensions` (E15-02). `opcache` is always added.
    pub php_extensions: Vec<String>,
    pub frontend: Option<Frontend>,
    /// `processes.web.health_check.path`.
    pub health_path: String,
    pub upload_max_filesize: String,
    pub post_max_size: String,
    /// The database is SQLite on a volume ([`SQLITE_DIR`]).
    pub sqlite: bool,
    /// `public/storage` links to `storage/app/public` (`build.storage_link`).
    pub storage_link: bool,
}

impl Inputs {
    /// Inputs with the defaults: no frontend, `/up`, PHP's upload limits, no SQLite, no link.
    pub fn new(project: &str, runtime: Image, composer: Image, installer: Image) -> Inputs {
        Inputs {
            project: project.to_owned(),
            runtime,
            composer,
            installer,
            php_extensions: Vec::new(),
            frontend: None,
            health_path: "/up".into(),
            upload_max_filesize: "2M".into(),
            post_max_size: "8M".into(),
            sqlite: false,
            storage_link: false,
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

fn size_ok(s: &str) -> bool {
    let digits = s.strip_suffix(['K', 'M', 'G']).unwrap_or(s);
    (1..=6).contains(&digits.len())
        && digits.bytes().all(|b| b.is_ascii_digit())
        && !digits.starts_with('0')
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
    for (name, img) in [
        ("runtime", &i.runtime),
        ("composer", &i.composer),
        ("installer", &i.installer),
    ] {
        check(img.valid(), name, "an image pinned by digest")?;
    }
    if let Some(f) = &i.frontend {
        check(f.node.valid(), "frontend.node", "an image pinned by digest")?;
        check(
            script_ok(&f.script),
            "frontend.script",
            "a script name of letters, digits and ':_.-'",
        )?;
    }
    for e in &i.php_extensions {
        check(
            e.as_bytes().first().is_some_and(u8::is_ascii_lowercase)
                && e.len() <= 40
                && e.bytes()
                    .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_'),
            "php_extensions",
            "extension names: lowercase letters, digits and '_'",
        )?;
    }
    check(
        i.health_path.starts_with('/')
            && i.health_path.len() <= 200
            && i.health_path
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"/_.~-".contains(&b)),
        "health_path",
        "a path of letters, digits and '/_.~-'",
    )?;
    check(
        size_ok(&i.upload_max_filesize),
        "upload_max_filesize",
        "a size such as 2M",
    )?;
    check(
        size_ok(&i.post_max_size),
        "post_max_size",
        "a size such as 8M",
    )?;
    Ok(())
}

fn list(items: &[&str]) -> Var {
    Var::List(items.iter().map(|s| (*s).to_owned()).collect())
}

fn text(s: &str) -> Var {
    Var::Text(s.to_owned())
}

/// The Dockerfile and `.dockerignore` for `inputs`.
pub fn generate(inputs: &Inputs) -> Result<Generated, Error> {
    validate(inputs)?;
    let extensions: BTreeSet<&str> = inputs
        .php_extensions
        .iter()
        .map(String::as_str)
        .chain(["opcache"])
        .collect();
    // Laravel's own directories, created if the repository leaves them out; then the app user
    // owns all of storage/, not just these.
    let mut created = vec![
        "storage/app/public",
        "storage/framework/cache",
        "storage/framework/sessions",
        "storage/framework/views",
        "storage/logs",
        "bootstrap/cache",
        "/data/caddy",
        "/config/caddy",
    ];
    let mut owned = vec!["storage", "bootstrap/cache", "/data", "/config"];
    if inputs.sqlite {
        created.push(SQLITE_DIR);
        owned.push(SQLITE_DIR);
    }
    let (manifests, install, build) =
        inputs
            .frontend
            .as_ref()
            .map_or((String::new(), String::new(), String::new()), |f| {
                let (m, i, run) = f.manager.commands();
                (m.to_owned(), i.to_owned(), format!("{run} {}", f.script))
            });
    let vars: Vars = [
        ("template", text(TEMPLATE)),
        ("version", text(VERSION)),
        ("project", text(&inputs.project)),
        ("runtime_image", text(&inputs.runtime.reference)),
        ("installer_image", text(&inputs.installer.reference)),
        ("composer_image", text(&inputs.composer.reference)),
        (
            "php_extensions",
            Var::List(extensions.iter().map(|s| (*s).to_owned()).collect()),
        ),
        ("upload_max_filesize", text(&inputs.upload_max_filesize)),
        ("post_max_size", text(&inputs.post_max_size)),
        ("frontend", Var::Flag(inputs.frontend.is_some())),
        (
            "node_image",
            text(inputs.frontend.as_ref().map_or("", |f| &f.node.reference)),
        ),
        (
            "corepack",
            Var::Flag(inputs.frontend.as_ref().is_some_and(|f| {
                matches!(
                    f.manager,
                    PackageManager::Pnpm | PackageManager::Yarn | PackageManager::YarnBerry
                )
            })),
        ),
        ("node_manifests", text(&manifests)),
        ("node_install", text(&install)),
        ("node_build", text(&build)),
        ("created", list(&created)),
        ("owned", list(&owned)),
        ("storage_link", Var::Flag(inputs.storage_link)),
        ("sqlite", Var::Flag(inputs.sqlite)),
        ("health_path", text(&inputs.health_path)),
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
