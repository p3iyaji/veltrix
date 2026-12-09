//! The engine's validation against the example configurations, and the same known-bad cases
//! Ajv rejects in CI (`tools/validate-schemas.mjs`), so the two can't drift apart.
use super::*;
use serde_json::json;

const EXAMPLES: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../schemas/veltrix/v1/examples"
);

/// The example at `rel` (`laravel/pipeline.json`) and its `.veltrix/` path.
fn example(rel: &str) -> (String, Value) {
    let bytes = std::fs::read(format!("{EXAMPLES}/{rel}")).unwrap();
    let path = format!(".veltrix/{}", rel.split_once('/').unwrap().1);
    (path, serde_json::from_slice(&bytes).unwrap())
}

fn rules(path: &str, v: &Value) -> Vec<String> {
    validate(path, v).into_iter().map(|f| f.rule).collect()
}

#[test]
fn every_example_is_valid() {
    let mut seen = 0;
    for app in ["laravel", "nextjs", "vite-spa"] {
        let dir = std::path::Path::new(EXAMPLES).join(app);
        let mut stack = vec![dir.clone()];
        while let Some(d) = stack.pop() {
            for entry in std::fs::read_dir(&d).unwrap() {
                let p = entry.unwrap().path();
                if p.is_dir() {
                    stack.push(p);
                    continue;
                }
                let rel = p
                    .strip_prefix(&dir)
                    .unwrap()
                    .to_string_lossy()
                    .replace('\\', "/");
                let path = format!(".veltrix/{rel}");
                let got = load(&path, &std::fs::read(&p).unwrap());
                assert!(got.is_ok(), "{app}/{rel}: {:?}", got.err());
                seen += 1;
            }
        }
    }
    assert!(seen >= 13, "{seen}");
}

#[test]
fn the_same_bad_cases_as_ajv_are_rejected() {
    type Mutation = fn(&mut Value);
    let cases: &[(&str, &str, Mutation)] = &[
        ("unknown stage field", "laravel/pipeline.json", |p| {
            p["stages"][0]["bogus"] = json!(1)
        }),
        ("commands on image_build", "laravel/pipeline.json", |p| {
            p["stages"][4]["commands"] = json!(["x"])
        }),
        ("bad duration", "laravel/pipeline.json", |p| {
            p["stages"][3]["timeout"] = json!("20 minutes")
        }),
        ("remote runner in v1", "laravel/pipeline.json", |p| {
            p["defaults"]["runner"] = json!("remote")
        }),
        ("unknown stage type", "laravel/pipeline.json", |p| {
            p["stages"][1]["type"] = json!("teleport")
        }),
        ("bad cron", "laravel/pipeline.json", |p| {
            p["triggers"]
                .as_array_mut()
                .unwrap()
                .push(json!({ "type": "schedule", "cron": "every day" }));
        }),
        ("laravel app typed static", "laravel/project.json", |p| {
            p["app"]["type"] = json!("static")
        }),
        (
            "server app without web process",
            "laravel/project.json",
            |p| {
                p["processes"].as_object_mut().unwrap().remove("web");
            },
        ),
        (
            "static app with web process",
            "vite-spa/project.json",
            |p| p["processes"] = json!({ "web": { "port": 80 } }),
        ),
        (
            "command as a string, not argv",
            "laravel/project.json",
            |p| {
                p["processes"]["workers"][0]["command"] = json!("php artisan queue:work");
            },
        ),
        (
            "production targeting local",
            "laravel/environments/production.json",
            |p| p["target"] = json!("local"),
        ),
        (
            "lowercase variable name",
            "laravel/environments/production.json",
            |p| p["variables"]["db_host"] = json!("x"),
        ),
        (
            "secret value in config",
            "laravel/environments/production.json",
            |p| p["secrets"][0]["value"] = json!("s3cret"),
        ),
        (
            "invalid domain",
            "laravel/environments/production.json",
            |p| p["domains"][0]["host"] = json!("Not A Host"),
        ),
        ("python runtime in MVP", "laravel/dependencies.json", |p| {
            p["runtimes"]["python"] = json!({ "selected": "3.12" })
        }),
        ("future schema_version", "laravel/project.json", |p| {
            p["schema_version"] = json!(2)
        }),
        ("absolute dockerfile path", "laravel/project.json", |p| {
            p["build"]["dockerfile"] = json!("/etc/Dockerfile")
        }),
        ("backslash dockerfile path", "laravel/project.json", |p| {
            p["build"]["dockerfile"] = json!("\\server\\Dockerfile")
        }),
        (
            "drive-letter dockerfile path",
            "laravel/project.json",
            |p| p["build"]["dockerfile"] = json!("C:Dockerfile"),
        ),
        ("duration without a number", "laravel/pipeline.json", |p| {
            p["stages"][3]["timeout"] = json!("h")
        }),
        ("duration units twice", "laravel/pipeline.json", |p| {
            p["stages"][3]["timeout"] = json!("1h1h")
        }),
        (
            "domain over 253 characters",
            "laravel/environments/production.json",
            |p| {
                p["domains"][0]["host"] = json!(format!(
                    "{}{}.com",
                    format!("{}.", "a".repeat(63)).repeat(3),
                    "a".repeat(62)
                ));
            },
        ),
    ];
    for (name, file, mutate) in cases {
        let (path, mut v) = example(file);
        assert!(
            validate(&path, &v).is_empty(),
            "{name}: the example itself fails"
        );
        mutate(&mut v);
        assert!(!validate(&path, &v).is_empty(), "{name}: was accepted");
    }
}

#[test]
fn unknown_fields_suggest_the_closest_name() {
    let (path, mut v) = example("laravel/pipeline.json");
    let stage = v["stages"][3].as_object_mut().unwrap();
    let timeout = stage.remove("timeout").unwrap_or(json!("20m"));
    stage.insert("timout".into(), timeout);
    let f = validate(&path, &v);
    let unknown: Vec<&Finding> = f
        .iter()
        .filter(|f| f.rule == "S:unevaluatedProperties")
        .collect();
    assert_eq!(unknown.len(), 1, "{f:?}");
    assert_eq!(unknown[0].pointer, "/stages/3/timout");
    assert_eq!(
        unknown[0].message,
        "Unknown field `timout`. Did you mean `timeout`?"
    );
    assert_eq!(
        unknown[0].fix,
        Some(json!({ "kind": "rename", "pointer": "/stages/3/timout", "to": "timeout" }))
    );
    // Nothing close: no suggestion.
    let (path, mut v) = example("laravel/project.json");
    v["zebra"] = json!(1);
    let f = validate(&path, &v);
    assert_eq!(f[0].rule, "S:additionalProperties");
    assert_eq!(f[0].message, "Unknown field `zebra`.");
    assert_eq!(f[0].fix, None);
}

#[test]
fn findings_are_in_plain_language() {
    let (path, mut v) = example("laravel/project.json");
    v.as_object_mut().unwrap().remove("name");
    let f = validate(&path, &v);
    assert_eq!(
        (f[0].rule.as_str(), f[0].pointer.as_str()),
        ("S:required", "/name")
    );
    assert_eq!(f[0].message, "`name` is required.");
    let (path, mut v) = example("laravel/pipeline.json");
    v["stages"][3]["timeout"] = json!("20 minutes");
    let f = validate(&path, &v);
    assert!(
        f.iter()
            .any(|f| f.rule == "S:pattern" && f.pointer == "/stages/3/timeout"),
        "{f:?}"
    );
}

#[test]
fn a_newer_schema_version_says_to_update() {
    let (path, mut v) = example("laravel/project.json");
    v["schema_version"] = json!(2);
    v["new_in_v2"] = json!(true);
    let f = validate(&path, &v);
    assert_eq!(rules(&path, &v), ["G002"]);
    assert!(f[0].message.contains("update VELTRIX"));
}

#[test]
fn files_are_known_by_their_path() {
    assert_eq!(Kind::of(".veltrix/project.json"), Some(Kind::Project));
    assert_eq!(
        Kind::of(".veltrix/environments/staging.json"),
        Some(Kind::Environment)
    );
    assert_eq!(
        Kind::of(".veltrix/templates.lock"),
        Some(Kind::TemplatesLock)
    );
    for not in [
        ".veltrix/ui/pipeline.layout.json",
        ".veltrix/environments/a/b.json",
        "project.json",
        ".veltrix/environments/.json",
    ] {
        assert_eq!(Kind::of(not), None, "{not}");
    }
    assert_eq!(rules(".veltrix/notes.json", &json!({})), ["S:file"]);
    // load: strict JSON first.
    let err = load(".veltrix/project.json", br#"{"a": 1, "a": 2}"#).unwrap_err();
    assert_eq!(err[0].rule, "G003");
}

#[test]
fn edit_distance() {
    assert_eq!(edits("timout", "timeout"), 1);
    assert_eq!(edits("", "abc"), 3);
    assert_eq!(
        closest("dpends_on", &["depends_on".into(), "description".into()]).as_deref(),
        Some("depends_on")
    );
    assert_eq!(closest("ab", &["xy".into()]), None);
}

#[test]
fn every_example_fits_the_generated_types() {
    use crate::config::types;
    for app in ["laravel", "nextjs", "vite-spa"] {
        let read = |rel: &str| example(&format!("{app}/{rel}")).1;
        let check = |rel: &str, back: Value| {
            // The types keep everything the file says (defaults may be added).
            let orig = read(rel);
            let mut orig = orig;
            orig.as_object_mut().unwrap().remove("$schema");
            assert!(keeps(&back, &orig), "{app}/{rel}: {back:#}");
        };
        let p: types::Project = serde_json::from_value(read("project.json")).unwrap();
        check("project.json", serde_json::to_value(&p).unwrap());
        let d: types::Dependencies = serde_json::from_value(read("dependencies.json")).unwrap();
        check("dependencies.json", serde_json::to_value(&d).unwrap());
        let pl: types::Pipeline = serde_json::from_value(read("pipeline.json")).unwrap();
        check("pipeline.json", serde_json::to_value(&pl).unwrap());
        for entry in std::fs::read_dir(format!("{EXAMPLES}/{app}/environments")).unwrap() {
            let name = entry.unwrap().file_name().to_string_lossy().into_owned();
            let e: types::Environment =
                serde_json::from_value(read(&format!("environments/{name}"))).unwrap();
            check(
                &format!("environments/{name}"),
                serde_json::to_value(&e).unwrap(),
            );
        }
        if std::path::Path::new(&format!("{EXAMPLES}/{app}/templates.lock")).exists() {
            let t: types::TemplatesLock = serde_json::from_value(read("templates.lock")).unwrap();
            check("templates.lock", serde_json::to_value(&t).unwrap());
        }
    }
}

/// Whether `back` holds everything in `orig` (it may hold more: filled-in defaults).
fn keeps(back: &Value, orig: &Value) -> bool {
    match (back, orig) {
        (Value::Object(b), Value::Object(o)) => o
            .iter()
            .all(|(k, v)| b.get(k).is_some_and(|bv| keeps(bv, v))),
        (Value::Array(b), Value::Array(o)) => {
            b.len() == o.len() && b.iter().zip(o).all(|(x, y)| keeps(x, y))
        }
        _ => back == orig,
    }
}
