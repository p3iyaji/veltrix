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

fn app(t: &TempDir, name: &str, package: Value) -> std::path::PathBuf {
    let r = t.path().join(name);
    write(&r, "package.json", &package.to_string());
    write(&r, "package-lock.json", "{}");
    r
}

fn value<'a>(v: &'a Value, key: &str) -> &'a Value {
    &v["fields"][key]["value"]
}

#[test]
fn a_real_test_script_and_the_tools_are_found() {
    let t = TempDir::new("q-full");
    let r = app(
        &t,
        "app",
        json!({
            "scripts": { "start": "node server.js", "test": "vitest run", "lint": "eslint .", "typecheck": "tsc -p ." },
            "dependencies": { "express": "*" },
            "devDependencies": { "vitest": "*", "typescript": "*", "@playwright/test": "*" }
        }),
    );
    write(&r, "tsconfig.json", "{}");
    let v = discover(&r);
    assert_eq!(value(&v, "tests.script"), "test");
    assert_eq!(value(&v, "tests.framework"), "vitest");
    assert_eq!(value(&v, "quality.lint"), "lint");
    assert_eq!(
        value(&v, "quality.typecheck"),
        "typecheck",
        "the script wins over tsc"
    );
    let notes: Vec<&str> = v["warnings"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|w| w["message"].as_str())
        .collect();
    assert!(
        notes
            .iter()
            .any(|n| n.contains("@playwright/test tests need browsers")),
        "{notes:?}"
    );
}

#[test]
fn npms_placeholder_isnt_a_test_script() {
    let t = TempDir::new("q-placeholder");
    let r = app(
        &t,
        "app",
        json!({
            "scripts": { "start": "node index.js", "test": "echo \"Error: no test specified\" && exit 1" },
            "dependencies": { "express": "*" },
            "devDependencies": { "jest": "*", "typescript": "*" }
        }),
    );
    write(&r, "tsconfig.json", "{}");
    let v = discover(&r);
    assert!(v["fields"].get("tests.script").is_none());
    assert_eq!(value(&v, "tests.framework"), "jest");
    assert_eq!(v["fields"]["tests.framework"]["confidence"], "medium");
    assert_eq!(value(&v, "quality.typecheck"), "tsc");
    assert!(v["fields"].get("quality.lint").is_none());

    // TypeScript without a tsconfig.json isn't type-checked.
    std::fs::remove_file(r.join("tsconfig.json")).unwrap();
    assert!(discover(&r)["fields"].get("quality.typecheck").is_none());
}
