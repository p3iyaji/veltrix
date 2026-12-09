use serde_json::json;

use super::*;
use crate::config::schema::{Kind, SCHEMAS};

fn schemas() -> Schemas {
    Schemas::new(SCHEMAS)
}

fn examples() -> Vec<(String, Vec<u8>)> {
    let dir = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../schemas/veltrix/v1/examples");
    let mut out = Vec::new();
    let mut walk = vec![dir.clone()];
    while let Some(d) = walk.pop() {
        for e in std::fs::read_dir(&d).unwrap() {
            let p = e.unwrap().path();
            if p.is_dir() {
                walk.push(p);
            } else {
                let rel = p
                    .strip_prefix(&dir)
                    .unwrap()
                    .to_string_lossy()
                    .replace('\\', "/");
                // `laravel/environments/production.json` → `.veltrix/environments/production.json`.
                let (_, inner) = rel.split_once('/').unwrap();
                out.push((format!(".veltrix/{inner}"), std::fs::read(&p).unwrap()));
            }
        }
    }
    out.sort();
    out
}

fn write(path: &str, value: &Value) -> String {
    let kind = Kind::of(path).unwrap();
    schemas()
        .text(kind.schema(), value, &Orders::new())
        .unwrap()
}

/// The keys of the object at `pointer` in `text`, in written order.
fn keys(text: &str, pointer: &str) -> Vec<String> {
    key_orders(text.as_bytes()).unwrap()[pointer].clone()
}

#[test]
fn key_orders_are_recorded_by_pointer() {
    let o = key_orders(br#"{"b":1,"a":{"z":[{"y":1,"x":2}],"c~/d":{"k":0}}}"#).unwrap();
    assert_eq!(o[""], ["b", "a"]);
    assert_eq!(o["/a"], ["z", "c~/d"]);
    assert_eq!(o["/a/z/0"], ["y", "x"]);
    assert_eq!(o["/a/c~0~1d"], ["k"]);
    assert!(key_orders(b"{").is_none());
    assert!(key_orders(b"{} x").is_none());
}

#[test]
fn files_are_written_with_two_spaces_lf_and_a_final_newline() {
    let text = write(
        ".veltrix/project.json",
        &json!({ "schema_version": 1, "name": "Tëst \"app\"", "app": { "language": "node", "framework": "vite-static", "type": "static" }, "build": { "script": "build", "static_output": "dist" }, "processes": {} }),
    );
    assert_eq!(
        text,
        "{\n  \"schema_version\": 1,\n  \"name\": \"Tëst \\\"app\\\"\",\n  \"app\": {\n    \"language\": \"node\",\n    \"framework\": \"vite-static\",\n    \"type\": \"static\"\n  },\n  \"build\": {\n    \"script\": \"build\",\n    \"static_output\": \"dist\"\n  },\n  \"processes\": {}\n}\n"
    );
}

#[test]
fn keys_follow_the_schema_order() {
    for (path, bytes) in examples() {
        let value: Value = serde_json::from_slice(&bytes).unwrap();
        let text = write(&path, &value);
        // Same content, stable, and plain LF text.
        assert_eq!(
            serde_json::from_str::<Value>(&text).unwrap(),
            value,
            "{path}"
        );
        assert_eq!(
            write(&path, &serde_json::from_str(&text).unwrap()),
            text,
            "{path}"
        );
        assert!(!text.contains('\r') && text.ends_with("}\n"), "{path}");
        if path == ".veltrix/project.json" && value["name"] == "Example Laravel App" {
            assert_eq!(
                keys(&text, ""),
                [
                    "schema_version",
                    "name",
                    "slug",
                    "app",
                    "package_managers",
                    "build",
                    "processes",
                    "migrations"
                ]
            );
            assert_eq!(
                keys(&text, "/processes"),
                ["web", "workers", "scheduler", "release_tasks"]
            );
            assert_eq!(keys(&text, "/processes/scheduler"), ["mode", "command"]);
        }
        if path == ".veltrix/pipeline.json" && value["name"] == "Laravel CI/CD" {
            assert_eq!(
                keys(&text, ""),
                [
                    "schema_version",
                    "name",
                    "triggers",
                    "defaults",
                    "secrets",
                    "stages"
                ]
            );
            // Base fields, then container fields, in the schema's order.
            assert_eq!(
                keys(&text, "/stages/3"),
                [
                    "id",
                    "type",
                    "depends_on",
                    "timeout",
                    "commands",
                    "env",
                    "secrets",
                    "services",
                    "artifacts",
                    "reports",
                    "retry"
                ]
            );
            assert_eq!(
                keys(&text, "/stages/5"),
                ["id", "type", "depends_on", "when", "environment"]
            );
            assert_eq!(keys(&text, "/triggers/1"), ["type", "branches", "interval"]);
            assert_eq!(
                keys(&text, "/stages/3/services/0"),
                ["name", "image", "env"]
            );
        }
    }
}

#[test]
fn the_matching_option_decides_the_order() {
    // A compatibility check lists its own fields in its own order, not a command stage's.
    let pipeline = json!({ "schema_version": 1, "name": "p", "stages": [
        { "commands": ["true"], "targets": { "php": "8.4" }, "level": 2, "type": "compatibility_check", "id": "compat" }
    ]});
    let text = write(".veltrix/pipeline.json", &pipeline);
    assert_eq!(
        keys(&text, "/stages/0"),
        ["id", "type", "level", "targets", "commands"]
    );
}

#[test]
fn keys_the_user_names_keep_the_files_order() {
    let s = schemas();
    let previous = br#"{"variables":{"ZED":"1","APP_ENV":"production","MID":"2"}}"#;
    let value = json!({
        "schema_version": 1, "name": "production", "kind": "production", "target": "web-1",
        "deploy": { "method": "compose" },
        "variables": { "APP_ENV": "production", "MID": "2", "NEW_B": "b", "NEW_A": "a", "ZED": "1" },
    });
    let text = s
        .text(
            "environment.schema.json",
            &value,
            &key_orders(previous).unwrap(),
        )
        .unwrap();
    // The file's order first; new names after, alphabetically.
    assert_eq!(
        keys(&text, "/variables"),
        ["ZED", "APP_ENV", "MID", "NEW_A", "NEW_B"]
    );
    // Without a previous file: alphabetical.
    let fresh = s
        .text("environment.schema.json", &value, &Orders::new())
        .unwrap();
    assert_eq!(
        keys(&fresh, "/variables"),
        ["APP_ENV", "MID", "NEW_A", "NEW_B", "ZED"]
    );
    // Schema-ordered objects ignore the file's order.
    let shuffled = br#"{"deploy":{},"target":"x","kind":"y","name":"z","schema_version":1}"#;
    let text = s
        .text(
            "environment.schema.json",
            &value,
            &key_orders(shuffled).unwrap(),
        )
        .unwrap();
    assert_eq!(
        keys(&text, "")[..5],
        ["schema_version", "name", "kind", "target", "deploy"]
    );
}

#[test]
fn values_are_written_as_given() {
    // Numbers, booleans, empty arrays and unknown text survive exactly; no defaults are added.
    let value = json!({ "schema_version": 1, "name": "p", "stages": [
        { "id": "a", "type": "custom", "commands": ["echo \"ünï\" \\ \t"], "resources": { "cpus": 1.5, "memory_mb": 512 }, "allow_failure": false }
    ]});
    let text = write(".veltrix/pipeline.json", &value);
    assert!(text.contains("\"cpus\": 1.5"));
    assert!(text.contains("\"echo \\\"ünï\\\" \\\\ \\t\""));
    assert!(!text.contains("concurrency") && !text.contains("retry"));
    assert_eq!(serde_json::from_str::<Value>(&text).unwrap(), value);
}
