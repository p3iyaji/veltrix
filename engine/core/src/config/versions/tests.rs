use std::collections::BTreeMap;

use serde_json::json;

use super::*;

const PIPELINE: &str = ".veltrix/pipeline.json";

fn v1_text(name: &str) -> &'static str {
    schema::SCHEMAS.iter().find(|(n, _)| *n == name).unwrap().1
}

/// Pipeline version 2, for these tests only: `concurrency` is renamed `overlap`, and a new
/// optional `matrix` field is added. templates.lock also has a version 2, unchanged.
fn fake_v2() -> Registry {
    let v1 = v1_text("pipeline.schema.json");
    let pipeline_v2 = v1
        .replace(
            r#""$ref": "common.schema.json#/$defs/schemaVersion", "const": 1 }"#,
            r#""$ref": "common.schema.json#/$defs/schemaVersion", "const": 2 }"#,
        )
        .replace(
            r#""concurrency": {"#,
            r#""matrix": { "type": "object" },
    "overlap": {"#,
        );
    assert_ne!(pipeline_v2, v1);
    assert!(pipeline_v2.contains(r#""const": 2"#) && pipeline_v2.contains("\"overlap\""));
    let lock_v2 =
        v1_text("templates-lock.schema.json").replace(r#""const": 1 }"#, r#""const": 2 }"#);
    let mut texts: Vec<(&str, &str)> = schema::SCHEMAS.to_vec();
    texts.push(("v2/pipeline.schema.json", &pipeline_v2));
    texts.push(("v2/templates-lock.schema.json", &lock_v2));
    let mut versions = Registry::production().versions.clone();
    versions.push(Version {
        kind: Kind::Pipeline,
        number: 2,
        schema: "v2/pipeline.schema.json",
        since: "1.4",
    });
    versions.push(Version {
        kind: Kind::TemplatesLock,
        number: 2,
        schema: "v2/templates-lock.schema.json",
        since: "1.4",
    });
    fn pipeline_1_to_2(mut v: Value) -> Value {
        if let Some(o) = v.as_object_mut()
            && let Some(c) = o.remove("concurrency")
        {
            o.insert("overlap".into(), c);
        }
        v
    }
    Registry::new(
        &texts,
        versions,
        vec![(Kind::Pipeline, 1, pipeline_1_to_2 as Upgrader)],
    )
}

fn example(path: &str) -> Vec<u8> {
    let p = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../schemas/veltrix/v1/examples")
        .join(path);
    std::fs::read(p).unwrap()
}

fn pipeline(extra: Value) -> Value {
    let mut v = json!({ "schema_version": 1, "name": "CI", "stages": [{ "id": "a", "type": "custom", "commands": ["true"] }] });
    for (k, x) in extra.as_object().unwrap() {
        v[k] = x.clone();
    }
    v
}

#[test]
fn this_engine_reads_version_one_of_every_file() {
    let r = Registry::production();
    for kind in [
        Kind::Project,
        Kind::Dependencies,
        Kind::Pipeline,
        Kind::Environment,
        Kind::TemplatesLock,
    ] {
        assert_eq!(r.newest(kind), 1);
    }
    assert_eq!(schema::SCHEMA_VERSION, 1);
    let laravel = example("laravel/pipeline.json");
    let read = r.read(PIPELINE, &laravel).unwrap();
    assert_eq!(read, serde_json::from_slice::<Value>(&laravel).unwrap());
}

#[test]
fn a_new_file_is_written_canonically_without_schema_url() {
    let r = Registry::production();
    let w = r
        .write(
            PIPELINE,
            None,
            &pipeline(json!({ "$schema": "https://schemas.veltrix.dev/v1/pipeline.schema.json" })),
            Upgrade::Keep,
        )
        .unwrap();
    assert!(w.changed);
    assert_eq!(w.version, 1);
    assert_eq!(
        String::from_utf8(w.bytes).unwrap(),
        "{\n  \"schema_version\": 1,\n  \"name\": \"CI\",\n  \"stages\": [\n    {\n      \"id\": \"a\",\n      \"type\": \"custom\",\n      \"commands\": [\n        \"true\"\n      ]\n    }\n  ]\n}\n"
    );
}

#[test]
fn an_unchanged_file_is_not_reformatted() {
    let r = Registry::production();
    let previous = example("laravel/pipeline.json");
    let value: Value = serde_json::from_slice(&previous).unwrap();
    let w = r
        .write(PIPELINE, Some(&previous), &value, Upgrade::Keep)
        .unwrap();
    assert!(!w.changed);
    assert_eq!(w.bytes, previous, "hand formatting kept");

    // A change rewrites it canonically.
    let mut edited = value.clone();
    edited["name"] = json!("Renamed");
    let w = r
        .write(PIPELINE, Some(&previous), &edited, Upgrade::Keep)
        .unwrap();
    assert!(w.changed);
    let text = String::from_utf8(w.bytes).unwrap();
    assert!(text.starts_with("{\n  \"schema_version\": 1,\n  \"name\": \"Renamed\",\n"));
    assert_eq!(serde_json::from_str::<Value>(&text).unwrap(), edited);
}

#[test]
fn the_schema_url_is_kept_only_if_the_file_had_it() {
    let r = Registry::production();
    let url = "https://schemas.veltrix.dev/v1/pipeline.schema.json";
    let previous = serde_json::to_vec(&pipeline(json!({ "$schema": url }))).unwrap();
    // The editor sends content without it; the file had it, so it stays, first.
    let w = r
        .write(
            PIPELINE,
            Some(&previous),
            &pipeline(json!({ "name": "B" })),
            Upgrade::Keep,
        )
        .unwrap();
    let text = String::from_utf8(w.bytes).unwrap();
    assert!(
        text.starts_with(&format!(
            "{{\n  \"$schema\": \"{url}\",\n  \"schema_version\": 1,"
        )),
        "{text}"
    );
}

#[test]
fn invalid_content_is_never_written() {
    let r = Registry::production();
    let bad = pipeline(
        json!({ "stages": [{ "id": "a", "type": "custom", "commands": ["true"], "timout": "5m" }] }),
    );
    let Err(WriteError::Invalid(findings)) = r.write(PIPELINE, None, &bad, Upgrade::Allow) else {
        panic!("written");
    };
    assert_eq!(
        findings[0].message,
        "Unknown field `timout`. Did you mean `timeout`?"
    );
    assert!(matches!(
        r.write(".veltrix/notes.json", None, &json!({}), Upgrade::Keep),
        Err(WriteError::Invalid(f)) if f[0].rule == "S:file"
    ));
}

#[test]
fn older_versions_are_read_and_upgraded_in_memory() {
    let r = fake_v2();
    assert_eq!(r.newest(Kind::Pipeline), 2);
    assert_eq!(r.newest(Kind::Project), 1);
    let v1 = serde_json::to_vec(&pipeline(json!({ "concurrency": "skip" }))).unwrap();
    let current = r.read(PIPELINE, &v1).unwrap();
    assert_eq!(current["schema_version"], 2);
    assert_eq!(current["overlap"], "skip");
    assert!(current.get("concurrency").is_none());
    // Each version is checked against its own schema.
    let v1_with_v2_field = serde_json::to_vec(&pipeline(json!({ "overlap": "skip" }))).unwrap();
    assert!(r.read(PIPELINE, &v1_with_v2_field).is_err());
    // Newer than this registry: G002, naming what it reads.
    let v3 = serde_json::to_vec(&pipeline(json!({ "schema_version": 3 }))).unwrap();
    let f = r.read(PIPELINE, &v3).unwrap_err();
    assert_eq!(f[0].rule, "G002");
    assert!(f[0].message.contains("reads up to 2"), "{}", f[0].message);
}

#[test]
fn every_example_upgrades_to_a_valid_newer_version() {
    // §4.2 rule 3: upgraders are total.
    let r = fake_v2();
    for name in ["laravel", "nextjs", "vite-spa"] {
        let v1 = example(&format!("{name}/pipeline.json"));
        let current = r.read(PIPELINE, &v1).unwrap();
        assert!(r.validate(PIPELINE, &current).is_empty(), "{name}");
    }
}

#[test]
fn a_change_is_written_at_the_files_version_when_it_fits() {
    let r = fake_v2();
    let previous = serde_json::to_vec(&pipeline(json!({}))).unwrap();
    let mut current = r.read(PIPELINE, &previous).unwrap();
    current["name"] = json!("Renamed");
    let w = r
        .write(PIPELINE, Some(&previous), &current, Upgrade::Keep)
        .unwrap();
    assert_eq!(w.version, 1);
    let written: Value = serde_json::from_slice(&w.bytes).unwrap();
    assert_eq!(written["schema_version"], 1);
    assert_eq!(written["name"], "Renamed");
    // A new file starts at the newest version.
    assert_eq!(
        r.write(PIPELINE, None, &current, Upgrade::Keep)
            .unwrap()
            .version,
        2
    );
}

#[test]
fn a_change_that_needs_a_newer_version_asks_first() {
    let r = fake_v2();
    let previous = serde_json::to_vec(&pipeline(
        json!({ "$schema": "https://schemas.veltrix.dev/v1/pipeline.schema.json" }),
    ))
    .unwrap();
    let mut current = r.read(PIPELINE, &previous).unwrap();
    current["matrix"] = json!({ "php": ["8.3", "8.4"] });
    let Err(WriteError::NeedsUpgrade {
        from,
        to,
        since,
        fields,
        message,
        ..
    }) = r.write(PIPELINE, Some(&previous), &current, Upgrade::Keep)
    else {
        panic!("written without asking");
    };
    assert_eq!((from, to, since.as_str()), (1, 2, "1.4"));
    assert_eq!(fields, ["/matrix"]);
    assert_eq!(
        message,
        "Using `matrix` upgrades pipeline.json to version 2. VELTRIX older than 1.4 won't be able to run this commit."
    );
    // With the user's agreement it is written at version 2, and the schema URL follows.
    let w = r
        .write(PIPELINE, Some(&previous), &current, Upgrade::Allow)
        .unwrap();
    assert_eq!(w.version, 2);
    let written: Value = serde_json::from_slice(&w.bytes).unwrap();
    assert_eq!(written["schema_version"], 2);
    assert_eq!(
        written["$schema"],
        "https://schemas.veltrix.dev/v2/pipeline.schema.json"
    );
    assert!(r.read(PIPELINE, &w.bytes).is_ok());
}

#[test]
fn templates_lock_is_always_written_at_the_newest_version() {
    let r = fake_v2();
    let path = ".veltrix/templates.lock";
    let previous = example("laravel/templates.lock");
    let mut current = r.read(path, &previous).unwrap();
    current["templates"][0]["version"] = json!("1.0.1");
    let w = r
        .write(path, Some(&previous), &current, Upgrade::Keep)
        .unwrap();
    assert_eq!(w.version, 2);
}

#[test]
fn upgrading_everything_rewrites_only_older_files() {
    let r = fake_v2();
    let mut files = BTreeMap::new();
    files.insert(
        PIPELINE.to_owned(),
        serde_json::to_vec(&pipeline(json!({ "concurrency": "queue" }))).unwrap(),
    );
    files.insert(
        ".veltrix/project.json".to_owned(),
        example("laravel/project.json"),
    );
    files.insert(
        ".veltrix/ui/pipeline.layout.json".to_owned(),
        b"{}".to_vec(),
    );
    let out = r.upgrade_all(&files).unwrap();
    assert_eq!(out.keys().collect::<Vec<_>>(), [PIPELINE]);
    let written: Value = serde_json::from_slice(&out[PIPELINE]).unwrap();
    assert_eq!(written["schema_version"], 2);
    assert_eq!(written["overlap"], "queue");
    // Nothing to do when everything is current; an unreadable file stops it.
    assert!(
        Registry::production()
            .upgrade_all(&files)
            .unwrap()
            .is_empty()
    );
    files.insert(PIPELINE.to_owned(), b"{".to_vec());
    assert!(r.upgrade_all(&files).is_err());
}

#[test]
fn schema_urls_are_retargeted() {
    assert_eq!(
        retarget("https://schemas.veltrix.dev/v1/pipeline.schema.json", 2),
        "https://schemas.veltrix.dev/v2/pipeline.schema.json"
    );
    assert_eq!(
        retarget("https://example.com/vendor/x.json", 2),
        "https://example.com/vendor/x.json"
    );
}
