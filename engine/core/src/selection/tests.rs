//! Table-driven selection cases per runtime (Catalogue Spec §18.1), on the example bundle's
//! runtime and service files and on small catalogues made here.
use super::*;
use serde_json::json;

const EXAMPLE: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../schemas/catalogue/v1/examples/bundle/"
);

fn example(file: &str) -> Subject {
    let text = std::fs::read_to_string(format!("{EXAMPLE}{file}")).unwrap();
    Subject::from_catalogue(&serde_json::from_str(&text).unwrap()).unwrap()
}

fn made(id: &str, syntax: &str, granularity: &str, lines: &[(&str, &str, bool)]) -> Subject {
    let versions: Vec<Value> = lines
        .iter()
        .map(|(v, status, rec)| {
            let patch = if granularity == "major" {
                format!("{v}.3.1")
            } else {
                format!("{v}.7")
            };
            json!({ "version": v, "latest_patch": patch, "status": status, "recommended": rec })
        })
        .collect();
    Subject::from_catalogue(&json!({
        "id": id, "constraint_syntax": syntax, "granularity": granularity, "versions": versions
    }))
    .unwrap()
}

fn s(text: &str, source: &str) -> Sourced {
    Sourced {
        text: text.into(),
        source: source.into(),
    }
}

fn req(constraints: &[(&str, &str)], pins: &[(&str, &str)]) -> Request {
    Request {
        constraints: constraints.iter().map(|(t, f)| s(t, f)).collect(),
        pins: pins.iter().map(|(t, f)| s(t, f)).collect(),
        hint: None,
    }
}

/// (constraints, pins, expected line), each input as (text, source).
type Case<'a> = (&'a [(&'a str, &'a str)], &'a [(&'a str, &'a str)], &'a str);

fn line(subject: &Subject, r: &Request) -> String {
    select(subject, r).unwrap().line
}

#[test]
fn php_from_the_example_catalogue() {
    let php = example("runtimes/php.json");
    // [constraints], [pins] → line
    let cases: &[Case<'_>] = &[
        (&[], &[], "8.4"),
        (&[("^8.2", "composer.json require.php")], &[], "8.4"),
        (&[(">=8.1 <8.4", "composer.json require.php")], &[], "8.3"),
        (
            &[("^8.2", "composer.json require.php")],
            &[("8.3.10", "config.platform.php")],
            "8.3",
        ),
        (
            &[("~8.3.0", "composer.lock: laravel/framework")],
            &[],
            "8.3",
        ),
        (
            &[
                ("8.4.*", "composer.json require.php"),
                ("^8.0", "composer.lock: symfony/console"),
            ],
            &[],
            "8.4",
        ),
    ];
    for (constraints, pins, want) in cases {
        assert_eq!(
            line(&php, &req(constraints, pins)),
            *want,
            "{constraints:?} {pins:?}"
        );
    }
    // 8.3 is security-only.
    let sel = select(&php, &req(&[("~8.3.0", "composer.json")], &[])).unwrap();
    assert_eq!(sel.warnings, [Warning::SecurityOnly { line: "8.3".into() }]);
    assert_eq!(sel.latest_patch.as_deref(), Some("8.3.28"));
    // >=8.4.10 holds for the catalogue's 8.4.15, not for every 8.4 patch.
    let sel = select(
        &php,
        &req(&[(">=8.4.10", "composer.json require.php")], &[]),
    )
    .unwrap();
    assert_eq!(sel.line, "8.4");
    assert_eq!(
        sel.warnings,
        [Warning::PartialLine {
            line: "8.4".into(),
            constraint: s(">=8.4.10", "composer.json require.php")
        }]
    );
}

#[test]
fn conflicts_name_a_minimal_set_with_sources() {
    let php = example("runtimes/php.json");
    let r = req(
        &[
            (">=8.4", "composer.json require.php"),
            ("^8.0", "composer.lock: symfony/console"),
        ],
        &[("8.3.10", "config.platform.php")],
    );
    assert_eq!(
        select(&php, &r),
        Err(Problem::Conflict {
            constraints: vec![
                s(">=8.4", "composer.json require.php"),
                s("8.3.10", "config.platform.php")
            ]
        })
    );
    // Satisfiable, but not by any catalogue line.
    let r = req(
        &[
            (">=8.4.20", "composer.json require.php"),
            ("^8", "composer.lock: a/b"),
        ],
        &[],
    );
    assert_eq!(
        select(&php, &r),
        Err(Problem::NotInCatalogue {
            constraints: vec![s(">=8.4.20", "composer.json require.php")]
        })
    );
    assert!(matches!(
        select(&php, &req(&[("<8.0", "composer.json")], &[])),
        Err(Problem::NotInCatalogue { .. })
    ));
    // Unreadable input says which.
    for (constraints, pins) in [
        (vec![("dev-main", "composer.json require.php")], vec![]),
        (vec![], vec![("latest", "config.platform.php")]),
    ] {
        match select(&php, &req(&constraints, &pins)) {
            Err(Problem::Invalid { constraint, .. }) => {
                assert_eq!(
                    Some(&constraint),
                    constraints
                        .iter()
                        .chain(&pins)
                        .map(|(t, f)| s(t, f))
                        .collect::<Vec<_>>()
                        .first()
                );
            }
            other => panic!("{other:?}"),
        }
    }
}

#[test]
fn node_from_the_example_catalogue() {
    let node = example("runtimes/node.json");
    let cases: &[Case<'_>] = &[
        // FR-27 rule 6: no constraint → the newest active LTS (recommended).
        (&[], &[], "24"),
        (&[(">=20", "package.json engines.node")], &[], "24"),
        (
            &[(">=20", "package.json engines.node")],
            &[("22", ".nvmrc")],
            "22",
        ),
        (&[], &[("v22.11.0", ".node-version")], "22"),
        (&[("^22 || ^24", "package.json engines.node")], &[], "24"),
        (&[("22.x", "package.json engines.node")], &[], "22"),
    ];
    for (constraints, pins, want) in cases {
        assert_eq!(
            line(&node, &req(constraints, pins)),
            *want,
            "{constraints:?} {pins:?}"
        );
    }
    assert_eq!(
        select(
            &node,
            &req(
                &[("<22", "package.json engines.node"), (">=24", "volta.node")],
                &[]
            )
        ),
        Err(Problem::Conflict {
            constraints: vec![
                s("<22", "package.json engines.node"),
                s(">=24", "volta.node")
            ]
        })
    );
    assert!(matches!(
        select(&node, &req(&[("^20", "package.json engines.node")], &[])),
        Err(Problem::NotInCatalogue { .. })
    ));
    assert!(matches!(
        select(&node, &req(&[], &[("lts/iron", ".nvmrc")])),
        Err(Problem::Invalid { .. })
    ));
}

#[test]
fn recommended_then_status_then_newest() {
    // Owner decision 2026-12-09: the recommendation wins over a newer active line.
    let php = made(
        "php",
        "composer",
        "minor",
        &[
            ("8.4", "active", true),
            ("8.5", "active", false),
            ("8.6", "preview", false),
            ("8.3", "security", false),
        ],
    );
    assert_eq!(line(&php, &req(&[], &[])), "8.4");
    assert_eq!(line(&php, &req(&[(">=8.5", "composer.json")], &[])), "8.5");
    assert_eq!(line(&php, &req(&[(">=8.6", "composer.json")], &[])), "8.6");
    assert_eq!(line(&php, &req(&[("<8.4", "composer.json")], &[])), "8.3");
    let node = made(
        "node",
        "npm",
        "major",
        &[
            ("22", "maintenance_lts", false),
            ("24", "active_lts", true),
            ("25", "current", false),
            ("26", "active_lts", false),
        ],
    );
    assert_eq!(line(&node, &req(&[], &[])), "24");
    // Without the recommended line: active LTS before current, then newest.
    assert_eq!(line(&node, &req(&[(">=25", "package.json")], &[])), "26");
    assert_eq!(line(&node, &req(&[("25.x", "package.json")], &[])), "25");
}

#[test]
fn end_of_life_only_when_nothing_else_fits() {
    let php = made(
        "php",
        "composer",
        "minor",
        &[
            ("7.4", "eol", false),
            ("8.0", "eol", false),
            ("8.4", "active", true),
        ],
    );
    assert_eq!(line(&php, &req(&[(">=7.4", "composer.json")], &[])), "8.4");
    let sel = select(&php, &req(&[("^7.4", "composer.json")], &[])).unwrap();
    assert_eq!(sel.line, "7.4");
    assert_eq!(sel.warnings, [Warning::EndOfLife { line: "7.4".into() }]);
    // Among end-of-life lines, the newest.
    assert_eq!(line(&php, &req(&[("<8.1", "composer.json")], &[])), "8.0");
}

#[test]
fn services_use_a_supported_hint() {
    let mysql = example("services/mysql.json");
    let hinted = |h: &str| Request {
        hint: Some(s(h, "compose.yaml services.db.image")),
        ..Request::default()
    };
    assert_eq!(select(&mysql, &hinted("8.4")).unwrap().line, "8.4");
    // 8.0 is end-of-life: noted, and the recommended line is used.
    let sel = select(&mysql, &hinted("8.0")).unwrap();
    assert_eq!(sel.line, "8.4");
    assert_eq!(
        sel.warnings,
        [Warning::HintNotUsed {
            hint: s("8.0", "compose.yaml services.db.image")
        }]
    );
    let mysql = made(
        "mysql",
        "composer",
        "minor",
        &[("8.0", "supported", false), ("8.4", "lts", true)],
    );
    assert_eq!(select(&mysql, &hinted("8.0.39")).unwrap().line, "8.0");
    assert_eq!(select(&mysql, &Request::default()).unwrap().line, "8.4");
    // A hint the constraints exclude isn't used.
    let r = Request {
        constraints: vec![s(">=8.4", "veltrix")],
        ..hinted("8.0")
    };
    assert_eq!(select(&mysql, &r).unwrap().line, "8.4");
    // Services without a latest patch (SQLite) compare by the line.
    let sqlite = example("services/sqlite.json");
    assert_eq!(select(&sqlite, &Request::default()).unwrap().line, "3");
}

#[test]
fn selection_is_a_pure_function() {
    let php = example("runtimes/php.json");
    let r = req(&[("^8.2", "composer.json require.php")], &[]);
    assert_eq!(select(&php, &r), select(&php, &r));
}
