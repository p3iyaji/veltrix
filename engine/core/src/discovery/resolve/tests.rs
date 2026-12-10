use std::path::{Path, PathBuf};

use serde_json::json;

use super::*;
use crate::discovery::detectors::{DETECTOR_TIME, built_in, run};
use crate::discovery::index::{Limits, index};
use crate::discovery::parsers::Parsers;
use crate::test_support::TempDir;

fn write(root: &Path, path: &str, text: &str) {
    let p = root.join(path);
    std::fs::create_dir_all(p.parent().unwrap()).unwrap();
    std::fs::write(p, text).unwrap();
}

/// An index of a project with these files.
fn project(t: &TempDir, files: &[(&str, &str)]) -> Index {
    let r = t.path().join("p");
    std::fs::create_dir_all(&r).unwrap();
    for (p, text) in files {
        write(&r, p, text);
    }
    index(&r, &r, &Limits::default()).unwrap()
}

fn fact(key: &str, value: Value, file: Option<&str>, confidence: Confidence) -> Fact {
    Fact {
        fact: key.into(),
        value,
        file: file.map(str::to_owned),
        pointer: None,
        line: Some(1),
        detector: "test.d@1.0.0".into(),
        confidence,
    }
}

fn catalogue() -> BTreeMap<String, Subject> {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../schemas/catalogue/v1/examples/bundle/runtimes");
    ["php", "node"]
        .into_iter()
        .map(|l| {
            let v: Value =
                serde_json::from_slice(&std::fs::read(dir.join(format!("{l}.json"))).unwrap())
                    .unwrap();
            (l.to_owned(), Subject::from_catalogue(&v).unwrap())
        })
        .collect()
}

fn resolved(
    i: &Index,
    facts: &[Fact],
    previous: &BTreeMap<String, Value>,
    cat: Option<&BTreeMap<String, Subject>>,
) -> Profile {
    resolve(&Input {
        facts,
        index: i,
        previous,
        runtimes: cat,
    })
}

const NONE: &BTreeMap<String, Value> = &BTreeMap::new();

#[test]
fn a_lock_file_outranks_a_manifest_and_the_disagreement_lowers_confidence() {
    let t = TempDir::new("resolve-precedence");
    let i = project(
        &t,
        &[
            ("composer.json", "{}"),
            ("composer.lock", "{}"),
            ("config/app.php", "<?php"),
        ],
    );
    let facts = [
        fact(
            "framework.version",
            json!("12.3.0"),
            Some("composer.lock"),
            Confidence::High,
        ),
        fact(
            "framework.version",
            json!("12.0.0"),
            Some("composer.json"),
            Confidence::High,
        ),
        fact(
            "framework.version",
            json!("11"),
            Some("config/app.php"),
            Confidence::Low,
        ),
    ];
    let f = field(
        "framework.version",
        &i,
        &facts.iter().collect::<Vec<_>>(),
        None,
    );
    assert_eq!(f.value, Some(json!("12.3.0")));
    assert_eq!(
        (f.provenance, f.confidence),
        (Provenance::Lock, Confidence::Medium)
    );
    assert_eq!(
        f.candidates
            .iter()
            .map(|c| c.provenance)
            .collect::<Vec<_>>(),
        [Provenance::Lock, Provenance::Manifest, Provenance::Inferred]
    );
    assert!(!f.requires_confirmation, "not a production field");
    assert_eq!(f.json()["provenance"], "detected");
    // Agreeing sources merge into one candidate.
    let same = [
        fact("x", json!("a"), Some("composer.json"), Confidence::Medium),
        fact("x", json!("a"), Some("composer.lock"), Confidence::High),
    ];
    let f = field("x", &i, &same.iter().collect::<Vec<_>>(), None);
    assert_eq!(
        (f.value, f.confidence, f.sources.len()),
        (Some(json!("a")), Confidence::High, 2)
    );
    assert!(f.candidates.is_empty());
}

#[test]
fn equal_rank_disagreements_give_candidates_to_confirm() {
    let t = TempDir::new("resolve-conflict");
    let i = project(&t, &[("compose.yaml", ""), ("Dockerfile", "")]);
    let facts = [
        fact(
            "web.port",
            json!(8080),
            Some("compose.yaml"),
            Confidence::Medium,
        ),
        fact(
            "web.port",
            json!(9000),
            Some("Dockerfile"),
            Confidence::Medium,
        ),
    ];
    let f = field("web.port", &i, &facts.iter().collect::<Vec<_>>(), None);
    assert_eq!(f.value, None);
    assert_eq!(f.candidates.len(), 2);
    assert!(f.requires_confirmation);
    assert_eq!(f.reasons[0], "2 sources disagree: 8080, 9000");
}

#[test]
fn confirmed_values_stand_and_uncertain_production_values_are_asked() {
    let t = TempDir::new("resolve-confirm");
    let i = project(
        &t,
        &[
            ("config/queue.php", "<?php"),
            (".env.example", "QUEUE=redis"),
        ],
    );
    let detected = [fact(
        "processes.queue",
        json!("redis"),
        Some("config/queue.php"),
        Confidence::High,
    )];
    let previous: BTreeMap<String, Value> =
        [("processes.queue".to_owned(), json!("database"))].into();
    let f = field(
        "processes.queue",
        &i,
        &detected.iter().collect::<Vec<_>>(),
        previous.get("processes.queue"),
    );
    assert_eq!(
        (f.value.clone(), f.provenance, f.requires_confirmation),
        (Some(json!("database")), Provenance::User, false)
    );
    assert_eq!(
        f.candidates[0].value, "redis",
        "the detected value is shown, not applied"
    );

    let low = [fact(
        "processes.scheduler",
        json!(true),
        Some("config/queue.php"),
        Confidence::Medium,
    )];
    let f = field(
        "processes.scheduler",
        &i,
        &low.iter().collect::<Vec<_>>(),
        None,
    );
    assert!(f.requires_confirmation);
    assert_eq!(f.reasons, ["it affects production and isn't certain"]);
    let f = field("ui.theme", &i, &low.iter().collect::<Vec<_>>(), None);
    assert!(!f.requires_confirmation, "not a production field");

    let env = [fact(
        "mail.driver",
        json!("smtp"),
        Some(".env.example"),
        Confidence::High,
    )];
    let f = field("mail.driver", &i, &env.iter().collect::<Vec<_>>(), None);
    assert!(f.requires_confirmation);
    assert!(f.reasons[0].contains("env example"));
}

#[test]
fn php_constraints_and_the_platform_pin_select_a_version() {
    let t = TempDir::new("resolve-php");
    let i = project(&t, &[("composer.json", "{}")]);
    let facts = [
        fact(
            "runtime.php.constraint",
            json!("^8.3"),
            Some("composer.json"),
            Confidence::High,
        ),
        fact(
            "runtime.php.platform",
            json!("8.3.12"),
            Some("composer.json"),
            Confidence::High,
        ),
    ];
    let cat = catalogue();
    let p = resolved(&i, &facts, NONE, Some(&cat));
    assert_eq!(p.fields["app.language"].value, Some(json!("php")));
    assert_eq!(p.fields["app.type"].value, Some(json!("server")));
    assert_eq!(
        p.fields["runtime.php.constraint"].value,
        Some(json!("^8.3"))
    );
    assert_eq!(p.fields["runtime.php.pin"].value, Some(json!("8.3.12")));
    let sel = &p.fields["runtime.php.selected"];
    assert_eq!(
        (sel.value.clone(), sel.provenance),
        (Some(json!("8.3")), Provenance::Manifest)
    );
    assert!(
        p.requires_confirmation().is_empty(),
        "{:?}",
        p.requires_confirmation()
    );

    // Without a pin, the catalogue picks its recommended line within the constraint.
    let p = resolved(&i, &facts[..1], NONE, Some(&cat));
    assert_eq!(p.fields["runtime.php.selected"].value, Some(json!("8.4")));
    assert_eq!(
        p.fields["runtime.php.selected"].provenance,
        Provenance::Default
    );

    // Without a catalogue, the version stays open.
    let p = resolved(&i, &facts, NONE, None);
    let sel = &p.fields["runtime.php.selected"];
    assert_eq!(sel.value, None);
    assert!(sel.requires_confirmation);
    assert_eq!(
        p.notes,
        ["No catalogue is installed: the PHP version isn't selected."]
    );
}

#[test]
fn node_constraints_are_intersected_and_conflicts_are_shown() {
    let t = TempDir::new("resolve-node");
    let i = project(
        &t,
        &[("package.json", "{}"), (".nvmrc", "22"), ("Dockerfile", "")],
    );
    let cat = catalogue();
    let facts = [
        fact(
            "runtime.node.constraint",
            json!(">=20"),
            Some("package.json"),
            Confidence::High,
        ),
        fact(
            "runtime.node.constraint",
            json!("<25"),
            Some("Dockerfile"),
            Confidence::Medium,
        ),
        fact(
            "runtime.node.version_file",
            json!("v22.11.0"),
            Some(".nvmrc"),
            Confidence::High,
        ),
    ];
    let p = resolved(&i, &facts, NONE, Some(&cat));
    let c = &p.fields["runtime.node.constraint"];
    assert_eq!(c.value, Some(json!("<25 >=20")));
    assert_eq!(
        (c.provenance, c.confidence, c.sources.len()),
        (Provenance::Manifest, Confidence::Medium, 2)
    );
    assert_eq!(p.fields["runtime.node.pin"].value, Some(json!("22.11.0")));
    assert_eq!(p.fields["runtime.node.selected"].value, Some(json!("22")));

    // Constraints that can't all hold.
    let clash = [
        fact(
            "runtime.node.constraint",
            json!(">=24"),
            Some("package.json"),
            Confidence::High,
        ),
        fact(
            "runtime.node.constraint",
            json!("<22"),
            Some("Dockerfile"),
            Confidence::Medium,
        ),
    ];
    let p = resolved(&i, &clash, NONE, Some(&cat));
    let c = &p.fields["runtime.node.constraint"];
    assert_eq!(c.value, None);
    assert!(c.requires_confirmation);
    assert_eq!(
        c.reasons,
        ["the Node.js constraints can't all hold: <22, >=24"]
    );

    // A pin outside the constraint.
    let off = [
        fact(
            "runtime.node.constraint",
            json!(">=24"),
            Some("package.json"),
            Confidence::High,
        ),
        fact(
            "runtime.node.version_file",
            json!("22"),
            Some(".nvmrc"),
            Confidence::High,
        ),
    ];
    let p = resolved(&i, &off, NONE, Some(&cat));
    let pin = &p.fields["runtime.node.pin"];
    assert_eq!(pin.value, None);
    assert_eq!(pin.reasons, ["Node.js 22 doesn't satisfy >=24"]);

    // An alias isn't a pin.
    let alias = [fact(
        "runtime.node.version_file",
        json!("lts/*"),
        Some(".nvmrc"),
        Confidence::High,
    )];
    let p = resolved(&i, &alias, NONE, Some(&cat));
    assert!(!p.fields.contains_key("runtime.node.pin"));
    assert_eq!(
        p.fields["runtime.node.selected"].value,
        Some(json!("24")),
        "the catalogue's recommended line"
    );
}

#[test]
fn the_language_follows_the_manifests_and_the_framework() {
    let t = TempDir::new("resolve-lang");
    let both = project(&t, &[("composer.json", "{}"), ("package.json", "{}")]);
    let laravel = [fact(
        "framework",
        json!("laravel"),
        Some("composer.json"),
        Confidence::High,
    )];
    let p = resolved(&both, &laravel, NONE, None);
    assert_eq!(p.fields["app.language"].value, Some(json!("php")));
    assert_eq!(
        p.fields["build.frontend_tooling"].value,
        Some(json!("node"))
    );
    assert!(
        p.fields.contains_key("runtime.php.selected")
            && p.fields.contains_key("runtime.node.selected")
    );
    assert_eq!(p.fields["framework"].value, Some(json!("laravel")));

    let next = [fact(
        "framework",
        json!("nextjs"),
        Some("package.json"),
        Confidence::High,
    )];
    assert_eq!(
        resolved(&both, &next, NONE, None).fields["app.language"].value,
        Some(json!("node"))
    );

    let p = resolved(&both, &[], NONE, None);
    let l = &p.fields["app.language"];
    assert_eq!(l.value, None);
    assert_eq!(
        l.candidates
            .iter()
            .map(|c| c.value.clone())
            .collect::<Vec<_>>(),
        [json!("php"), json!("node")]
    );
    assert!(p.requires_confirmation().contains(&"app.language"));

    let t2 = TempDir::new("resolve-lang-none");
    let empty = project(&t2, &[("README.md", "")]);
    assert!(resolved(&empty, &[], NONE, None).fields["app.language"].requires_confirmation);
    let previous: BTreeMap<String, Value> = [("app.language".to_owned(), json!("node"))].into();
    assert_eq!(
        resolved(&both, &[], &previous, None).fields["app.language"].provenance,
        Provenance::User
    );
}

#[test]
fn other_fact_keys_become_fields_and_the_profile_serialises() {
    let t = TempDir::new("resolve-generic");
    let i = project(&t, &[("composer.json", "{}"), ("compose.yaml", "")]);
    let facts = [fact(
        "services.db.engine",
        json!("mysql"),
        Some("compose.yaml"),
        Confidence::Medium,
    )];
    let p = resolved(&i, &facts, NONE, None);
    let j = p.json();
    assert_eq!(j["fields"]["services.db.engine"]["value"], "mysql");
    assert_eq!(j["fields"]["services.db.engine"]["provenance"], "inferred");
    assert_eq!(
        j["fields"]["services.db.engine"]["because"][0]["source"]["file"],
        "compose.yaml"
    );
    assert!(
        j["requires_confirmation"]
            .as_array()
            .unwrap()
            .contains(&json!("services.db.engine"))
    );
}

#[test]
fn the_core_pack_resolves_a_real_project() {
    let t = TempDir::new("resolve-e2e");
    let i = project(
        &t,
        &[
            (
                "composer.json",
                r#"{"require":{"php":"^8.3","laravel/framework":"^12.0"}}"#,
            ),
            ("package.json", r#"{"engines":{"node":">=20"}}"#),
            (".nvmrc", "22\n"),
        ],
    );
    let found = run(&i, &built_in().unwrap(), &Parsers::default(), DETECTOR_TIME);
    let cat = catalogue();
    let p = resolved(&i, &found.facts, NONE, Some(&cat));
    assert_eq!(
        p.fields["runtime.php.constraint"].value,
        Some(json!("^8.3"))
    );
    assert_eq!(p.fields["runtime.php.selected"].value, Some(json!("8.4")));
    assert_eq!(p.fields["runtime.node.selected"].value, Some(json!("22")));
    // No framework pack yet: both manifests, so the language is asked.
    assert!(p.requires_confirmation().contains(&"app.language"));
}
