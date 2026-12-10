use std::path::{Path, PathBuf};

use serde_json::json;

use super::*;
use crate::discovery::index::{Limits, index};
use crate::test_support::TempDir;

fn write(root: &Path, path: &str, text: &str) {
    let p = root.join(path);
    std::fs::create_dir_all(p.parent().unwrap()).unwrap();
    std::fs::write(p, text).unwrap();
}

fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn detector(v: Value) -> Detector {
    Detector::parse(&v.to_string()).unwrap_or_else(|e| panic!("{e:?}"))
}

/// A project with one of each kind of file.
fn project(t: &TempDir) -> Index {
    let r = t.path().join("p");
    write(
        &r,
        "composer.json",
        "{\n  \"require\": {\n    \"php\": \"^8.3\",\n    \"laravel/framework\": \"^12.0\"\n  },\n  \"config\": { \"platform\": { \"php\": \"8.3.12\" } }\n}\n",
    );
    write(
        &r,
        "package.json",
        "{ \"engines\": { \"node\": \">=20\" }, \"packageManager\": \"pnpm@9.15.0\" }",
    );
    write(&r, ".nvmrc", "v22.11.0\n");
    write(
        &r,
        ".tool-versions",
        "ruby 3.3.0\nnodejs 22.11.0\nphp 8.4.1\n",
    );
    write(&r, "artisan", "#!/usr/bin/env php\n<?php\n");
    write(
        &r,
        "compose.yaml",
        "services:\n  db:\n    image: mysql:8.4\n  cache:\n    image: redis:7\n",
    );
    write(
        &r,
        "fly.toml",
        "app = \"shop\"\n[http_service]\ninternal_port = 8080\n",
    );
    write(
        &r,
        ".env.example",
        "APP_NAME=Shop\nDB_CONNECTION=mysql\nQUEUE_CONNECTION=redis\n",
    );
    write(&r, ".env", "DB_CONNECTION=pgsql\nSECRET_ONLY_HERE=1\n");
    write(
        &r,
        "config/queue.php",
        "<?php\nreturn [\n    'default' => env('QUEUE_CONNECTION', 'sync'),\n];\n",
    );
    write(&r, "broken.json", "{");
    index(&r, &r, &Limits::default()).unwrap()
}

#[test]
fn the_built_in_detectors_are_valid_and_all_embedded() {
    let ds = built_in().unwrap();
    assert!(!ds.is_empty());
    let mut ids: Vec<&str> = ds.iter().map(|d| d.id.as_str()).collect();
    ids.sort_unstable();
    ids.dedup();
    assert_eq!(ids.len(), ds.len(), "ids are unique");
    // Every file under packs/*/detectors is embedded, so none is silently left out.
    let mut on_disk = Vec::new();
    for pack in std::fs::read_dir(repo_root().join("packs")).unwrap() {
        let dir = pack.unwrap().path().join("detectors");
        for f in std::fs::read_dir(&dir).into_iter().flatten() {
            let p = f.unwrap().path();
            on_disk.push(
                p.strip_prefix(repo_root())
                    .unwrap()
                    .to_string_lossy()
                    .replace('\\', "/"),
            );
        }
    }
    on_disk.sort();
    let mut embedded: Vec<String> = BUILT_IN.iter().map(|(p, _)| (*p).to_owned()).collect();
    embedded.sort();
    assert_eq!(embedded, on_disk);
    for (path, text) in BUILT_IN {
        assert_eq!(
            std::fs::read_to_string(repo_root().join(path)).unwrap(),
            *text,
            "{path}"
        );
    }
}

#[test]
fn bad_detectors_are_refused_with_a_reason() {
    let base = json!({ "id": "test.x", "version": "1.0.0", "pack": "test", "facts": [] });
    let with = |facts: Value, extra: Value| {
        let mut d = base.clone();
        d["facts"] = facts;
        for (k, v) in extra.as_object().unwrap() {
            d[k] = v.clone();
        }
        Detector::parse(&d.to_string()).unwrap_err().join("; ")
    };
    let fact = |from: Value| json!([{ "fact": "x.y", "from": from, "confidence": "high" }]);
    assert!(
        with(json!([]), json!({})).contains("/facts"),
        "at least one fact"
    );
    assert!(
        with(
            fact(json!({ "json": { "file": "a.json", "pointer": "/a" } })),
            json!({ "id": "other.x" })
        )
        .contains("must start with the pack")
    );
    assert!(
        with(
            fact(json!({ "text": { "file": "a", "pattern": "version (\\d+)" } })),
            json!({})
        )
        .contains("must be anchored")
    );
    assert!(
        with(
            fact(json!({ "text": { "file": "../etc/passwd", "pattern": "^x" } })),
            json!({})
        )
        .contains("inside the project")
    );
    assert!(
        with(
            fact(json!({ "json": { "file": "a.json", "pointer": "a" } })),
            json!({})
        )
        .contains("isn't a JSON Pointer")
    );
    assert!(with(fact(json!({ "file": "a" })), json!({})).contains("reads a value only from"));
    assert!(with(fact(json!({ "file": "a[" })), json!({})).contains("a["));
    assert!(
        with(
            json!([{ "fact": "x.y", "value": 1, "confidence": "high" }]),
            json!({})
        )
        .contains("needs a `when`")
    );
    assert!(
        with(
            fact(json!({ "json": { "file": "a.json", "pointer": "/a" } })),
            json!({ "extra": 1 })
        )
        .contains("/extra")
    );
    assert!(with(fact(json!({ "shell": "ls" })), json!({})).contains("/facts/0/from"));
    assert!(
        with(
            fact(json!({ "lock": { "parser": "gem_lock", "package": "x" } })),
            json!({})
        )
        .contains("/facts/0/from")
    );
    // Patterns: anchored after flags is fine; too long isn't.
    assert!(pattern("(?m)^php\\s+(\\S+)").is_ok());
    assert!(
        pattern(&format!("^{}", "a".repeat(600)))
            .unwrap_err()
            .contains("longer than")
    );
}

#[test]
fn the_core_pack_finds_runtime_versions_with_their_sources() {
    let t = TempDir::new("detect-core");
    let i = project(&t);
    let core: Vec<Detector> = built_in()
        .unwrap()
        .into_iter()
        .filter(|d| d.pack == "core")
        .collect();
    let found = run(&i, &core, &NoLockParsers, DETECTOR_TIME);
    let facts: Vec<Value> = found.facts.iter().map(Fact::json).collect();
    assert!(
        facts.contains(&json!({
            "fact": "runtime.php.constraint", "value": "^8.3",
            "source": { "file": "composer.json", "pointer": "/require/php", "line": 3 },
            "detector": "core.php-runtime@1.1.0", "confidence": "high"
        })),
        "{facts:#?}"
    );
    assert!(facts.contains(&json!({
        "fact": "runtime.php.platform", "value": "8.3.12",
        "source": { "file": "composer.json", "pointer": "/config/platform/php", "line": 6 },
        "detector": "core.php-runtime@1.1.0", "confidence": "high"
    })));
    let values = |key: &str| -> Vec<(String, Option<usize>)> {
        found
            .facts
            .iter()
            .filter(|f| f.fact == key)
            .map(|f| {
                (
                    format!("{}:{}", f.file.clone().unwrap(), f.value.as_str().unwrap()),
                    f.line,
                )
            })
            .collect()
    };
    assert_eq!(
        values("runtime.php.version_file"),
        [(".tool-versions:8.4.1".to_owned(), Some(3))]
    );
    assert_eq!(
        values("runtime.node.constraint"),
        [("package.json:>=20".to_owned(), Some(1))]
    );
    assert_eq!(
        values("runtime.node.version_file"),
        [
            (".nvmrc:v22.11.0".to_owned(), Some(1)),
            (".tool-versions:22.11.0".to_owned(), Some(2))
        ]
    );
    assert!(found.notes.is_empty(), "{:?}", found.notes);
}

#[test]
fn each_matcher_works() {
    let t = TempDir::new("detect-matchers");
    let i = project(&t);
    let d = detector(json!({
        "id": "test.all", "version": "1.0.0", "pack": "test",
        "applies_when": { "all": [{ "file": "artisan" }, { "file": "*.json" }] },
        "facts": [
            { "fact": "framework", "value": "laravel", "confidence": "high",
              "when": { "json": { "file": "composer.json", "pointer": "/require/laravel~1framework", "exists": true } } },
            { "fact": "framework.constraint", "confidence": "high",
              "from": { "json": { "file": "composer.json", "pointer": "/require/laravel~1framework" } } },
            { "fact": "pm.pnpm", "value": true, "confidence": "medium",
              "when": { "json": { "file": "package.json", "pointer": "/packageManager", "matches": "^pnpm@" } } },
            { "fact": "pm.yarn", "value": true, "confidence": "medium",
              "when": { "json": { "file": "package.json", "pointer": "/packageManager", "matches": "^yarn@" } } },
            { "fact": "services.db.image", "confidence": "high",
              "from": { "yaml": { "file": "compose.yaml", "pointer": "/services/db/image" } } },
            { "fact": "fly.port", "confidence": "medium",
              "from": { "toml": { "file": "fly.toml", "pointer": "/http_service/internal_port" } } },
            { "fact": "queue.default", "confidence": "low",
              "from": { "text": { "file": "config/queue.php", "pattern": "(?m)^\\s*'default' => env\\('QUEUE_CONNECTION', '([a-z]+)'\\)" } } },
            { "fact": "env.queue", "confidence": "medium",
              "from": { "env_example": { "name": "QUEUE_CONNECTION" } } },
            { "fact": "env.secret", "confidence": "medium",
              "from": { "env_example": { "name": "SECRET_ONLY_HERE" } } },
            { "fact": "no.dockerfile", "value": true, "confidence": "high", "when": { "not": { "file": "Dockerfile" } } },
            { "fact": "has.redis", "value": true, "confidence": "high",
              "when": { "any": [{ "file": "redis.conf" }, { "yaml": { "file": "compose.yaml", "pointer": "/services/cache/image", "equals": "redis:7" } }] } },
            { "fact": "not.mysql", "value": true, "confidence": "high",
              "when": { "yaml": { "file": "compose.yaml", "pointer": "/services/postgres", "exists": false } } }
        ]
    }));
    let found = run(&i, &[d], &NoLockParsers, DETECTOR_TIME);
    let got: BTreeMap<&str, (Value, Option<&str>, Option<usize>)> = found
        .facts
        .iter()
        .map(|f| {
            (
                f.fact.as_str(),
                (f.value.clone(), f.file.as_deref(), f.line),
            )
        })
        .collect();
    assert_eq!(
        got["framework"],
        (json!("laravel"), Some("composer.json"), Some(4))
    );
    assert_eq!(got["framework.constraint"].0, "^12.0");
    assert_eq!(got["pm.pnpm"].0, true);
    assert!(!got.contains_key("pm.yarn"));
    assert_eq!(
        got["services.db.image"],
        (json!("mysql:8.4"), Some("compose.yaml"), Some(3))
    );
    assert_eq!(got["fly.port"].0, 8080);
    assert_eq!(
        got["queue.default"],
        (json!("sync"), Some("config/queue.php"), Some(3))
    );
    assert_eq!(
        got["env.queue"],
        (json!("redis"), Some(".env.example"), Some(3))
    );
    // A name only in the real `.env` isn't read: its values stay there.
    assert!(!got.contains_key("env.secret"));
    assert_eq!(got["no.dockerfile"], (json!(true), None, None));
    assert_eq!(got["has.redis"].1, Some("compose.yaml"));
    assert!(got.contains_key("not.mysql"));
}

#[test]
fn a_detector_that_doesnt_apply_emits_nothing() {
    let t = TempDir::new("detect-gate");
    let i = project(&t);
    let d = detector(json!({
        "id": "test.rails", "version": "1.0.0", "pack": "test",
        "applies_when": { "file": "Gemfile" },
        "facts": [{ "fact": "framework", "value": "rails", "confidence": "high", "when": { "file": "*" } }]
    }));
    assert!(
        run(&i, &[d], &NoLockParsers, DETECTOR_TIME)
            .facts
            .is_empty()
    );
}

struct StubLocks;

impl LockParsers for StubLocks {
    fn has(&self, parser: &str) -> bool {
        parser == "composer_lock"
    }
    fn query(&self, _: &Index, _: &str, package: &str) -> Result<Option<LockHit>, String> {
        Ok((package == "laravel/framework").then(|| LockHit {
            version: "12.3.0".into(),
            file: "composer.lock".into(),
            line: Some(42),
            list: None,
        }))
    }
}

#[test]
fn lock_queries_go_to_the_parsers_and_missing_ones_are_noted() {
    let t = TempDir::new("detect-lock");
    let i = project(&t);
    let d = detector(json!({
        "id": "test.lock", "version": "1.0.0", "pack": "test",
        "facts": [
            { "fact": "framework.version_locked", "confidence": "high",
              "from": { "lock": { "parser": "composer_lock", "package": "laravel/framework" } } },
            { "fact": "vite.version_locked", "confidence": "high",
              "from": { "lock": { "parser": "npm_lock", "package": "vite" } } }
        ]
    }));
    let found = run(&i, std::slice::from_ref(&d), &StubLocks, DETECTOR_TIME);
    assert_eq!(found.facts.len(), 1);
    assert_eq!(
        found.facts[0].json()["source"],
        json!({ "file": "composer.lock", "line": 42 })
    );
    assert_eq!(
        found.notes,
        [Note {
            detector: "test.lock@1.0.0".into(),
            message: "the npm_lock lock-file parser isn't available yet".into()
        }]
    );
    // Before E14-03 there are no parsers at all.
    let found = run(&i, &[d], &NoLockParsers, DETECTOR_TIME);
    assert!(found.facts.is_empty());
    assert_eq!(found.notes.len(), 2);
}

#[test]
fn unreadable_files_and_slow_detectors_are_noted_not_fatal() {
    let t = TempDir::new("detect-notes");
    let i = project(&t);
    let d = detector(json!({
        "id": "test.broken", "version": "1.0.0", "pack": "test",
        "facts": [
            { "fact": "a", "confidence": "high", "from": { "json": { "file": "broken.json", "pointer": "/a" } } },
            { "fact": "b", "confidence": "high", "from": { "json": { "file": "composer.json", "pointer": "/require/php" } } }
        ]
    }));
    let found = run(&i, std::slice::from_ref(&d), &NoLockParsers, DETECTOR_TIME);
    assert_eq!(found.facts.len(), 1);
    assert!(
        found.notes[0]
            .message
            .starts_with("`broken.json` couldn't be read as json"),
        "{:?}",
        found.notes
    );
    // Out of time: the rest of the detector is skipped, and the run says so.
    let found = run(&i, &[d], &NoLockParsers, Duration::ZERO);
    assert!(found.facts.is_empty());
    assert!(found.notes[0].message.contains("stopped after 0 s"));
}
