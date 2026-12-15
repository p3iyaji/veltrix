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
//!   audit): each writes its JSON to `reports/audit/` (E18-08), where the engine judges the
//!   findings against the environment's `vulnerabilities.block_at`; the stage itself never
//!   fails on advisories (spike S10).
//! - **tests:** `php artisan test` with a JUnit report and a throwaway `APP_KEY`. A confirmed
//!   MySQL, MariaDB or PostgreSQL database runs as a service container, reachable only from the
//!   stage, with a password the engine generates for the run and gives the stage as
//!   `DB_PASSWORD` (E18-05); the stage waits for it; SQLite uses an in-memory database.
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

/// An audit command that writes its JSON to `reports/audit/<name>.json` for the engine
/// (E18-08). It never fails the stage: findings are judged by the environment's policy, and a
/// missing or unreadable report counts as "not run".
fn audit_to_report(command: &str, name: &str) -> String {
    format!("mkdir -p reports/audit && {command} > reports/audit/{name}.json || true")
}

/// The `reports` of an audit stage.
fn audit_reports() -> Value {
    json!({"audit": ["reports/audit/*.json"]})
}

/// (install, the runner for a script, audit) for the frontend, §14.3. The audit prints JSON.
fn frontend_commands(pm: PackageManager) -> (&'static str, &'static str, &'static str) {
    match pm {
        PackageManager::Npm => ("npm ci", "npm run", "npm audit --omit=dev --json"),
        PackageManager::Pnpm => (
            "corepack pnpm install --frozen-lockfile",
            "corepack pnpm run",
            "corepack pnpm audit --prod --json",
        ),
        PackageManager::Yarn => (
            "corepack yarn install --frozen-lockfile",
            "corepack yarn run",
            "corepack yarn audit --groups dependencies --json",
        ),
        PackageManager::YarnBerry => (
            "corepack yarn install --immutable",
            "corepack yarn run",
            "corepack yarn npm audit --environment production --json",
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
            json!({"MYSQL_DATABASE": "testing"}),
            "mysql",
            3306,
            "root",
            "mysql",
        ),
        // Laravel's mysql driver works with MariaDB on every supported version.
        "mariadb" => (
            json!({"MARIADB_DATABASE": "testing"}),
            "mysql",
            3306,
            "root",
            "mysql",
        ),
        "postgresql" => (
            json!({"POSTGRES_DB": "testing"}),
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
    });
    let wait = format!(
        "for i in $(seq 1 60); do php -r \"new PDO('{dsn}:host=database;port={port};dbname=testing', '{user}', getenv('DB_PASSWORD'));\" 2>/dev/null && exit 0; sleep 2; done; echo 'The test database did not start.' >&2; exit 1"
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
        "commands": [audit_to_report("composer audit --no-interaction --format=json", "composer")],
        "artifacts": {"consumes": ["workspace"]},
        "reports": audit_reports(),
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
            "commands": [audit_to_report(audit, "frontend")],
            "artifacts": {"consumes": ["workspace"]},
            "reports": audit_reports(),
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

/// How a Node.js app is tested (§10.7).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NodeTest {
    /// A `package.json` script: `<pm> run <script>`.
    Script(String),
    /// Vitest, Jest or Mocha, run directly.
    Runner(String),
}

/// How a Node.js app is type-checked (§10.7).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Typecheck {
    Script(String),
    /// `tsc --noEmit`.
    Tsc,
}

/// What a Node.js app's pipeline is built from (E16-06).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NodePipelineInputs {
    pub node_major: u32,
    pub manager: PackageManager,
    /// `server`, `ssr` or `static`.
    pub app_type: String,
    pub build_script: Option<String>,
    /// `build.static_output`, for a static site.
    pub static_output: Option<String>,
    pub test: Option<NodeTest>,
    pub lint_script: Option<String>,
    pub typecheck: Option<Typecheck>,
    pub database: Option<TestDatabase>,
    pub main_branch: Option<String>,
}

/// How the package manager runs a dependency's binary, through Corepack for pnpm and Yarn.
fn node_exec(pm: PackageManager) -> &'static str {
    match pm {
        PackageManager::Npm => "npx --no-install",
        PackageManager::Pnpm => "corepack pnpm exec",
        PackageManager::Yarn | PackageManager::YarnBerry => "corepack yarn",
    }
}

/// The Node.js tests' database: the service container, `DATABASE_URL`, and a wait for it.
fn node_database(db: &TestDatabase) -> Result<(Option<Value>, Value, Option<String>), Error> {
    let (engine, v) = match db {
        TestDatabase::Sqlite => {
            return Ok((None, json!({"DATABASE_URL": "file:./test.db"}), None));
        }
        TestDatabase::Service { engine, version: v } => (engine.as_str(), v),
    };
    check(version(v), "database.version", "a version such as 8.4")?;
    let (service_env, url, port) = match engine {
        "mysql" => (
            json!({"MYSQL_DATABASE": "testing"}),
            "mysql://root@database:3306/testing",
            3306,
        ),
        "mariadb" => (
            json!({"MARIADB_DATABASE": "testing"}),
            "mysql://root@database:3306/testing",
            3306,
        ),
        "postgresql" => (
            json!({"POSTGRES_DB": "testing"}),
            "postgresql://postgres@database:5432/testing",
            5432,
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
    // The image has Node.js, not the database's client: wait until the port answers.
    let wait = format!(
        "for i in $(seq 1 60); do node -e \"require('net').connect({port}, 'database').on('connect', () => process.exit(0)).on('error', () => process.exit(1))\" && exit 0; sleep 2; done; echo 'The test database did not start.' >&2; exit 1"
    );
    Ok((Some(service), json!({"DATABASE_URL": url}), Some(wait)))
}

/// The proposed `pipeline.json` for a Node.js app (Discovery Spec §14.3; E16-06, owner decisions
/// 2026-12-10).
///
/// `install` (the frozen install, caching `node_modules`); `lint` when there's a lint script or
/// a type check; `audit` (the production audit, allowed to fail); `tests` when §10.7 found any,
/// with a throwaway database and `DATABASE_URL`; then `build`: `image_build` for servers and SSR
/// apps, `static_build` with its output for static sites; then staging, approval, production.
pub fn node_pipeline(i: &NodePipelineInputs) -> Result<Value, Error> {
    check(
        (1..=999).contains(&i.node_major),
        "node_major",
        "a Node.js major version",
    )?;
    check(
        ["server", "ssr", "static"].contains(&i.app_type.as_str()),
        "app_type",
        "server, ssr or static",
    )?;
    if let Some(b) = &i.main_branch {
        check(
            !b.is_empty() && b.len() <= 255 && !b.chars().any(char::is_whitespace),
            "main_branch",
            "a branch name",
        )?;
    }
    for (input, s) in [
        ("build_script", i.build_script.as_ref()),
        ("lint_script", i.lint_script.as_ref()),
        (
            "test",
            match &i.test {
                Some(NodeTest::Script(s)) => Some(s),
                _ => None,
            },
        ),
        (
            "typecheck",
            match &i.typecheck {
                Some(Typecheck::Script(s)) => Some(s),
                _ => None,
            },
        ),
    ] {
        if let Some(s) = s {
            check(
                super::laravel::script_ok(s),
                input,
                "a script name of letters, digits and ':_.-'",
            )?;
        }
    }
    if let Some(NodeTest::Runner(r)) = &i.test {
        check(
            ["vitest", "jest", "mocha"].contains(&r.as_str()),
            "test",
            "vitest, jest or mocha",
        )?;
    }
    let (install, run, audit) = frontend_commands(i.manager);
    let exec = node_exec(i.manager);

    let mut stages = vec![json!({
        "id": "install",
        "type": "dependency_install",
        "cache": ["node_modules"],
        "commands": [install],
        "artifacts": {"produces": ["workspace"]},
    })];
    let mut checks: Vec<&str> = Vec::new();

    let mut lint = Vec::new();
    if let Some(s) = &i.lint_script {
        lint.push(format!("{run} {s}"));
    }
    match &i.typecheck {
        Some(Typecheck::Script(s)) => lint.push(format!("{run} {s}")),
        Some(Typecheck::Tsc) => lint.push(format!("{exec} tsc --noEmit")),
        None => {}
    }
    if !lint.is_empty() {
        stages.push(json!({
            "id": "lint",
            "type": "static_analysis",
            "depends_on": ["install"],
            "commands": lint,
            "artifacts": {"consumes": ["workspace"]},
        }));
        checks.push("lint");
    }

    stages.push(json!({
        "id": "audit",
        "type": "vulnerability_audit",
        "depends_on": ["install"],
        "commands": [audit_to_report(audit, "node")],
        "artifacts": {"consumes": ["workspace"]},
        "reports": audit_reports(),
        "allow_failure": true,
    }));
    checks.push("audit");

    if let Some(test) = &i.test {
        let mut tests = json!({
            "id": "tests",
            "type": "test",
            "depends_on": ["install"],
            "artifacts": {"consumes": ["workspace"]},
        });
        let mut commands = Vec::new();
        if let Some(db) = &i.database {
            let (service, env, wait) = node_database(db)?;
            if let Some(s) = service {
                tests["services"] = json!([s]);
            }
            tests["env"] = env;
            commands.extend(wait);
        }
        commands.push(match test {
            NodeTest::Script(s) => format!("{run} {s}"),
            NodeTest::Runner(r) if r == "vitest" => format!("{exec} vitest run"),
            NodeTest::Runner(r) => format!("{exec} {r}"),
        });
        tests["commands"] = json!(commands);
        stages.push(tests);
        checks.push("tests");
    }

    let build_stage = if i.app_type == "static" {
        let output = i.static_output.clone().unwrap_or_else(|| "dist".into());
        check(
            !output.is_empty()
                && !output.starts_with('/')
                && !output.split('/').any(|p| p == "..")
                && output
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b"._-/".contains(&b)),
            "static_output",
            "a folder inside the project",
        )?;
        let script = i.build_script.clone().unwrap_or_else(|| "build".into());
        json!({
            "id": "build",
            "type": "static_build",
            "depends_on": checks,
            "commands": [format!("{run} {script}")],
            "output": output,
            "artifacts": {"consumes": ["workspace"]},
        })
    } else {
        json!({"id": "build", "type": "image_build", "depends_on": checks})
    };
    stages.push(build_stage);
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
        "name": "Node.js CI/CD",
        "triggers": [{"type": "manual"}],
        "defaults": {"image": format!("catalogue:node-{}", i.node_major), "timeout": "30m"},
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
