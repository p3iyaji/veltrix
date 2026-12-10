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
    assert_eq!(
        one("php.extensions.implied"),
        (json!(["pdo_sqlite"]), from(".env.example"))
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
    assert_eq!(
        f["services.primary_database"],
        [
            (json!("sqlite"), from(".env.example")),
            (json!("sqlite"), from("config/database.php"))
        ]
    );
    assert_eq!(one("services.redis").0, json!(true));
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
    assert_eq!(v("build.frontend.script"), None, "no build script");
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
        "processes.workers.queue",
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
