use std::collections::BTreeMap;
use std::path::Path;
use std::time::Instant;

use serde_json::{Value, json};

use crate::discovery::{detectors, run};
use crate::test_support::TempDir;

fn write(root: &Path, path: &str, text: &str) {
    let p = root.join(path);
    std::fs::create_dir_all(p.parent().unwrap()).unwrap();
    std::fs::write(p, text).unwrap();
}

fn discover(dir: &Path) -> Value {
    let o = run::discover(
        dir,
        dir,
        &detectors::built_in().unwrap(),
        None,
        &BTreeMap::new(),
        Instant::now() + run::RUN_TIME,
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

fn app(
    t: &TempDir,
    name: &str,
    deps: &[&str],
    scripts: &[(&str, &str)],
    lock: &str,
) -> std::path::PathBuf {
    let r = t.path().join(name);
    let deps: serde_json::Map<String, Value> =
        deps.iter().map(|d| ((*d).to_owned(), json!("*"))).collect();
    let mut scripts: serde_json::Map<String, Value> = scripts
        .iter()
        .map(|(k, v)| ((*k).to_owned(), json!(v)))
        .collect();
    scripts.insert("start".into(), json!("node server.js"));
    write(
        &r,
        "package.json",
        &json!({ "name": name, "dependencies": deps, "scripts": scripts }).to_string(),
    );
    write(&r, lock, "{}");
    r
}

fn f<'a>(v: &'a Value, key: &str) -> &'a Value {
    &v["fields"][key]
}

#[test]
fn a_queue_library_proposes_a_worker() {
    let t = TempDir::new("be-worker");
    let r = app(
        &t,
        "bull",
        &["express", "bullmq"],
        &[("worker", "node dist/worker.js"), ("jobs:worker", "x")],
        "pnpm-lock.yaml",
    );
    let v = discover(&r);
    let w = f(&v, "processes.workers");
    assert_eq!(
        w["value"],
        json!([{ "name": "worker", "command": ["pnpm", "run", "worker"], "count": 1 }])
    );
    assert_eq!(w["requires_confirmation"], true);
    // bullmq needs Redis.
    assert_eq!(
        f(&v, "services")["value"],
        json!([{ "name": "redis", "engine": "redis", "role": "queue", "managed": true }])
    );

    let r = app(
        &t,
        "named",
        &["express", "agenda"],
        &[("emails:worker", "node emails.js")],
        "package-lock.json",
    );
    let v = discover(&r);
    assert_eq!(
        f(&v, "processes.workers")["value"][0]["command"],
        json!(["npm", "run", "emails:worker"])
    );
    assert!(
        f(&v, "services").get("value").is_none(),
        "agenda uses MongoDB, not Redis"
    );

    let r = app(
        &t,
        "none",
        &["express", "pg-boss"],
        &[],
        "package-lock.json",
    );
    let v = discover(&r);
    let w = f(&v, "processes.workers");
    assert_eq!(w["value"], json!([{ "name": "worker", "count": 1 }]));
    assert!(
        w["reasons"][0]
            .as_str()
            .unwrap()
            .contains("enter the worker's command")
    );
}

#[test]
fn in_process_schedulers_are_a_note() {
    let t = TempDir::new("be-cron");
    let r = app(
        &t,
        "cron",
        &["express", "node-cron"],
        &[],
        "package-lock.json",
    );
    let v = discover(&r);
    assert!(v["fields"].get("processes.scheduler").is_none());
    let notes: Vec<&str> = v["warnings"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|w| w["code"] == "DISCOVERY_NOTE")
        .filter_map(|w| w["message"].as_str())
        .collect();
    assert!(
        notes
            .iter()
            .any(|n| n.contains("node-cron runs inside the app process")),
        "{notes:?}"
    );
}

#[test]
fn each_migration_tool_gets_its_release_task() {
    let t = TempDir::new("be-migrate");
    // (fixture, dependencies, scripts, other files, lock file, tool, release command)
    type Case<'a> = (
        &'a str,
        Vec<&'a str>,
        Vec<(&'a str, &'a str)>,
        Vec<(&'a str, &'a str)>,
        &'a str,
        &'a str,
        Value,
    );
    let cases: Vec<Case> = vec![
        (
            "prisma",
            vec!["express", "@prisma/client"],
            vec![],
            vec![(
                "prisma/schema.prisma",
                "generator client {\n  provider = \"prisma-client-js\"\n}\n\ndatasource db {\n  provider = \"postgresql\"\n  url      = env(\"DATABASE_URL\")\n}\n",
            )],
            "package-lock.json",
            "prisma",
            json!(["npx", "--no-install", "prisma", "migrate", "deploy"]),
        ),
        (
            "drizzle",
            vec!["fastify", "drizzle-orm"],
            vec![],
            vec![("drizzle.config.ts", "export default {};\n")],
            "yarn.lock",
            "drizzle",
            json!(["yarn", "drizzle-kit", "migrate"]),
        ),
        (
            "knex",
            vec!["koa", "knex"],
            vec![],
            vec![("knexfile.js", "module.exports = {};\n")],
            "pnpm-lock.yaml",
            "knex",
            json!(["pnpm", "exec", "knex", "migrate:latest"]),
        ),
        (
            "sequelize",
            vec!["express", "sequelize", "sequelize-cli"],
            vec![],
            vec![],
            "package-lock.json",
            "sequelize",
            json!(["npx", "--no-install", "sequelize-cli", "db:migrate"]),
        ),
        (
            "typeorm",
            vec!["@nestjs/core", "typeorm"],
            vec![(
                "migration:run",
                "typeorm migration:run -d dist/data-source.js",
            )],
            vec![],
            "package-lock.json",
            "typeorm",
            json!(["npm", "run", "migration:run"]),
        ),
    ];
    for (name, deps, scripts, files, lock, tool, command) in cases {
        let r = app(&t, name, &deps, &scripts, lock);
        for (file, text) in files {
            write(&r, file, text);
        }
        let v = discover(&r);
        assert_eq!(f(&v, "migrations")["value"]["tool"], tool, "{name}");
        assert_eq!(
            f(&v, "migrations")["value"]["release_task"],
            "migrate",
            "{name}"
        );
        assert_eq!(f(&v, "migrations")["requires_confirmation"], true, "{name}");
        let task = &f(&v, "processes.release_tasks")["value"][0];
        assert_eq!(task["command"], command, "{name}");
        assert_eq!(task["touches_database"], true, "{name}");
        assert!(
            f(&v, "processes.release_tasks")["reasons"][0]
                .as_str()
                .unwrap()
                .contains("review"),
            "{name}"
        );
    }
}

#[test]
fn typeorm_without_a_script_needs_the_command() {
    let t = TempDir::new("be-typeorm");
    let r = app(&t, "app", &["express", "typeorm"], &[], "package-lock.json");
    let v = discover(&r);
    let task = f(&v, "processes.release_tasks");
    assert_eq!(
        task["value"],
        json!([{ "name": "migrate", "touches_database": true }])
    );
    assert!(
        task["reasons"][0]
            .as_str()
            .unwrap()
            .contains("enter the migration command")
    );
    assert!(f(&v, "migrations")["value"].get("paths").is_none());
}

#[test]
fn several_tools_take_the_first_and_say_so() {
    let t = TempDir::new("be-several");
    let r = app(
        &t,
        "app",
        &["express", "prisma", "knex"],
        &[],
        "package-lock.json",
    );
    write(&r, "knexfile.js", "module.exports = {};\n");
    let v = discover(&r);
    assert_eq!(f(&v, "migrations")["value"]["tool"], "prisma");
    assert!(
        f(&v, "migrations")["reasons"][0]
            .as_str()
            .unwrap()
            .contains("also found: knex")
    );
}

#[test]
fn the_database_comes_from_prisma_then_the_url_then_drivers() {
    let t = TempDir::new("be-db");
    let db = |v: &Value| f(v, "services")["value"][0].clone();

    // Prisma's provider wins over a driver.
    let r = app(
        &t,
        "prisma",
        &["express", "@prisma/client", "mysql2"],
        &[],
        "package-lock.json",
    );
    write(
        &r,
        "prisma/schema.prisma",
        "datasource db {\n  provider = \"sqlite\"\n  url = \"file:./dev.db\"\n}\n",
    );
    assert_eq!(
        db(&discover(&r)),
        json!({ "name": "sqlite", "engine": "sqlite", "role": "primary_database", "managed": false })
    );

    // DATABASE_URL's scheme, and nothing of its value.
    let r = app(&t, "url", &["express"], &[], "package-lock.json");
    write(
        &r,
        ".env.example",
        "DATABASE_URL=\"mysql://app:devpass@localhost:3306/app\"\n",
    );
    let v = discover(&r);
    assert_eq!(
        db(&v),
        json!({ "name": "mysql", "engine": "mysql", "role": "primary_database", "managed": true })
    );
    assert!(!v.to_string().contains("devpass"));

    // Drivers.
    for (driver, engine) in [
        ("pg", "postgresql"),
        ("mysql2", "mysql"),
        ("better-sqlite3", "sqlite"),
    ] {
        let r = app(&t, driver, &["express", driver], &[], "package-lock.json");
        assert_eq!(db(&discover(&r))["engine"], engine, "{driver}");
    }

    // Redis as a cache.
    let r = app(
        &t,
        "redis",
        &["express", "pg", "ioredis"],
        &[],
        "package-lock.json",
    );
    let v = discover(&r);
    assert_eq!(
        f(&v, "services")["value"],
        json!([
            { "name": "postgres", "engine": "postgresql", "role": "primary_database", "managed": true },
            { "name": "redis", "engine": "redis", "role": "cache", "managed": true }
        ])
    );
    assert_eq!(f(&v, "services")["requires_confirmation"], true);
}

#[test]
fn php_apps_are_left_alone() {
    let t = TempDir::new("be-php");
    let r = t.path().join("laravel");
    write(&r, "artisan", "<?php\n");
    write(
        &r,
        "composer.json",
        r#"{ "require": { "laravel/framework": "^12.0" } }"#,
    );
    write(
        &r,
        "package.json",
        r#"{ "devDependencies": { "vite": "*", "bullmq": "*" } }"#,
    );
    let v = discover(&r);
    assert!(v["fields"].get("processes.workers").is_none());
}
