//! The Laravel pack (Discovery Spec §9.1; E15-01): every fact, with its source.

use std::collections::BTreeMap;
use std::path::Path;
use std::time::Instant;

use serde_json::{Value, json};

use super::detectors::{self, DETECTOR_TIME, Fact};
use super::index::{Limits, index};
use super::parsers::Parsers;
use super::run;
use crate::test_support::TempDir;

fn write(root: &Path, path: &str, text: &str) {
    let p = root.join(path);
    std::fs::create_dir_all(p.parent().unwrap()).unwrap();
    std::fs::write(p, text).unwrap();
}

fn facts(dir: &Path) -> Vec<Fact> {
    let i = index(dir, dir, &Limits::default()).unwrap();
    let ds = detectors::built_in().unwrap();
    let found = detectors::run(
        &i,
        &ds,
        &Parsers::for_project(dir.to_path_buf(), ""),
        DETECTOR_TIME,
    );
    assert!(found.notes.is_empty(), "{:?}", found.notes);
    found.facts
}

/// Each fact's values, with the file each came from.
fn by_key(facts: &[Fact]) -> BTreeMap<String, Vec<(Value, Option<String>)>> {
    let mut out: BTreeMap<String, Vec<(Value, Option<String>)>> = BTreeMap::new();
    for f in facts {
        out.entry(f.fact.clone())
            .or_default()
            .push((f.value.clone(), f.file.clone()));
    }
    out
}

/// A Laravel 12 app: Pest, Larastan, Pint, Psalm, Vite, SQLite, a database queue, Redis for
/// the cache, Octane installed, a scheduler in routes/console.php and the /up route.
fn modern(t: &TempDir) -> std::path::PathBuf {
    let r = t.path().join("modern");
    write(&r, "artisan", "#!/usr/bin/env php\n<?php\n");
    write(
        &r,
        "composer.json",
        r#"{
    "require": {
        "php": "^8.2",
        "ext-intl": "*",
        "laravel/framework": "^12.0",
        "laravel/octane": "^2.6",
        "predis/predis": "^2.0"
    },
    "require-dev": {
        "pestphp/pest": "^3.0",
        "phpunit/phpunit": "^11.0",
        "larastan/larastan": "^3.0",
        "laravel/pint": "^1.18",
        "vimeo/psalm": "^6.0"
    }
}
"#,
    );
    write(
        &r,
        "composer.lock",
        r#"{
    "packages": [
        { "name": "laravel/framework", "version": "v12.3.0", "require": { "php": "^8.2", "ext-mbstring": "*", "ext-openssl": "*" } },
        { "name": "laravel/octane", "version": "v2.6.1" }
    ],
    "packages-dev": [],
    "platform": { "php": "^8.2", "ext-intl": "*" },
    "platform-overrides": { "php": "8.2.0" }
}
"#,
    );
    write(
        &r,
        "package.json",
        r#"{ "private": true, "scripts": { "dev": "vite", "build": "vite build" } }"#,
    );
    write(&r, "vite.config.js", "export default {};\n");
    write(&r, "phpstan.neon", "includes: []\n");
    write(
        &r,
        ".env.example",
        "APP_NAME=Laravel\nDB_CONNECTION=sqlite\nQUEUE_CONNECTION=database\nCACHE_STORE=redis\nREDIS_HOST=127.0.0.1\n",
    );
    write(
        &r,
        "config/database.php",
        "<?php\n\nreturn [\n    'default' => env('DB_CONNECTION', 'sqlite'),\n];\n",
    );
    write(
        &r,
        "routes/console.php",
        "<?php\n\nuse Illuminate\\Support\\Facades\\Schedule;\n\nSchedule::command('inspire')->hourly();\n",
    );
    write(
        &r,
        "bootstrap/app.php",
        "<?php\n\nreturn Application::configure(basePath: dirname(__DIR__))\n    ->withRouting(\n        web: __DIR__.'/../routes/web.php',\n        health: '/up',\n    )\n    ->create();\n",
    );
    write(
        &r,
        "database/migrations/0001_01_01_000000_create_users_table.php",
        "<?php\n",
    );
    write(
        &r,
        "config/filesystems.php",
        "<?php\nreturn ['links' => [\n    public_path('storage') => storage_path('app/public'),\n]];\n",
    );
    r
}

#[test]
fn a_modern_laravel_app_gives_every_fact_with_its_source() {
    let t = TempDir::new("laravel-modern");
    let r = modern(&t);
    let f = by_key(&facts(&r));
    let one = |k: &str| -> (Value, Option<String>) {
        let v = f.get(k).unwrap_or_else(|| panic!("no {k}: {f:#?}"));
        assert_eq!(v.len(), 1, "{k}: {v:?}");
        v[0].clone()
    };
    let from = |file: &str| Some(file.to_owned());
    assert_eq!(one("framework"), (json!("laravel"), from("artisan")));
    assert_eq!(
        one("framework.version_locked"),
        (json!("12.3.0"), from("composer.lock"))
    );
    assert_eq!(
        one("framework.version_constraint"),
        (json!("^12.0"), from("composer.json"))
    );
    assert_eq!(
        one("package_managers.php"),
        (json!("composer"), from("composer.json"))
    );
    assert_eq!(
        one("php.extensions.required"),
        (json!(["intl"]), from("composer.json"))
    );
    assert_eq!(
        one("php.extensions.locked"),
        (
            json!(["intl", "mbstring", "openssl"]),
            from("composer.lock")
        )
    );
    // The database's driver, and phpredis (Laravel's default Redis client) for the Redis cache.
    assert_eq!(
        one("php.extensions.implied"),
        (json!(["pdo_sqlite"]), from(".env.example"))
    );
    assert_eq!(
        one("php.extensions.redis"),
        (json!(["redis"]), from(".env.example"))
    );
    assert_eq!(
        one("build.frontend.tool"),
        (json!("vite"), from("package.json"))
    );
    assert_eq!(
        one("build.frontend.script"),
        (json!("build"), from("package.json"))
    );
    assert_eq!(
        one("tests.framework").0,
        json!("pest"),
        "Pest wins over the PHPUnit it brings"
    );
    assert_eq!(one("tools.larastan").0, json!(true));
    assert_eq!(one("tools.psalm").0, json!(true));
    assert_eq!(one("tools.pint").0, json!(true));
    assert!(
        !f.contains_key("tools.phpstan"),
        "phpstan.neon alone isn't PHPStan"
    );
    // config/database.php's env() fallback only counts when .env.example doesn't say.
    assert_eq!(
        f["services.primary_database"],
        [(json!("sqlite"), from(".env.example"))]
    );
    assert_eq!(one("services.redis").0, json!(true));
    write(&r, ".env.example", "APP_NAME=Laravel\nCACHE_STORE=file\n");
    let without = by_key(&facts(&r));
    assert_eq!(
        without["services.primary_database"],
        [(json!("sqlite"), from("config/database.php"))]
    );
    assert!(
        !without.contains_key("php.extensions.implied")
            && !without.contains_key("php.extensions.redis"),
        "no database driver or Redis to imply"
    );
    assert_eq!(
        one("queue.connection"),
        (json!("database"), from(".env.example"))
    );
    assert_eq!(one("processes.workers.queue").0, json!(true));
    assert!(!f.contains_key("processes.workers.horizon"));
    assert_eq!(
        one("processes.scheduler"),
        (json!(true), from("routes/console.php"))
    );
    assert_eq!(
        one("web.health_path"),
        (json!("/up"), from("bootstrap/app.php"))
    );
    assert_eq!(one("runtime.octane").0, json!(true));
    assert_eq!(one("migrations.tool").0, json!("laravel"));
    assert_eq!(
        one("build.storage_link"),
        (json!(true), from("config/filesystems.php"))
    );
    // PHP: composer.json and composer.lock's platform; the override pins it.
    let php: Vec<(Value, Option<String>)> = f["runtime.php.constraint"].clone();
    assert_eq!(
        php,
        [
            (json!("^8.2"), from("composer.json")),
            (json!("^8.2"), from("composer.lock"))
        ]
    );
    assert_eq!(
        one("runtime.php.platform"),
        (json!("8.2.0"), from("composer.lock"))
    );
}

#[test]
fn a_laravel_10_app_reads_its_kernel_mix_and_horizon() {
    let t = TempDir::new("laravel-10");
    let r = t.path().join("ten");
    write(&r, "artisan", "<?php\n");
    write(
        &r,
        "composer.json",
        r#"{ "require": { "php": "^8.1", "laravel/framework": "^10.10", "laravel/horizon": "^5.21" },
      "require-dev": { "phpunit/phpunit": "^10.1", "phpstan/phpstan": "^1.10" } }"#,
    );
    write(&r, "phpstan.neon.dist", "parameters: {}\n");
    write(&r, "phpunit.xml", "<phpunit/>\n");
    write(
        &r,
        "package.json",
        r#"{ "scripts": { "production": "mix --production" } }"#,
    );
    write(
        &r,
        "webpack.mix.js",
        "mix.js('resources/js/app.js', 'public/js');\n",
    );
    write(
        &r,
        ".env.example",
        "DB_CONNECTION=mysql\nQUEUE_CONNECTION=redis\n",
    );
    write(
        &r,
        "app/Console/Kernel.php",
        "<?php\n\nclass Kernel extends ConsoleKernel\n{\n    protected function schedule(Schedule $schedule): void\n    {\n        $schedule->command('inspire')->hourly();\n    }\n}\n",
    );
    let f = by_key(&facts(&r));
    let v = |k: &str| f.get(k).map(|v| v[0].0.clone());
    assert_eq!(v("framework"), Some(json!("laravel")));
    assert_eq!(v("tests.framework"), Some(json!("phpunit")));
    assert_eq!(v("tools.phpstan"), Some(json!(true)));
    assert_eq!(v("build.frontend.tool"), Some(json!("mix")));
    assert_eq!(
        v("build.frontend.script"),
        Some(json!("production")),
        "Mix builds with its production script"
    );
    assert_eq!(v("processes.workers.horizon"), Some(json!(true)));
    assert_eq!(
        v("processes.workers.queue"),
        None,
        "Horizon runs the queue instead"
    );
    assert_eq!(v("processes.scheduler"), Some(json!(true)));
    assert_eq!(v("php.extensions.implied"), Some(json!(["pdo_mysql"])));
    assert_eq!(v("web.health_path"), None, "no /up before Laravel 11");
    assert_eq!(v("services.redis"), Some(json!(true)));

    // An empty schedule() isn't a scheduler; a sync queue isn't a worker.
    write(
        &r,
        "app/Console/Kernel.php",
        "<?php\nclass Kernel {\n    protected function schedule(Schedule $schedule): void\n    {\n        // $schedule->command('inspire')->hourly();\n    }\n}\n",
    );
    write(
        &r,
        ".env.example",
        "DB_CONNECTION=mysql\nQUEUE_CONNECTION=sync\n",
    );
    write(
        &r,
        "composer.json",
        r#"{ "require": { "laravel/framework": "^10.10" } }"#,
    );
    let f = by_key(&facts(&r));
    assert!(!f.contains_key("processes.scheduler"));
    assert!(!f.contains_key("processes.workers.queue"));
}

#[test]
fn only_a_laravel_app_gets_laravel_facts() {
    let t = TempDir::new("laravel-not");
    let r = t.path().join("not");
    // An artisan file, but no laravel/framework.
    write(&r, "artisan", "<?php\n");
    write(
        &r,
        "composer.json",
        r#"{ "require": { "php": "^8.3", "symfony/console": "^7.0" } }"#,
    );
    let f = by_key(&facts(&r));
    assert!(f.keys().all(|k| k.starts_with("runtime.")), "{f:#?}");
}

#[test]
fn discovery_resolves_a_laravel_app() {
    let t = TempDir::new("laravel-resolve");
    let r = modern(&t);
    let deadline = Instant::now() + run::RUN_TIME;
    let o = run::discover(
        &r,
        &r,
        &detectors::built_in().unwrap(),
        None,
        &BTreeMap::new(),
        deadline,
    )
    .unwrap();
    let v = run::result(
        "run",
        &run::Repository::default(),
        "0.1.0",
        &BTreeMap::new(),
        None,
        &o,
    );
    assert_eq!(
        v["summary"]["language"], "php",
        "Laravel makes package.json frontend tooling"
    );
    assert_eq!(v["summary"]["framework"], "laravel");
    assert_eq!(v["summary"]["framework_version"], "12.3.0");
    assert_eq!(v["summary"]["app_type"], "server");
    assert_eq!(v["fields"]["build.frontend_tooling"]["value"], "node");
    assert_eq!(
        v["fields"]["framework.version_locked"]["provenance"],
        "detected"
    );
    // The database comes from example files: medium, and it affects production, so it's asked.
    let confirm: Vec<&str> = v["requires_confirmation"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(Value::as_str)
        .collect();
    for k in [
        "services.primary_database",
        "processes.scheduler",
        "processes.workers",
    ] {
        assert!(confirm.contains(&k), "{k} in {confirm:?}");
    }
    assert!(v["warnings"].as_array().unwrap().iter().all(|w| {
        !w["message"]
            .as_str()
            .unwrap_or("")
            .contains("lock-file parser")
    }));
}

fn profile(dir: &Path) -> Value {
    let deadline = Instant::now() + run::RUN_TIME;
    let o = run::discover(
        dir,
        dir,
        &detectors::built_in().unwrap(),
        None,
        &BTreeMap::new(),
        deadline,
    )
    .unwrap();
    run::result(
        "run",
        &run::Repository::default(),
        "0.1.0",
        &BTreeMap::new(),
        None,
        &o,
    )
}

#[test]
fn a_modern_app_gets_processes_and_services_proposed() {
    let t = TempDir::new("laravel-propose");
    let r = modern(&t);
    write(
        &r,
        ".env.example",
        "DB_CONNECTION=pgsql\nQUEUE_CONNECTION=redis\nREDIS_QUEUE=emails,default\nREDIS_HOST=127.0.0.1\n",
    );
    let v = profile(&r);
    let f = &v["fields"];
    assert_eq!(
        f["processes.web"]["value"],
        json!({ "port": 8080, "health_check": { "path": "/up" } })
    );
    assert_eq!(f["processes.web"]["requires_confirmation"], false);
    assert_eq!(
        f["processes.workers"]["value"],
        json!([{ "name": "queue", "command": ["php", "artisan", "queue:work", "--queue=emails,default", "--tries=3", "--max-time=3600"], "count": 1, "queues": ["emails", "default"] }])
    );
    assert_eq!(f["processes.workers"]["requires_confirmation"], true);
    assert_eq!(
        f["processes.scheduler"]["value"],
        json!({ "mode": "process", "command": ["php", "artisan", "schedule:work"] })
    );
    assert_eq!(
        f["processes.scheduler"]["because"][0]["source"]["file"],
        "routes/console.php"
    );
    assert_eq!(
        f["processes.release_tasks"]["value"],
        json!([{ "name": "migrate", "command": ["php", "artisan", "migrate", "--force"], "touches_database": true }])
    );
    assert_eq!(
        f["processes.release_tasks"]["requires_confirmation"], true,
        "a database is configured"
    );
    assert_eq!(
        f["migrations"]["value"],
        json!({ "tool": "laravel", "release_task": "migrate", "paths": ["database/migrations"] })
    );
    // .env.example says pgsql; config/database.php's sqlite is only env()'s fallback, so it
    // doesn't compete. The database is still confirmed.
    assert_eq!(f["services.primary_database"]["value"], "pgsql");
    assert_eq!(
        f["services.primary_database"]["requires_confirmation"],
        true
    );
    assert_eq!(
        f["services"]["value"],
        json!([
            { "name": "postgres", "engine": "postgresql", "role": "primary_database", "managed": true },
            { "name": "redis", "engine": "redis", "role": "queue", "managed": true }
        ])
    );
    assert_eq!(
        f["php_extensions"]["value"],
        json!(["intl", "mbstring", "openssl", "pdo_pgsql", "redis"])
    );
    // The raw facts are replaced by the proposals.
    assert!(
        f.get("processes.workers.queue").is_none() && f.get("processes.workers.horizon").is_none()
    );
    // Octane is installed: said, with its code.
    let octane = v["warnings"]
        .as_array()
        .unwrap()
        .iter()
        .find(|w| w["code"] == "DISCOVERY_OCTANE_UNSUPPORTED")
        .unwrap();
    assert_eq!(octane["explanation_id"], "discovery.octane_unsupported");
    // optimize is never a release task.
    assert!(!v.to_string().contains("\"optimize\""));
}

#[test]
fn an_older_app_asks_about_its_health_check_and_runs_horizon() {
    let t = TempDir::new("laravel-older");
    let r = t.path().join("older");
    write(&r, "artisan", "<?php\n");
    write(
        &r,
        "composer.json",
        r#"{ "require": { "laravel/framework": "^10.10", "laravel/horizon": "^5.21" } }"#,
    );
    write(
        &r,
        ".env.example",
        "DB_CONNECTION=mysql\nQUEUE_CONNECTION=redis\n",
    );
    write(
        &r,
        "config/database.php",
        "<?php\nreturn ['default' => env('DB_CONNECTION', 'mysql')];\n",
    );
    let v = profile(&r);
    let f = &v["fields"];
    assert_eq!(f["processes.web"]["value"]["health_check"]["path"], "/");
    assert_eq!(f["processes.web"]["requires_confirmation"], true);
    assert_eq!(
        f["processes.workers"]["value"],
        json!([{ "name": "horizon", "command": ["php", "artisan", "horizon"], "count": 1 }])
    );
    assert_eq!(
        f["services"]["value"],
        json!([
            { "name": "mysql", "engine": "mysql", "role": "primary_database", "managed": true },
            { "name": "redis", "engine": "redis", "role": "queue", "managed": true }
        ]),
        "a Redis queue means a Redis service"
    );
    // No migrations folder, no scheduler: neither is proposed.
    assert!(f.get("processes.release_tasks").is_none() && f.get("processes.scheduler").is_none());
}

#[test]
fn sqlite_is_unmanaged_and_a_sync_queue_needs_no_worker() {
    let t = TempDir::new("laravel-sqlite");
    let r = t.path().join("lite");
    write(&r, "artisan", "<?php\n");
    write(
        &r,
        "composer.json",
        r#"{ "require": { "laravel/framework": "^12.0" } }"#,
    );
    write(
        &r,
        ".env.example",
        "DB_CONNECTION=sqlite\nQUEUE_CONNECTION=sync\n",
    );
    write(&r, "database/migrations/0001_create.php", "<?php\n");
    let v = profile(&r);
    let f = &v["fields"];
    assert_eq!(
        f["services"]["value"],
        json!([{ "name": "sqlite", "engine": "sqlite", "role": "primary_database", "managed": false }])
    );
    assert!(f.get("processes.workers").is_none());
    assert_eq!(f["processes.release_tasks"]["requires_confirmation"], true);
}
