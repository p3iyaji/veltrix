use std::collections::BTreeMap;
use std::path::Path;
use std::time::Instant;

use serde_json::{Value, json};

use super::*;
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

fn express(t: &TempDir) -> std::path::PathBuf {
    let r = t.path().join("app");
    write(
        &r,
        "package.json",
        r#"{ "scripts": { "start": "node server.js" }, "dependencies": { "express": "*" } }"#,
    );
    write(&r, "package-lock.json", "{}");
    write(
        &r,
        "server.js",
        "require('express')().listen(process.env.PORT || 3000);\n",
    );
    r
}

#[test]
fn a_dockerfile_is_offered_with_what_to_know() {
    let t = TempDir::new("hints-docker");
    let r = express(&t);
    write(
        &r,
        "Dockerfile",
        "FROM node:22-slim AS build\nWORKDIR /app\nCOPY . .\nRUN npm ci\n\nFROM node:22-slim\nCOPY --from=build /app /app\nEXPOSE 8080\nCMD [\"node\", \"server.js\"]\n",
    );
    let v = discover(&r);
    let f = &v["fields"]["build.dockerfile"];
    assert_eq!(f["value"], "generated");
    assert_eq!(f["candidates"][0]["value"], "Dockerfile");
    assert_eq!(f["requires_confirmation"], true);
    let reasons: Vec<&str> = f["reasons"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(Value::as_str)
        .collect();
    assert!(
        reasons
            .iter()
            .any(|r| r.contains("exposes 8080, but the app is proposed on 3000")),
        "{reasons:?}"
    );
    assert!(
        reasons.iter().any(|r| r.contains("runs as root")),
        "{reasons:?}"
    );
    assert!(
        reasons
            .iter()
            .any(|r| r.contains("aren't pinned by digest: node:22-slim, node:22-slim")),
        "{reasons:?}"
    );
}

#[test]
fn a_careful_dockerfile_has_nothing_to_say() {
    let text = "FROM docker.io/library/node@sha256:0000000000000000000000000000000000000000000000000000000000000000\nUSER node\nEXPOSE 3000\n";
    assert!(dockerfile_reasons(text, Some(3000)).is_empty());
    assert_eq!(
        dockerfile_reasons("FROM scratch\nUSER 0\n", None),
        ["it runs as root"]
    );
}

#[test]
fn compose_files_give_service_hints_and_a_proposal() {
    let t = TempDir::new("hints-compose");
    let r = express(&t);
    write(
        &r,
        "docker-compose.yml",
        "services:\n  app:\n    build: .\n  db:\n    image: postgres:16-alpine\n  cache:\n    image: redis:7\n  mail:\n    image: axllent/mailpit\n",
    );
    let v = discover(&r);
    assert_eq!(
        v["fields"]["hints.services"]["value"],
        json!([
            { "name": "db", "engine": "postgresql", "version": "16", "file": "docker-compose.yml" },
            { "name": "cache", "engine": "redis", "version": "7", "file": "docker-compose.yml" }
        ])
    );
    let s = &v["fields"]["services"];
    assert_eq!(
        s["value"],
        json!([
            { "name": "postgres", "engine": "postgresql", "role": "primary_database", "managed": true },
            { "name": "redis", "engine": "redis", "role": "cache", "managed": true }
        ])
    );
    assert_eq!(s["requires_confirmation"], true);

    // A pack's services aren't replaced; the hints stay.
    write(
        &r,
        "package.json",
        r#"{ "scripts": { "start": "node server.js" }, "dependencies": { "express": "*", "mysql2": "*" } }"#,
    );
    let v = discover(&r);
    assert_eq!(v["fields"]["services"]["value"][0]["engine"], "mysql");
    assert!(v["fields"]["hints.services"]["value"].is_array());
}

#[test]
fn image_names_map_to_engines() {
    assert_eq!(engine_of("mysql:8.4"), Some(("mysql", Some("8.4".into()))));
    assert_eq!(
        engine_of("docker.io/library/postgres:17.2-bookworm"),
        Some(("postgresql", Some("17.2".into())))
    );
    assert_eq!(engine_of("bitnami/redis"), Some(("redis", None)));
    assert_eq!(engine_of("mariadb:lts"), Some(("mariadb", None)));
    assert_eq!(
        engine_of("localhost:5000/postgres"),
        Some(("postgresql", None))
    );
    assert_eq!(engine_of("nginx:1.27"), None);
}

#[test]
fn ci_commands_are_hints() {
    let t = TempDir::new("hints-ci");
    let r = express(&t);
    write(
        &r,
        ".github/workflows/ci.yml",
        "on: push\njobs:\n  test:\n    runs-on: ubuntu-latest\n    steps:\n      - uses: actions/checkout@v4\n      - run: npm ci\n      - run: |\n          npm run lint\n          npm test -- --coverage\n",
    );
    write(
        &r,
        ".gitlab-ci.yml",
        "stages: [test]\ntest:\n  script:\n    - npm ci\n    - npm test\n",
    );
    write(&r, "Jenkinsfile", "pipeline {}\n");
    let v = discover(&r);
    assert_eq!(
        v["fields"]["hints.ci"]["value"],
        json!([
            { "file": ".github/workflows/ci.yml", "commands": ["npm ci", "npm run lint", "npm test -- --coverage"] },
            { "file": ".gitlab-ci.yml", "commands": ["npm ci", "npm test"] },
            { "file": "Jenkinsfile", "commands": [] }
        ])
    );
}

#[test]
fn deploy_files_and_procfile_workers() {
    let t = TempDir::new("hints-deploy");
    let r = express(&t);
    write(
        &r,
        "Procfile",
        "web: node server.js\nworker: node jobs.js --queue=mail\nclock_worker: node clock.js | tee log\n",
    );
    write(&r, "fly.toml", "app = \"example\"\n");
    write(&r, "ecosystem.config.js", "module.exports = {};\n");
    let v = discover(&r);
    assert_eq!(
        v["fields"]["hints.deployment"]["value"],
        json!(["Procfile", "fly.toml", "ecosystem.config.js"])
    );
    let w = &v["fields"]["processes.workers"];
    assert_eq!(
        w["value"],
        json!([
            { "name": "worker", "command": ["node", "jobs.js", "--queue=mail"], "count": 1 },
            { "name": "clock-worker", "command": ["sh", "-c", "node clock.js | tee log"], "count": 1 }
        ])
    );
    assert_eq!(w["requires_confirmation"], true);
    assert_eq!(w["because"][0]["source"]["line"], 2);
}

#[test]
fn a_dockerignore_without_the_required_exclusions() {
    let t = TempDir::new("hints-ignore");
    let r = express(&t);
    write(&r, ".dockerignore", "node_modules\n.git\n# .env\n");
    let v = discover(&r);
    assert_eq!(
        v["fields"]["build.dockerignore"]["value"],
        json!({ "existing": true, "missing": [".env*", "*.pem", "*.key"] })
    );
}
