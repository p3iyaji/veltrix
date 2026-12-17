use std::path::PathBuf;

use serde_json::{Value, json};

use super::*;
use crate::test_support::TempDir;

fn bundle_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../schemas/catalogue/v1/examples/bundle")
}

fn catalogue() -> Catalogue {
    Catalogue::from_dir(&bundle_dir()).unwrap()
}

fn write(dir: &Path, rel: &str, contents: &str) {
    let path = dir.join(rel);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, contents).unwrap();
}

const COMPOSER_JSON: &str = r#"{
    "name": "acme/shop",
    "require": { "php": "^8.2", "laravel/framework": "^12.0", "ext-intl": "*" },
    "require-dev": { "phpunit/phpunit": "^11.0" }
}"#;

/// A `composer.lock` for `manifest`, with its real content-hash.
fn composer_lock(manifest: &str, packages: Value, dev: Value) -> String {
    json!({
        "content-hash": hash::content_hash(manifest.as_bytes()).unwrap(),
        "packages": packages,
        "packages-dev": dev,
    })
    .to_string()
}

fn good_packages() -> (Value, Value) {
    (
        json!([
            { "name": "laravel/framework", "version": "v12.3.0", "require": { "php": "^8.2", "ext-mbstring": "*" } },
            { "name": "symfony/console", "version": "v7.2.1", "require": { "php": ">=8.2" } },
        ]),
        json!([{ "name": "phpunit/phpunit", "version": "11.5.2", "require": { "php": ">=8.2", "ext-dom": "*" } }]),
    )
}

const PACKAGE_JSON: &str = r#"{
    "private": true,
    "engines": { "node": ">=20" },
    "devDependencies": { "vite": "^6.0.0", "laravel-vite-plugin": "^1.2.0" }
}"#;

const PACKAGE_LOCK: &str = r#"{
    "name": "shop", "lockfileVersion": 3,
    "packages": {
        "": { "devDependencies": { "vite": "^6.0.0", "laravel-vite-plugin": "^1.2.0" }, "engines": { "node": ">=20" } },
        "node_modules/vite": { "version": "6.2.4", "dev": true, "engines": { "node": "^18.0.0 || ^20.0.0 || >=22.0.0" } },
        "node_modules/laravel-vite-plugin": { "version": "1.2.0", "dev": true, "engines": { "node": "^18.0.0 || ^20.0.0 || >=22.0.0" } }
    }
}"#;

fn deps(php: &str, node: Option<&str>, services: Value, extensions: Value) -> Value {
    let mut runtimes = json!({ "php": { "selected": php } });
    if let Some(n) = node {
        runtimes["node"] = json!({ "selected": n });
    }
    json!({
        "schema_version": 1,
        "catalogue_version": "2026.12.1",
        "runtimes": runtimes,
        "php_extensions": extensions,
        "services": services,
    })
}

fn laravel_app(dir: &Path) {
    let (packages, dev) = good_packages();
    write(dir, "composer.json", COMPOSER_JSON);
    write(
        dir,
        "composer.lock",
        &composer_lock(COMPOSER_JSON, packages, dev),
    );
    write(dir, "package.json", PACKAGE_JSON);
    write(dir, "package-lock.json", PACKAGE_LOCK);
}

fn mysql_redis() -> Value {
    json!([
        { "name": "mysql", "engine": "mysql", "version": "8.4", "role": "primary_database" },
        { "name": "redis", "engine": "redis", "version": "7.4", "role": "queue" }
    ])
}

struct Run {
    deps: Value,
    catalogue: Catalogue,
    targets: Targets,
    previous: Vec<Previous>,
    production: bool,
    today: String,
    framework: Option<String>,
    app_type: Option<String>,
}

impl Run {
    fn new(deps: Value) -> Self {
        Self {
            deps,
            catalogue: catalogue(),
            targets: Targets::from_server_arches(&[]),
            previous: Vec::new(),
            production: false,
            today: "2026-12-17".into(),
            framework: None,
            app_type: None,
        }
    }

    fn at(&self, dir: &Path) -> Report {
        self.member(dir, dir)
    }

    fn member(&self, top: &Path, root: &Path) -> Report {
        level1(&Inputs {
            top,
            root,
            dependencies: &self.deps,
            catalogue: &self.catalogue,
            targets: &self.targets,
            previous: &self.previous,
            production: self.production,
            today: &self.today,
            framework: self.framework.as_deref(),
            app_type: self.app_type.as_deref(),
        })
    }
}

fn status(r: &Report, id: &str) -> Vec<Status> {
    r.checks(id).map(|c| c.status).collect()
}

fn message(r: &Report, id: &str) -> String {
    r.checks(id)
        .map(|c| c.message.clone())
        .collect::<Vec<_>>()
        .join(" | ")
}

/// A healthy Laravel app passes everything; only the upgrade check has nothing to compare.
#[test]
fn a_healthy_app_passes() {
    let t = TempDir::new("compat-ok");
    laravel_app(t.path());
    let run = Run::new(deps(
        "8.4",
        Some("24"),
        mysql_redis(),
        json!(["pdo_mysql", "redis", "intl"]),
    ));
    let r = run.at(t.path());
    let not_passed: Vec<String> = r
        .checks
        .iter()
        .filter(|c| c.status != Status::Passed)
        .map(|c| format!("{} {:?} {}", c.id, c.status, c.message))
        .collect();
    assert_eq!(
        not_passed,
        [
            "L1-013 NotRun There's no earlier service version to compare with (nothing deployed or committed yet)."
        ],
        "{:#?}",
        r.checks
    );
    for id in [
        "L1-001", "L1-002", "L1-004", "L1-005", "L1-006", "L1-007", "L1-009", "L1-011",
    ] {
        assert!(r.checks(id).next().is_some(), "{id} ran");
    }
    assert_eq!(r.targets["php"], "8.4");
    assert_eq!(r.targets["node"], "24");
    assert_eq!(r.targets["mysql"], "8.4");
    assert_eq!(r.summary.failed, 0);
    assert_eq!(r.summary.not_run, 1);
    // Redis 7.4's licence note (L1-106, info) is the only known issue.
    let known: Vec<&str> = r
        .checks
        .iter()
        .filter(|c| c.id.as_str() >= "L1-100")
        .map(|c| c.id.as_str())
        .collect();
    assert_eq!(known, ["L1-106"]);
    assert!(
        message(&r, "L1-011").contains("assumed"),
        "{}",
        message(&r, "L1-011")
    );
    let json = r.json();
    assert_eq!(json["level"], 1);
    assert_eq!(json["catalogue_version"], "2026.12.1");
    assert_eq!(
        json["checks"][0]["explanation_id"]
            .as_str()
            .unwrap()
            .split('.')
            .next(),
        Some("compat")
    );
}

#[test]
fn php_constraints_and_the_lock_are_checked() {
    let t = TempDir::new("compat-php");
    let manifest = r#"{
        "require": { "php": "^8.5", "laravel/framework": "^12.0", "acme/missing": "^1.0", "ext-nope": "*" },
        "config": { "platform": { "php": "8.2.15" } }
    }"#;
    write(t.path(), "composer.json", manifest);
    let lock = json!({
        "content-hash": "00000000000000000000000000000000",
        "packages": [
            { "name": "laravel/framework", "version": "v11.9.0", "require": { "php": "^8.2" } },
            { "name": "old/lib", "version": "1.0.0", "require": { "php": ">=7.4 <8.4" } },
        ],
        "packages-dev": [{ "name": "old/dev", "version": "2.0.0", "require": { "php": "<8.3" } }],
    });
    write(t.path(), "composer.lock", &lock.to_string());
    let run = Run::new(deps(
        "8.4",
        None,
        json!([{ "name": "db", "engine": "postgresql", "version": "17" }]),
        json!([]),
    ));
    let r = run.at(t.path());

    assert_eq!(status(&r, "L1-001"), [Status::Failed]);
    assert!(message(&r, "L1-001").contains("^8.5"));

    assert_eq!(status(&r, "L1-002"), [Status::Failed]);
    let m = message(&r, "L1-002");
    assert!(m.contains("old/lib 1.0.0 requires PHP >=7.4 <8.4"), "{m}");
    assert!(
        m.contains("old/dev 2.0.0 requires PHP <8.3 (development)"),
        "{m}"
    );
    assert!(!m.contains("laravel/framework"), "{m}");

    assert_eq!(status(&r, "L1-004"), [Status::Failed]);
    let m = message(&r, "L1-004");
    assert!(m.contains("content-hash"), "{m}");
    assert!(m.contains("doesn't lock acme/missing"), "{m}");
    assert!(
        m.contains("laravel/framework v11.9.0 (composer.json wants ^12.0)"),
        "{m}"
    );

    assert_eq!(status(&r, "L1-005"), [Status::Failed]);
    assert!(message(&r, "L1-005").contains("nope (not in the catalogue)"));

    // PostgreSQL implies pdo_pgsql.
    let implied: Vec<&Check> = r.checks("L1-006").collect();
    assert_eq!(implied.len(), 1);
    assert_eq!(implied[0].status, Status::Warning);
    assert_eq!(implied[0].fix.as_ref().unwrap()["kind"], "add_extension");
    assert_eq!(implied[0].fix.as_ref().unwrap()["extension"], "pdo_pgsql");

    assert_eq!(status(&r, "L1-012"), [Status::Warning]);
    assert!(message(&r, "L1-012").contains("PHP 8.2"));
}

#[test]
fn a_missing_composer_lock_warns() {
    let t = TempDir::new("compat-nolock");
    write(t.path(), "composer.json", COMPOSER_JSON);
    let r = Run::new(deps("8.4", None, json!([]), json!([]))).at(t.path());
    assert_eq!(status(&r, "L1-003"), [Status::Warning]);
    assert!(r.checks("L1-002").next().is_none());
    assert!(r.checks("L1-004").next().is_none());
    // No services: nothing to compare.
    assert!(r.checks("L1-013").next().is_none());
}

#[test]
fn extensions_follow_the_selected_php() {
    let t = TempDir::new("compat-ext");
    let manifest =
        r#"{ "require": { "php": "^8.3", "ext-imagick": "*", "ext-gd": "*", "ext-JSON": "*" } }"#;
    write(t.path(), "composer.json", manifest);
    write(
        t.path(),
        "composer.lock",
        &composer_lock(manifest, json!([]), json!([])),
    );
    let r = Run::new(deps("8.4", None, json!([]), json!(["bcmath"]))).at(t.path());
    // imagick is installable on 8.4 (php >=8.1 <8.5); json is built in; gd isn't known.
    assert_eq!(status(&r, "L1-005"), [Status::Failed]);
    let m = message(&r, "L1-005");
    assert!(
        m.contains("gd (not in the catalogue)") && !m.contains("imagick") && !m.contains("json"),
        "{m}"
    );

    // With PHP 8.5 (a catalogue that has it), imagick isn't installable.
    let mut cat = catalogue();
    let php = cat.runtimes.get_mut("php").unwrap();
    let mut line = php["versions"][1].clone();
    line["version"] = json!("8.5");
    line["latest_patch"] = json!("8.5.0");
    php["versions"].as_array_mut().unwrap().push(line);
    let mut run = Run::new(deps("8.5", None, json!([]), json!([])));
    run.catalogue = cat;
    let r = run.at(t.path());
    assert!(
        message(&r, "L1-005").contains("imagick (not for PHP 8.5)"),
        "{}",
        message(&r, "L1-005")
    );
}

#[test]
fn runtime_and_service_lifecycles() {
    let t = TempDir::new("compat-life");
    let manifest = r#"{ "require": { "php": "^8.3" } }"#;
    write(t.path(), "composer.json", manifest);
    write(
        t.path(),
        "composer.lock",
        &composer_lock(manifest, json!([]), json!([])),
    );

    // PHP 8.3 is security-only until 2027-12-31.
    let mut run = Run::new(deps(
        "8.3",
        None,
        json!([{ "name": "db", "engine": "mysql", "version": "8.0" }]),
        json!(["pdo_mysql"]),
    ));
    let r = run.at(t.path());
    assert_eq!(status(&r, "L1-007"), [Status::Passed]);
    assert_eq!(status(&r, "L1-008"), [Status::Passed]);
    assert_eq!(
        status(&r, "L1-009"),
        [Status::Failed],
        "MySQL 8.0 is end of life"
    );
    run.today = "2027-08-01".into();
    let r = run.at(t.path());
    assert_eq!(status(&r, "L1-008"), [Status::Warning]);
    assert!(
        message(&r, "L1-008").contains("152 days"),
        "{}",
        message(&r, "L1-008")
    );

    // An end-of-life runtime: a warning, failed for production.
    let mut cat = catalogue();
    cat.runtimes.get_mut("php").unwrap()["versions"][0]["status"] = json!("eol");
    run.catalogue = cat;
    assert_eq!(status(&run.at(t.path()), "L1-007"), [Status::Warning]);
    run.production = true;
    assert_eq!(status(&run.at(t.path()), "L1-007"), [Status::Failed]);

    // Innovation services warn for production only; unknown versions fail.
    let mut cat = catalogue();
    cat.services.get_mut("postgresql").unwrap()["versions"][1]["status"] = json!("innovation");
    let mut run = Run::new(deps(
        "8.4",
        None,
        json!([
            { "name": "db", "engine": "postgresql", "version": "17" },
            { "name": "cache", "engine": "redis", "version": "9.9" }
        ]),
        json!(["pdo_pgsql"]),
    ));
    run.catalogue = cat;
    assert_eq!(
        status(&run.at(t.path()), "L1-009"),
        [Status::Passed, Status::Failed]
    );
    run.production = true;
    assert_eq!(
        status(&run.at(t.path()), "L1-009"),
        [Status::Warning, Status::Failed]
    );

    // A selected line the catalogue doesn't have.
    let r = Run::new(deps("7.4", None, json!([]), json!([]))).at(t.path());
    assert_eq!(status(&r, "L1-001"), [Status::Failed]);
    assert!(message(&r, "L1-001").contains("PHP 7.4 isn't in catalogue 2026.12.1"));
    assert!(r.checks("L1-005").next().is_none());
}

#[test]
fn service_upgrades_compare_with_the_earlier_version() {
    let t = TempDir::new("compat-upgrade");
    let mut run = Run::new(deps(
        "8.4",
        None,
        json!([
            { "name": "mysql", "engine": "mysql", "version": "8.4" },
            { "name": "db2", "engine": "postgresql", "version": "17" },
            { "name": "cache", "engine": "redis", "version": "7.4" },
            { "name": "other", "engine": "mariadb", "version": "11.4" }
        ]),
        json!(["pdo_mysql", "pdo_pgsql", "redis"]),
    ));
    let prev = |name: &str, engine: &str, version: &str| Previous {
        name: name.into(),
        engine: engine.into(),
        version: version.into(),
        from: "production's active release".into(),
    };
    run.previous = vec![
        prev("mysql", "mysql", "8.0"),
        prev("db2", "postgresql", "16"),
        prev("cache", "redis", "7.4"),
        prev("other", "mysql", "8.4"),
    ];
    let r = run.at(t.path());
    assert_eq!(
        status(&r, "L1-013"),
        [
            Status::Warning,
            Status::Failed,
            Status::Passed,
            Status::Failed
        ]
    );
    let m = message(&r, "L1-013");
    assert!(m.contains("supported in-place upgrade"), "{m}");
    assert!(m.contains("export and import"), "{m}");
    assert!(m.contains("production's active release"), "{m}");
}

#[test]
fn images_must_exist_for_the_targets() {
    let t = TempDir::new("compat-images");
    let mut run = Run::new(deps(
        "8.4",
        Some("24"),
        mysql_redis(),
        json!(["pdo_mysql", "redis"]),
    ));
    run.targets = Targets::from_server_arches(&["x86_64", "arm64"]);
    let r = run.at(t.path());
    assert_eq!(status(&r, "L1-011"), [Status::Passed]);
    assert!(!message(&r, "L1-011").contains("assumed"));

    let mut cat = catalogue();
    cat.images["catalogue:frankenphp-1-php8.4"]["platforms"]
        .as_object_mut()
        .unwrap()
        .remove("linux/arm64");
    cat.images
        .as_object_mut()
        .unwrap()
        .remove("catalogue:redis-7.4");
    run.catalogue = cat;
    let r = run.at(t.path());
    assert_eq!(status(&r, "L1-011"), [Status::Failed]);
    let m = message(&r, "L1-011");
    assert!(
        m.contains("catalogue:frankenphp-1-php8.4 (the PHP web image) has no linux/arm64"),
        "{m}"
    );
    assert!(
        m.contains("catalogue:redis-7.4 (service redis) isn't in the catalogue's images"),
        "{m}"
    );
}

#[test]
fn targets_come_from_server_architectures() {
    assert_eq!(
        Targets::from_server_arches(&[]),
        Targets {
            platforms: vec!["linux/amd64".into()],
            assumed: true
        }
    );
    assert_eq!(
        Targets::from_server_arches(&["arm64", "x86_64", "arm64"]),
        Targets {
            platforms: vec!["linux/amd64".into(), "linux/arm64".into()],
            assumed: false
        }
    );
}

fn node_deps(node: &str) -> Value {
    json!({ "runtimes": { "node": { "selected": node } }, "services": [] })
}

#[test]
fn node_constraints_and_npm_locks() {
    let t = TempDir::new("compat-npm");
    write(
        t.path(),
        "package.json",
        r#"{
        "engines": { "node": ">=24" },
        "packageManager": "npm@10.9.0",
        "dependencies": { "fastify": "^5.2.0", "pino": "^9.0.0", "left": "^1.0.0" }
    }"#,
    );
    write(
        t.path(),
        "package-lock.json",
        r#"{
        "lockfileVersion": 3,
        "packages": {
            "": { "dependencies": { "fastify": "^5.2.0", "pino": "^8.0.0" } },
            "node_modules/fastify": { "version": "5.1.0", "engines": { "node": ">=20" } },
            "node_modules/pino": { "version": "8.1.0" },
            "node_modules/old": { "version": "1.0.0", "engines": { "node": "<22" } },
            "node_modules/linked": { "link": true, "engines": { "node": "<1" } }
        }
    }"#,
    );
    let r = Run::new(node_deps("22")).at(t.path());
    assert_eq!(status(&r, "L1-001"), [Status::Failed]);
    assert_eq!(status(&r, "L1-002"), [Status::Failed]);
    let m = message(&r, "L1-002");
    assert!(
        m.contains("old 1.0.0 requires Node.js <22") && !m.contains("linked"),
        "{m}"
    );
    assert_eq!(
        status(&r, "L1-010"),
        [Status::Passed],
        "npm comes with Node.js"
    );
    assert_eq!(status(&r, "L1-004"), [Status::Failed]);
    let m = message(&r, "L1-004");
    assert!(m.contains("fastify 5.1.0 is outside ^5.2.0"), "{m}");
    assert!(
        m.contains("pino is locked for ^8.0.0, package.json wants ^9.0.0"),
        "{m}"
    );
    assert!(m.contains("left isn't locked for ^1.0.0"), "{m}");

    // Version 1 locks can't be checked.
    write(
        t.path(),
        "package-lock.json",
        r#"{ "lockfileVersion": 1, "dependencies": {} }"#,
    );
    let r = Run::new(node_deps("22")).at(t.path());
    assert_eq!(status(&r, "L1-004"), [Status::Unknown]);

    // No lock at all.
    std::fs::remove_file(t.path().join("package-lock.json")).unwrap();
    let r = Run::new(node_deps("22")).at(t.path());
    assert_eq!(status(&r, "L1-003"), [Status::Warning]);
}

#[test]
fn pnpm_locks_and_package_managers() {
    let t = TempDir::new("compat-pnpm");
    write(
        t.path(),
        "package.json",
        r#"{
        "packageManager": "pnpm@9.12.0+sha512.abc",
        "dependencies": { "next": "15.1.0", "react": "^19.0.0" }
    }"#,
    );
    write(
        t.path(),
        "pnpm-lock.yaml",
        "lockfileVersion: '9.0'\n\nimporters:\n\n  .:\n    dependencies:\n      next:\n        specifier: 15.1.0\n        version: 15.1.0(react@19.0.0)\n      react:\n        specifier: ^19.0.0\n        version: 19.0.0\n\npackages:\n\n  next@15.1.0:\n    resolution: {integrity: sha512-x}\n    engines: {node: ^18.18.0 || ^19.8.0 || >= 20.0.0}\n\n  '@scope/old@1.0.0':\n    resolution: {integrity: sha512-y}\n    engines: {node: '>=26'}\n\n  react@19.0.0:\n    resolution: {integrity: sha512-z}\n",
    );
    let r = Run::new(node_deps("24")).at(t.path());
    assert_eq!(
        status(&r, "L1-004"),
        [Status::Passed],
        "{}",
        message(&r, "L1-004")
    );
    assert_eq!(status(&r, "L1-002"), [Status::Failed]);
    assert!(message(&r, "L1-002").contains("@scope/old 1.0.0 requires Node.js >=26"));
    assert_eq!(status(&r, "L1-010"), [Status::Failed]);
    let pm = r.checks("L1-010").next().unwrap();
    assert!(
        pm.message
            .contains("pnpm 9.12.0 isn't in catalogue 2026.12.1 (it has 9.15.9, 10.20.0)"),
        "{}",
        pm.message
    );
    assert!(
        pm.fix.as_ref().unwrap()["text"]
            .as_str()
            .unwrap()
            .contains("pnpm@10.20.0")
    );

    write(
        t.path(),
        "package.json",
        r#"{ "packageManager": "pnpm@10.20.0", "dependencies": { "next": "15.2.0", "react": "^19.0.0" } }"#,
    );
    let r = Run::new(node_deps("24")).at(t.path());
    assert_eq!(status(&r, "L1-010"), [Status::Passed]);
    assert!(message(&r, "L1-004").contains("next is locked for 15.1.0, package.json wants 15.2.0"));
}

#[test]
fn yarn_locks_check_descriptors_only() {
    let t = TempDir::new("compat-yarn");
    write(
        t.path(),
        "package.json",
        r#"{ "dependencies": { "fastify": "^5.2.0", "@fastify/cors": "^10.0.0" } }"#,
    );
    write(
        t.path(),
        "yarn.lock",
        "# yarn lockfile v1\n\n\"@fastify/cors@^10.0.0\", \"@fastify/cors@^10.0.1\":\n  version \"10.0.2\"\n  resolved \"https://registry.example.org/x\"\n  dependencies:\n    version \"9\"\n\nfastify@^5.2.0:\n  version \"5.2.1\"\n",
    );
    let r = Run::new(node_deps("24")).at(t.path());
    assert_eq!(
        status(&r, "L1-004"),
        [Status::Passed],
        "{}",
        message(&r, "L1-004")
    );
    assert_eq!(status(&r, "L1-002"), [Status::Passed]);
    assert!(message(&r, "L1-002").contains("doesn't record"));

    // Yarn 2+.
    write(
        t.path(),
        "yarn.lock",
        "__metadata:\n  version: 8\n\n\"fastify@npm:^5.2.0\":\n  version: 5.2.1\n\n\"@fastify/cors@npm:^9.0.0\":\n  version: 9.0.1\n",
    );
    let r = Run::new(node_deps("24")).at(t.path());
    assert_eq!(status(&r, "L1-004"), [Status::Failed]);
    assert!(message(&r, "L1-004").contains("@fastify/cors isn't locked for ^10.0.0"));
}

/// A workspace member uses the lock at the repository's top, through its importer.
#[test]
fn workspace_members_use_the_top_lock() {
    let t = TempDir::new("compat-member");
    write(
        t.path(),
        "package.json",
        r#"{ "private": true, "workspaces": ["apps/*"] }"#,
    );
    write(
        t.path(),
        "apps/web/package.json",
        r#"{ "dependencies": { "astro": "^5.0.0" } }"#,
    );
    write(
        t.path(),
        "pnpm-lock.yaml",
        "lockfileVersion: '9.0'\nimporters:\n  .: {}\n  apps/web:\n    dependencies:\n      astro:\n        specifier: ^5.0.0\n        version: 5.1.0\n",
    );
    let r = Run::new(node_deps("24")).member(t.path(), &t.path().join("apps/web"));
    assert_eq!(
        status(&r, "L1-004"),
        [Status::Passed],
        "{}",
        message(&r, "L1-004")
    );
    assert!(message(&r, "L1-004").contains("repository top"));
}

#[test]
fn dates_count_days() {
    assert_eq!(days("1970-01-01"), Some(0));
    assert_eq!(days("2000-03-01"), Some(11_017));
    assert_eq!(
        days("2027-12-31").unwrap() - days("2027-08-01").unwrap(),
        152
    );
    assert_eq!(days("2026-13-01"), None);
    assert_eq!(days("nope"), None);
}

/// The golden fixtures' real lock files check quickly (the 2-second budget, with room).
#[test]
fn golden_fixtures_check_within_budget() {
    let fixtures = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../fixtures");
    let cat = catalogue();
    let mut ran = 0;
    for entry in std::fs::read_dir(&fixtures).unwrap() {
        let dir = entry.unwrap().path();
        let php = dir.join("composer.json").exists();
        let node = dir.join("package.json").exists();
        if !php && !node {
            continue;
        }
        let mut run = Run::new(json!({
            "runtimes": if php { json!({ "php": { "selected": "8.4" }, "node": { "selected": "24" } }) } else { json!({ "node": { "selected": "24" } }) },
            "services": [],
        }));
        run.catalogue = cat.clone();
        let started = std::time::Instant::now();
        let r = run.at(&dir);
        let took = started.elapsed();
        assert!(took.as_millis() < 1000, "{}: {took:?}", dir.display());
        assert!(!r.checks.is_empty(), "{}", dir.display());
        ran += 1;
    }
    assert!(ran >= 10, "{ran} fixtures");
}

// ---- Known-issue rules (L1-1xx; E19-02) ----

fn prev(name: &str, engine: &str, version: &str) -> Previous {
    Previous {
        name: name.into(),
        engine: engine.into(),
        version: version.into(),
        from: "production's active release".into(),
    }
}

/// A Laravel app locked at `framework`, on `php`.
fn laravel_at(dir: &Path, framework: &str) {
    let manifest = r#"{ "require": { "php": ">=8.1", "laravel/framework": "*" } }"#;
    write(dir, "composer.json", manifest);
    write(
        dir,
        "composer.lock",
        &composer_lock(
            manifest,
            json!([{ "name": "laravel/framework", "version": framework, "require": { "php": ">=8.1" } }]),
            json!([]),
        ),
    );
}

fn laravel_run(php: &str) -> Run {
    let mut run = Run::new(deps(php, None, json!([]), json!([])));
    run.framework = Some("laravel".into());
    run.app_type = Some("server".into());
    run
}

#[test]
fn l1_101_mysql_84_native_password() {
    let t = TempDir::new("rule-101");
    let services = json!([
        { "name": "main", "engine": "mysql", "version": "8.4" },
        { "name": "legacy", "engine": "mysql", "version": "8.4" }
    ]);
    // Neither an upgrade nor the plugin in .env.example: nothing.
    let mut run = Run::new(deps("8.4", None, services.clone(), json!(["pdo_mysql"])));
    assert!(status(&run.at(t.path()), "L1-101").is_empty());

    // Upgraded from 8.0: the service upgraded is named.
    run.previous = vec![
        prev("main", "mysql", "8.4"),
        prev("legacy", "mysql", "8.0.36"),
    ];
    let r = run.at(t.path());
    assert_eq!(status(&r, "L1-101"), [Status::Warning]);
    let c = r.checks("L1-101").next().unwrap();
    assert_eq!(c.explanation_id, "compat.mysql84.native_password");
    assert_eq!(c.evidence["service"]["name"], "legacy");
    assert_eq!(c.evidence["service"]["from"]["version"], "8.0.36");
    assert_eq!(c.evidence["severity"], "warning");
    assert!(
        c.evidence["links"][0]
            .as_str()
            .unwrap()
            .starts_with("https://dev.mysql.com/")
    );

    // An upgrade from 8.4 isn't one from 8.0.
    run.previous = vec![prev("legacy", "mysql", "8.4")];
    assert!(status(&run.at(t.path()), "L1-101").is_empty());

    // The plugin named in .env.example, with this value only.
    run.previous.clear();
    write(
        t.path(),
        ".env.example",
        "DB_HOST=127.0.0.1\nDB_AUTH_PLUGIN=\"mysql_native_password\" # old users\n",
    );
    assert_eq!(status(&run.at(t.path()), "L1-101"), [Status::Warning]);
    write(
        t.path(),
        ".env.example",
        "DB_AUTH_PLUGIN=caching_sha2_password\n",
    );
    assert!(status(&run.at(t.path()), "L1-101").is_empty());

    // MySQL 8.0 itself: not this rule.
    let run = Run::new(deps(
        "8.4",
        None,
        json!([{ "name": "main", "engine": "mysql", "version": "8.0" }]),
        json!([]),
    ));
    write(
        t.path(),
        ".env.example",
        "DB_AUTH_PLUGIN=mysql_native_password\n",
    );
    assert!(status(&run.at(t.path()), "L1-101").is_empty());
}

#[test]
fn l1_102_and_l1_104_laravel_php_pairs() {
    let t = TempDir::new("rule-104");
    // Laravel 10 on PHP 8.4: L1-102 fails.
    laravel_at(t.path(), "v10.48.25");
    let r = laravel_run("8.4").at(t.path());
    assert_eq!(status(&r, "L1-102"), [Status::Failed]);
    assert!(status(&r, "L1-104").is_empty());
    assert!(message(&r, "L1-102").contains("Laravel 10 supports PHP 8.1 to 8.3"));
    // Laravel 10 on 8.3: neither.
    let r = laravel_run("8.3").at(t.path());
    assert!(status(&r, "L1-102").is_empty() && status(&r, "L1-104").is_empty());

    // Laravel 9 on 8.3: L1-104 fails.
    laravel_at(t.path(), "v9.52.16");
    let r = laravel_run("8.3").at(t.path());
    assert_eq!(status(&r, "L1-104"), [Status::Failed]);
    assert!(status(&r, "L1-102").is_empty());
    // Laravel 12: neither.
    laravel_at(t.path(), "v12.3.0");
    let r = laravel_run("8.4").at(t.path());
    assert!(status(&r, "L1-102").is_empty() && status(&r, "L1-104").is_empty());

    // The framework's version unknown (no lock), or the framework unknown: nothing raised.
    std::fs::remove_file(t.path().join("composer.lock")).unwrap();
    assert!(status(&laravel_run("8.4").at(t.path()), "L1-102").is_empty());
    laravel_at(t.path(), "v10.48.25");
    let mut run = laravel_run("8.4");
    run.framework = None;
    assert!(status(&run.at(t.path()), "L1-102").is_empty());
    // Another framework.
    run.framework = Some("php-generic".into());
    assert!(status(&run.at(t.path()), "L1-102").is_empty());
}

#[test]
fn l1_103_postgresql_15_public_schema() {
    let t = TempDir::new("rule-103");
    let mut run = Run::new(deps(
        "8.4",
        None,
        json!([{ "name": "db", "engine": "postgresql", "version": "16" }]),
        json!(["pdo_pgsql"]),
    ));
    assert!(status(&run.at(t.path()), "L1-103").is_empty());
    run.previous = vec![prev("db", "postgresql", "14")];
    let r = run.at(t.path());
    // info: passed, with the note.
    assert_eq!(status(&r, "L1-103"), [Status::Passed]);
    let c = r.checks("L1-103").next().unwrap();
    assert_eq!(c.evidence["severity"], "info");
    assert!(c.message.contains("CREATE on schema public"));
    run.previous = vec![prev("db", "postgresql", "16")];
    assert!(status(&run.at(t.path()), "L1-103").is_empty());
}

#[test]
fn l1_105_node_sass_on_node_21_and_later() {
    let t = TempDir::new("rule-105");
    write(
        t.path(),
        "package.json",
        r#"{ "dependencies": { "sass-loader": "^8.0.0" } }"#,
    );
    // node-sass installed below another package.
    write(
        t.path(),
        "package-lock.json",
        r#"{ "lockfileVersion": 3, "packages": {
            "": { "dependencies": { "sass-loader": "^8.0.0" } },
            "node_modules/sass-loader": { "version": "8.0.2" },
            "node_modules/sass-loader/node_modules/node-sass": { "version": "9.0.0" }
        } }"#,
    );
    let r = Run::new(node_deps("24")).at(t.path());
    assert_eq!(status(&r, "L1-105"), [Status::Failed]);
    assert!(
        r.checks("L1-105")
            .next()
            .unwrap()
            .evidence
            .get("service")
            .is_none()
    );
    // A Node.js line the catalogue lacks: its version is unknown, nothing raised.
    assert!(status(&Run::new(node_deps("20")).at(t.path()), "L1-105").is_empty());

    // Without node-sass: nothing.
    write(
        t.path(),
        "package-lock.json",
        r#"{ "lockfileVersion": 3, "packages": {
            "": { "dependencies": { "sass-loader": "^8.0.0" } },
            "node_modules/sass-loader": { "version": "8.0.2" },
            "node_modules/sass": { "version": "1.83.0" }
        } }"#,
    );
    assert!(status(&Run::new(node_deps("24")).at(t.path()), "L1-105").is_empty());

    // pnpm and Yarn locks list every package too.
    std::fs::remove_file(t.path().join("package-lock.json")).unwrap();
    write(
        t.path(),
        "pnpm-lock.yaml",
        "lockfileVersion: '9.0'\n\nimporters:\n\n  .:\n    dependencies:\n      sass-loader:\n        specifier: ^8.0.0\n        version: 8.0.2(node-sass@9.0.0)\n\npackages:\n\n  sass-loader@8.0.2:\n    resolution: {integrity: sha512-a}\n\n  node-sass@9.0.0:\n    resolution: {integrity: sha512-b}\n",
    );
    assert_eq!(
        status(&Run::new(node_deps("22")).at(t.path()), "L1-105"),
        [Status::Failed]
    );
    std::fs::remove_file(t.path().join("pnpm-lock.yaml")).unwrap();
    write(
        t.path(),
        "yarn.lock",
        "# yarn lockfile v1\n\nsass-loader@^8.0.0:\n  version \"8.0.2\"\n\nnode-sass@^9.0.0:\n  version \"9.0.0\"\n",
    );
    assert_eq!(
        status(&Run::new(node_deps("24")).at(t.path()), "L1-105"),
        [Status::Failed]
    );
    // No lock: whether node-sass is installed is unknown.
    std::fs::remove_file(t.path().join("yarn.lock")).unwrap();
    assert!(status(&Run::new(node_deps("24")).at(t.path()), "L1-105").is_empty());
}

#[test]
fn l1_106_redis_licence() {
    let t = TempDir::new("rule-106");
    let r = Run::new(deps(
        "8.4",
        None,
        mysql_redis(),
        json!(["pdo_mysql", "redis"]),
    ))
    .at(t.path());
    assert_eq!(status(&r, "L1-106"), [Status::Passed]);
    let c = r.checks("L1-106").next().unwrap();
    assert_eq!(c.evidence["severity"], "info");
    assert_eq!(c.evidence["service"]["name"], "redis");
    assert_eq!(c.explanation_id, "compat.redis74.licence");
    let r = Run::new(deps(
        "8.4",
        None,
        json!([{ "name": "mysql", "engine": "mysql", "version": "8.4" }]),
        json!(["pdo_mysql"]),
    ))
    .at(t.path());
    assert!(status(&r, "L1-106").is_empty());
}

/// The rule engine's own logic, with rules made up for it.
#[test]
fn rule_logic_is_three_valued() {
    let t = TempDir::new("rule-logic");
    laravel_at(t.path(), "v12.3.0");
    write(
        t.path(),
        ".env.example",
        "export QUEUE_CONNECTION=redis\n# SESSION_DRIVER=file\n",
    );
    let rule = |id: &str, when: Value| json!({ "id": id, "title": "t", "when": when, "severity": "warning", "message": id, "explanation_id": "compat.test.rule" });
    let mut run = laravel_run("8.4");
    run.deps["php_extensions"] = json!(["intl"]);
    run.catalogue.known_issues = vec![
        rule("L1-901", json!({ "app_type": "server" })),
        rule("L1-902", json!({ "app_type": "static" })),
        rule("L1-903", json!({ "php_extension": { "name": "intl" } })),
        rule("L1-904", json!({ "php_extension": { "name": "imagick" } })),
        rule(
            "L1-905",
            json!({ "env_example": { "name": "QUEUE_CONNECTION" } }),
        ),
        rule(
            "L1-906",
            json!({ "env_example": { "name": "SESSION_DRIVER" } }),
        ),
        rule("L1-907", json!({ "not": { "runtime": { "id": "node" } } })),
        rule(
            "L1-908",
            json!({ "package": { "ecosystem": "composer", "name": "Laravel/Framework", "version": "^12.0" } }),
        ),
        rule(
            "L1-909",
            json!({ "package": { "ecosystem": "npm", "name": "vite" } }),
        ),
        // Unknown facts and malformed conditions never fire, not even negated.
        rule("L1-910", json!({ "not": { "weather": "rain" } })),
        rule(
            "L1-911",
            json!({ "any": [{ "runtime": { "id": "php", "version": "not a constraint" } }] }),
        ),
        rule("L1-912", json!({ "not": { "upgrade_from": "8.0" } })),
        json!({ "id": "L1-913", "title": "t", "when": { "app_type": "server" }, "severity": "error", "message": "m", "explanation_id": "compat.test.rule", "retired": true }),
    ];
    let r = run.at(t.path());
    let fired: Vec<&str> = r
        .checks
        .iter()
        .filter(|c| c.id.starts_with("L1-9"))
        .map(|c| c.id.as_str())
        .collect();
    assert_eq!(
        fired,
        ["L1-901", "L1-903", "L1-905", "L1-907", "L1-908", "L1-912"]
    );

    // The app type unknown: not(app_type) stays unknown.
    run.app_type = None;
    run.catalogue.known_issues = vec![rule("L1-921", json!({ "not": { "app_type": "static" } }))];
    assert!(status(&run.at(t.path()), "L1-921").is_empty());
    run.app_type = Some("server".into());
    assert_eq!(status(&run.at(t.path()), "L1-921"), [Status::Warning]);

    // Extensions without a Composer lock: only the listed ones are known.
    std::fs::remove_file(t.path().join("composer.lock")).unwrap();
    run.catalogue.known_issues = vec![
        rule("L1-931", json!({ "php_extension": { "name": "intl" } })),
        rule(
            "L1-932",
            json!({ "not": { "php_extension": { "name": "gd" } } }),
        ),
    ];
    let r = run.at(t.path());
    assert_eq!(status(&r, "L1-931"), [Status::Warning]);
    assert!(status(&r, "L1-932").is_empty());
}
