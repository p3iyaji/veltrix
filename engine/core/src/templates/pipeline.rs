//! The default Laravel pipeline (Discovery Spec §14.3; E15-06, owner decision 2026-12-10).
//!
//! `pipeline.json` is a configuration file, so it's built as JSON and checked against its
//! schema here; E17-03 writes it (canonically, through the config writer) once the user confirms.
//!
//! - **Triggers:** manual only. Git hooks and polling are opt-in (PRD FR-23).
//! - **install** (`dependency_install`, the PHP CLI image): `composer install`, caching `vendor`.
//! - **assets** (only with a frontend; the Node image): the package manager's frozen install and
//!   its build script on the same workspace, caching `node_modules`. The PHP image has no Node, so the
//!   frontend gets its own stage until derived PHP+Node job images exist (owner decision
//!   2026-12-10). pnpm and Yarn run through `corepack <pm>`, which needs no global install.
//! - **static-analysis** (only if a tool is detected): PHPStan (or Larastan), Psalm, `pint --test`.
//! - **audit** (`composer audit`) and **audit-frontend** (the package manager's production
//!   audit): allowed to fail, so advisories warn rather than block (spike S10).
//! - **tests:** `php artisan test` with a JUnit report and a throwaway `APP_KEY`. A confirmed
//!   MySQL, MariaDB or PostgreSQL database runs as a service container (no password, reachable
//!   only from the stage), and the stage waits for it; SQLite uses an in-memory database.
//! - **build** (`image_build`), **staging** (on the main branch, when known), **approval**,
//!   **production**.

use serde_json::{Value, json};

use super::Error;
use super::laravel::PackageManager;

/// The frontend build.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Frontend {
    pub manager: PackageManager,
    /// For `catalogue:node-<major>`.
    pub node_major: u32,
    /// The build script (`build.frontend.script`): `build`, or `production` for Laravel Mix.
    pub script: String,
}

/// The database the tests run against.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TestDatabase {
    /// A service container: the engine and its catalogue version (`catalogue:<engine>-<v>`).
    Service {
        engine: String,
        version: String,
    },
    Sqlite,
}

/// Detected static-analysis tools.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Tools {
    /// PHPStan or Larastan.
    pub phpstan: bool,
    pub psalm: bool,
    pub pint: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PipelineInputs {
    /// `<major>.<minor>`, for `catalogue:php-<v>-cli`.
    pub php: String,
    pub frontend: Option<Frontend>,
    pub tools: Tools,
    pub database: Option<TestDatabase>,
    /// Staging deploys only from this branch, when known.
    pub main_branch: Option<String>,
}

fn check(ok: bool, input: &'static str, reason: &'static str) -> Result<(), Error> {
    if ok {
        Ok(())
    } else {
        Err(Error::Input { input, reason })
    }
}

fn version(v: &str) -> bool {
    let parts: Vec<&str> = v.split('.').collect();
    (1..=2).contains(&parts.len())
        && parts
            .iter()
            .all(|p| !p.is_empty() && p.len() <= 4 && p.bytes().all(|b| b.is_ascii_digit()))
}

/// (install, the runner for a script, audit) for the frontend, §14.3.
fn frontend_commands(pm: PackageManager) -> (&'static str, &'static str, &'static str) {
    match pm {
        PackageManager::Npm => ("npm ci", "npm run", "npm audit --omit=dev"),
        PackageManager::Pnpm => (
            "corepack pnpm install --frozen-lockfile",
            "corepack pnpm run",
            "corepack pnpm audit --prod",
        ),
        PackageManager::Yarn => (
            "corepack yarn install --frozen-lockfile",
            "corepack yarn run",
            "corepack yarn audit --groups dependencies",
        ),
        PackageManager::YarnBerry => (
            "corepack yarn install --immutable",
            "corepack yarn run",
            "corepack yarn npm audit --environment production",
        ),
    }
}

/// The test database's service container, the stage's variables, and a command that waits for it.
fn database(db: &TestDatabase) -> Result<(Option<Value>, Value, Option<String>), Error> {
    let (engine, v) = match db {
        TestDatabase::Sqlite => {
            return Ok((
                None,
                json!({"DB_CONNECTION": "sqlite", "DB_DATABASE": ":memory:"}),
                None,
            ));
        }
        TestDatabase::Service { engine, version: v } => (engine.as_str(), v),
    };
    check(version(v), "database.version", "a version such as 8.4")?;
    let (service_env, connection, port, user, dsn) = match engine {
        "mysql" => (
            json!({"MYSQL_DATABASE": "testing", "MYSQL_ALLOW_EMPTY_PASSWORD": "yes"}),
            "mysql",
            3306,
            "root",
            "mysql",
        ),
        // Laravel's mysql driver works with MariaDB on every supported version.
        "mariadb" => (
            json!({"MARIADB_DATABASE": "testing", "MARIADB_ALLOW_EMPTY_ROOT_PASSWORD": "1"}),
            "mysql",
            3306,
            "root",
            "mysql",
        ),
        "postgresql" => (
            json!({"POSTGRES_DB": "testing", "POSTGRES_HOST_AUTH_METHOD": "trust"}),
            "pgsql",
            5432,
            "postgres",
            "pgsql",
        ),
        _ => {
            return Err(Error::Input {
                input: "database.engine",
                reason: "mysql, mariadb or postgresql",
            });
        }
    };
    let service = json!({
        "name": "database",
        "image": format!("catalogue:{engine}-{v}"),
        "env": service_env,
    });
    let env = json!({
        "DB_CONNECTION": connection,
        "DB_HOST": "database",
        "DB_PORT": port,
        "DB_DATABASE": "testing",
        "DB_USERNAME": user,
        "DB_PASSWORD": "",
    });
    let wait = format!(
        "for i in $(seq 1 60); do php -r \"new PDO('{dsn}:host=database;port={port};dbname=testing', '{user}', '');\" 2>/dev/null && exit 0; sleep 2; done; echo 'The test database did not start.' >&2; exit 1"
    );
    Ok((Some(service), env, Some(wait)))
}

/// The proposed `pipeline.json`.
pub fn laravel_pipeline(i: &PipelineInputs) -> Result<Value, Error> {
    check(
        version(&i.php) && i.php.contains('.'),
        "php",
        "a version such as 8.4",
    )?;
    if let Some(b) = &i.main_branch {
        check(
            !b.is_empty() && b.len() <= 255 && !b.chars().any(char::is_whitespace),
            "main_branch",
            "a branch name",
        )?;
    }
    let mut stages = vec![json!({
        "id": "install",
        "type": "dependency_install",
        "cache": ["vendor"],
        "commands": ["composer install --no-interaction --prefer-dist --no-progress"],
        "artifacts": {"produces": ["workspace"]},
    })];
    // The stage the checks start from: the last one that changes the workspace.
    let mut ready = "install";
    let mut checks: Vec<&str> = Vec::new();
    if let Some(f) = &i.frontend {
        check(
            (1..=999).contains(&f.node_major),
            "frontend.node_major",
            "a Node.js major version",
        )?;
        check(
            super::laravel::script_ok(&f.script),
            "frontend.script",
            "a script name of letters, digits and ':_.-'",
        )?;
        let (install, run, _) = frontend_commands(f.manager);
        let commands = [install.to_owned(), format!("{run} {}", f.script)];
        stages.push(json!({
            "id": "assets",
            "type": "dependency_install",
            "depends_on": ["install"],
            "image": format!("catalogue:node-{}", f.node_major),
            "cache": ["node_modules"],
            "commands": commands,
            "artifacts": {"consumes": ["workspace"], "produces": ["workspace"]},
        }));
        ready = "assets";
    }

    let mut analysis = Vec::new();
    if i.tools.phpstan {
        analysis.push("vendor/bin/phpstan analyse --no-progress");
    }
    if i.tools.psalm {
        analysis.push("vendor/bin/psalm --no-progress");
    }
    if i.tools.pint {
        analysis.push("vendor/bin/pint --test");
    }
    if !analysis.is_empty() {
        stages.push(json!({
            "id": "static-analysis",
            "type": "static_analysis",
            "depends_on": [ready],
            "commands": analysis,
            "artifacts": {"consumes": ["workspace"]},
        }));
        checks.push("static-analysis");
    }

    stages.push(json!({
        "id": "audit",
        "type": "vulnerability_audit",
        "depends_on": ["install"],
        "commands": ["composer audit --no-interaction"],
        "artifacts": {"consumes": ["workspace"]},
        "allow_failure": true,
    }));
    checks.push("audit");
    if let Some(f) = &i.frontend {
        let (_, _, audit) = frontend_commands(f.manager);
        stages.push(json!({
            "id": "audit-frontend",
            "type": "vulnerability_audit",
            "depends_on": ["assets"],
            "image": format!("catalogue:node-{}", f.node_major),
            "commands": [audit],
            "artifacts": {"consumes": ["workspace"]},
            "allow_failure": true,
        }));
        checks.push("audit-frontend");
    }

    let mut tests = json!({
        "id": "tests",
        "type": "test",
        "depends_on": [ready],
        "artifacts": {"consumes": ["workspace"]},
    });
    let mut commands = Vec::new();
    if let Some(db) = &i.database {
        let (service, env, wait) = database(db)?;
        if let Some(s) = service {
            tests["services"] = json!([s]);
        }
        tests["env"] = env;
        commands.extend(wait);
    }
    // A key for this run only: Laravel needs one, and none belongs in the file.
    commands.push(
        "APP_KEY=\"base64:$(head -c 32 /dev/urandom | base64)\" php artisan test --log-junit=reports/junit.xml"
            .to_owned(),
    );
    tests["commands"] = json!(commands);
    tests["reports"] = json!({"junit": ["reports/junit.xml"]});
    stages.push(tests);
    checks.push("tests");

    stages.push(json!({"id": "build", "type": "image_build", "depends_on": checks}));
    let mut staging = json!({
        "id": "staging",
        "type": "deployment",
        "depends_on": ["build"],
        "environment": "staging",
    });
    if let Some(b) = &i.main_branch {
        staging["when"] = json!({"branches": [b]});
    }
    stages.push(staging);
    stages.push(json!({
        "id": "approval",
        "type": "manual_approval",
        "depends_on": ["staging"],
        "approval": {"required": 1, "self_approval": "allowed_when_solo"},
    }));
    stages.push(json!({
        "id": "production",
        "type": "deployment",
        "depends_on": ["approval"],
        "environment": "production",
    }));

    let pipeline = json!({
        "schema_version": 1,
        "name": "Laravel CI/CD",
        "triggers": [{"type": "manual"}],
        "defaults": {"image": format!("catalogue:php-{}-cli", i.php), "timeout": "30m"},
        "stages": stages,
    });
    let findings = crate::config::schema::validate(".veltrix/pipeline.json", &pipeline);
    if !findings.is_empty() {
        return Err(Error::Template(format!("{findings:?}")));
    }
    Ok(pipeline)
}

#[cfg(test)]
mod tests;
