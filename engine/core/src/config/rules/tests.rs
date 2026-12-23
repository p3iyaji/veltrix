use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;

use serde_json::{Value, json};

use super::*;

fn schemas_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../schemas")
}

/// A commit's `.veltrix/` files as JSON (or raw bytes), plus what the context holds.
#[derive(Clone)]
struct Case {
    files: BTreeMap<String, Value>,
    raw: BTreeMap<String, Vec<u8>>,
    repo: BTreeMap<String, Vec<u8>>,
    /// Paths that are symbolic links leading outside the repository.
    links_out: Vec<String>,
    branches: Vec<String>,
    today: String,
    newest: String,
    for_run: bool,
}

impl Case {
    /// An example configuration, with a repository and catalogue that fit it.
    fn example(name: &str) -> Self {
        let dir = schemas_dir().join("veltrix/v1/examples").join(name);
        let mut files = BTreeMap::new();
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
                    let v: Value = serde_json::from_slice(&std::fs::read(&p).unwrap()).unwrap();
                    files.insert(format!(".veltrix/{rel}"), v);
                }
            }
        }
        // The repository each example passes in (schemas/veltrix/tests/bases.json).
        let repo = bases()["repos"][name]
            .as_object()
            .unwrap()
            .iter()
            .map(|(p, v)| (p.clone(), v.as_str().unwrap().as_bytes().to_vec()))
            .collect();
        Self {
            files,
            raw: BTreeMap::new(),
            repo,
            links_out: Vec::new(),
            branches: vec!["main".into()],
            today: "2026-12-09".into(),
            newest: "2026.12.1".into(),
            for_run: true,
        }
    }

    fn file(&mut self, path: &str) -> &mut Value {
        self.files.get_mut(&format!(".veltrix/{path}")).unwrap()
    }

    fn run(&self) -> Report {
        let mut bytes: BTreeMap<String, Vec<u8>> = self
            .files
            .iter()
            .map(|(p, v)| (p.clone(), serde_json::to_vec_pretty(v).unwrap()))
            .collect();
        bytes.extend(self.raw.clone());
        let repo = Fake {
            files: self.repo.clone(),
            links_out: self.links_out.clone(),
        };
        let mut bundle =
            Bundle::from_dir(&schemas_dir().join("catalogue/v1/examples/bundle")).unwrap();
        // The examples name catalogue 2026.11.1; the example bundle stands in for it.
        bundle.version = "2026.11.1".into();
        let catalogue = Catalogue {
            newest: self.newest.clone(),
            named: Some(bundle),
        };
        let ctx = Context {
            repo: Some(&repo),
            catalogue: Some(&catalogue),
            branches: Some(&self.branches),
            today: self.today.clone(),
            for_run: self.for_run,
        };
        check(&bytes, &ctx)
    }
}

/// A repository in memory.
struct Fake {
    files: BTreeMap<String, Vec<u8>>,
    links_out: Vec<String>,
}

impl Repo for Fake {
    fn read(&self, path: &str) -> Option<Vec<u8>> {
        self.files.get(path).cloned()
    }
    fn exists(&self, path: &str) -> bool {
        self.files.contains_key(path)
            || self
                .files
                .keys()
                .any(|f| f.starts_with(&format!("{path}/")))
    }
    fn outside(&self, path: &str) -> bool {
        self.links_out
            .iter()
            .any(|l| path == l || path.starts_with(&format!("{l}/")))
    }
}

fn rules_of(r: &Report) -> BTreeSet<String> {
    r.findings.iter().map(|f| f.rule.clone()).collect()
}

fn show(r: &Report) -> String {
    r.findings
        .iter()
        .map(|f| format!("{} {} {}: {}", f.rule, f.file, f.pointer, f.message))
        .collect::<Vec<_>>()
        .join("\n")
}

#[test]
fn examples_pass_with_only_their_intended_warnings() {
    for name in ["laravel", "nextjs"] {
        let r = Case::example(name).run();
        assert!(r.findings.is_empty(), "{name}:\n{}", show(&r));
        assert!(r.not_checked.is_empty(), "{name}: {:?}", r.not_checked);
    }
    // The static site relaxes two production defaults on purpose (Config Spec §5.3.1).
    let r = Case::example("vite-spa").run();
    let got: Vec<(&str, &str)> = r
        .findings
        .iter()
        .map(|f| (f.rule.as_str(), f.pointer.as_str()))
        .collect();
    assert_eq!(
        got,
        [
            ("E013", "/policies/tests_not_run"),
            ("E013", "/policies/require_approval"),
        ],
        "{}",
        show(&r)
    );
    assert!(r.passes());
}

type Edit = fn(&mut Case);

/// For each rule, a near miss: a change that looks like a break but isn't.
const NEAR_MISSES: &[(&str, &str, Edit)] = &[
    ("G001", "laravel", |c| {
        c.file("project.json")["build"]["dockerfile"] = json!("docker/../Dockerfile");
        c.repo.insert("Dockerfile".into(), Vec::new());
    }),
    ("G001", "laravel", |c| {
        // A link out that the configuration doesn't use.
        c.links_out.push("storage".into());
    }),
    ("G002", "laravel", |c| {
        c.file("pipeline.json")["schema_version"] = json!(1)
    }),
    ("G003", "laravel", |c| {
        // The same key in different objects.
        c.file("pipeline.json")["stages"][0]["name"] = json!("Install");
    }),
    ("G004", "laravel", |c| {
        let mut text = serde_json::to_vec(&c.files[".veltrix/pipeline.json"]).unwrap();
        text.resize(1024 * 1024, b' ');
        c.raw.insert(".veltrix/pipeline.json".into(), text);
    }),
    ("G005", "laravel", |c| {
        // pipeline.json is only required to start a run.
        c.for_run = false;
        c.files.remove(".veltrix/pipeline.json");
    }),
    ("R001", "laravel", |c| {
        // A worker and a release task may share a name.
        c.file("project.json")["processes"]["workers"][0]["name"] = json!("migrate");
    }),
    ("R002", "nextjs", |_| {}),
    ("R003", "vite-spa", |_| {}),
    ("R004", "nextjs", |_| {}),
    ("R005", "laravel", |c| {
        // A server app needs no build script.
        c.file("project.json")["build"]
            .as_object_mut()
            .unwrap()
            .remove("frontend");
    }),
    ("R006", "laravel", |c| {
        c.file("project.json")["build"]["dockerfile"] = json!("docker/Dockerfile");
        c.repo.insert("docker/Dockerfile".into(), Vec::new());
    }),
    ("R007", "laravel", |c| {
        c.file("project.json")["migrations"] = json!({ "tool": "none" });
    }),
    ("D001", "laravel", |c| {
        c.file("dependencies.json")["runtimes"]["php"]["selected"] = json!("8.4.15")
    }),
    ("D001", "nextjs", |c| {
        // A line satisfies a constraint that part of it meets.
        c.file("dependencies.json")["runtimes"]["node"]["constraint"] = json!(">=22.5 <23");
    }),
    ("D002", "laravel", |c| {
        c.file("dependencies.json")["runtimes"]["php"]["selected"] = json!("8.4.10")
    }),
    ("D003", "nextjs", |c| c.today = "2027-04-30".into()),
    ("D004", "laravel", |c| {
        c.file("dependencies.json")["catalogue_version"] = json!("2026.12.1")
    }),
    ("D005", "laravel", |c| {
        c.file("dependencies.json")["services"][1]["role"] = json!("cache")
    }),
    ("D006", "vite-spa", |_| {}),
    ("D007", "laravel", |c| {
        // Bundled with the selected PHP line.
        c.file("dependencies.json")["php_extensions"]
            .as_array_mut()
            .unwrap()
            .push(json!("mbstring"));
    }),
    ("D008", "laravel", |c| {
        c.repo.insert(
            "composer.json".into(),
            b"{\"require\": {\"php\": \" ^8.3 \"}}".to_vec(),
        );
    }),
    ("D008", "laravel", |c| {
        // A source it can't read isn't checked.
        c.file("dependencies.json")["runtimes"]["php"]["constraint_source"] =
            json!("composer.lock");
    }),
    ("E001", "laravel", |_| {}),
    ("E002", "laravel", |c| {
        c.file("environments/production.json")["secrets"]
            .as_array_mut()
            .unwrap()
            .push(json!({ "name": "APP_KEY_OLD" }));
    }),
    ("E003", "laravel", |c| {
        c.file("environments/production.json")["variables"]["APP_KEYS"] = json!("x")
    }),
    ("E004", "laravel", |_| {}),
    ("E005", "laravel", |_| {}),
    ("E006", "laravel", |_| {}),
    ("E007", "laravel", |c| {
        c.file("dependencies.json")["services"][0]["managed"] = json!(false);
        let env = c.file("environments/production.json");
        env["services"]["mysql"]["connection_secret"] = json!("MAIL_PASSWORD");
    }),
    ("E008", "laravel", |c| {
        c.file("environments/production.json")["deploy"]["method"] = json!("release_directory")
    }),
    ("E009", "laravel", |c| {
        c.file("environments/production.json")["domains"] = json!([])
    }),
    ("E010", "laravel", |c| {
        let env = c.file("environments/staging.json");
        env["kind"] = json!("testing");
        env["proxy"]["tls"] = json!("none");
    }),
    ("E011", "laravel", |_| {}),
    ("E012", "laravel", |_| {}),
    ("E013", "laravel", |c| {
        // Stricter than the defaults; and relaxing staging isn't reported.
        c.file("environments/production.json")["policies"]["destructive_migrations"] =
            json!("block");
        c.file("environments/production.json")["policies"]["vulnerabilities"] =
            json!({ "block_at": "high" });
        c.file("environments/staging.json")["policies"] = json!({ "tests_failed": "ignore" });
    }),
    ("E014", "laravel", |c| {
        let env = c.file("environments/staging.json");
        env["variables"]["APP_URL"] = json!("https://staging.example.com/");
        env["variables"]["BUILD_NUMBER"] = json!("10000000000000000042");
        env["variables"]["GREETING"] = json!("Welcome to the example shop");
        env["variables"]["THEME"] = json!("aaaaaaaaaaaaaaaaaaaaaaaaaaaaaa");
    }),
    ("P001", "laravel", |_| {}),
    ("P002", "laravel", |_| {}),
    ("P003", "laravel", |_| {}),
    ("P004", "laravel", |c| {
        // The runtime gives the image (until packs, owner decision 2026-12-09).
        c.file("pipeline.json")
            .as_object_mut()
            .unwrap()
            .remove("defaults");
    }),
    ("P005", "laravel", |c| {
        c.file("pipeline.json")["stages"][3]["services"]
            .as_array_mut()
            .unwrap()
            .push(json!({ "name": "redis", "image": "catalogue:redis-7.4" }));
    }),
    ("P006", "laravel", |c| {
        c.file("pipeline.json")["stages"][0]["cache"] = json!(["vendor", "vendor-bin"])
    }),
    ("P007", "laravel", |c| {
        c.file("pipeline.json")["stages"][3]["env"]["TEST_API_URL"] = json!("x")
    }),
    ("P008", "laravel", |_| {}),
    ("P009", "laravel", |c| {
        c.file("pipeline.json")["stages"][5]["release_from"] = json!("build")
    }),
    ("P010", "laravel", |_| {}),
    ("P011", "laravel", |_| {}),
    ("P012", "laravel", |_| {}),
    ("P013", "laravel", |c| {
        let pl = c.file("pipeline.json");
        pl["stages"]
            .as_array_mut()
            .unwrap()
            .push(json!({ "id": "build-2", "type": "image_build", "depends_on": ["tests"] }));
        pl["stages"][5]["depends_on"] = json!(["build", "build-2"]);
        pl["stages"][5]["release_from"] = json!("build");
        pl["stages"][7]["release_from"] = json!("build");
    }),
    ("P014", "nextjs", |_| {}),
    ("P015", "laravel", |_| {}),
    ("P016", "vite-spa", |_| {}),
    ("P017", "laravel", |_| {}),
    ("P018", "laravel", |c| {
        c.file("pipeline.json")["stages"][7]["when"] = json!({ "status": "on_success" })
    }),
    ("P019", "laravel", |c| {
        c.file("pipeline.json")["stages"][3]["network"] = json!("internal")
    }),
    ("P020", "laravel", |c| {
        c.file("pipeline.json")["defaults"]["image"] = json!(
            "php:8.4-cli@sha256:0000000000000000000000000000000000000000000000000000000000000000"
        );
    }),
    ("P021", "laravel", |c| {
        c.file("pipeline.json")["triggers"][1]["branches"] = json!(["release/*"]);
        c.branches = vec!["release/1.0".into()];
    }),
    ("P023", "laravel", |c| {
        // Lists, ranges, steps, names and 7 for Sunday are all valid.
        let triggers = c.file("pipeline.json")["triggers"].as_array_mut().unwrap();
        triggers.push(json!({ "type": "schedule", "cron": "*/15 9-17,22 1,15 jan-jun 1-5" }));
        triggers.push(json!({ "type": "schedule", "cron": "0 3 * * 7" }));
    }),
    ("P022", "laravel", |c| {
        c.file("pipeline.json")["stages"].as_array_mut().unwrap().push(json!({ "id": "compat", "type": "compatibility_check", "level": 2, "targets": { "php": "8.3" } }));
    }),
];

/// `schemas/veltrix/tests/bases.json`.
fn bases() -> Value {
    serde_json::from_slice(&std::fs::read(schemas_dir().join("veltrix/tests/bases.json")).unwrap())
        .unwrap()
}

/// Applies RFC 6902 `add`, `remove` and `replace` operations (all the suite uses).
fn patch(doc: &mut Value, ops: &[Value]) {
    for op in ops {
        let path = op["path"].as_str().unwrap();
        let (parent, last) = path.rsplit_once('/').unwrap();
        let last = last.replace("~1", "/").replace("~0", "~");
        let target = doc
            .pointer_mut(parent)
            .unwrap_or_else(|| panic!("no {parent}"));
        let value = op.get("value").cloned();
        match (op["op"].as_str().unwrap(), target) {
            ("add", Value::Array(a)) if last == "-" => a.push(value.unwrap()),
            ("add", Value::Array(a)) => a.insert(last.parse().unwrap(), value.unwrap()),
            ("replace", Value::Array(a)) => a[last.parse::<usize>().unwrap()] = value.unwrap(),
            ("remove", Value::Array(a)) => {
                a.remove(last.parse().unwrap());
            }
            ("add" | "replace", Value::Object(o)) => {
                if op["op"] == "replace" {
                    assert!(o.contains_key(&last), "replace of missing {path}");
                }
                o.insert(last, value.unwrap());
            }
            ("remove", Value::Object(o)) => {
                assert!(o.remove(&last).is_some(), "remove of missing {path}");
            }
            (op, _) => panic!("unsupported {op} at {path}"),
        }
    }
}

impl Case {
    /// A case of the negative suite (`schemas/veltrix/tests/invalid/*.json`, Config Spec §10.3).
    fn from_suite(spec: &Value) -> Self {
        let mut c = Self::example(spec["base"].as_str().unwrap());
        if let Some(files) = spec["patch"].as_object() {
            for (path, ops) in files {
                patch(c.files.get_mut(path).unwrap(), ops.as_array().unwrap());
            }
        }
        for path in spec["delete"].as_array().into_iter().flatten() {
            c.files.remove(path.as_str().unwrap()).unwrap();
        }
        if let Some(raw) = spec["raw"].as_object() {
            for (path, text) in raw {
                let bytes = match text {
                    Value::String(t) => t.as_bytes().to_vec(),
                    r => r["repeat"]
                        .as_str()
                        .unwrap()
                        .repeat(r["times"].as_u64().unwrap() as usize)
                        .into_bytes(),
                };
                c.files.remove(path);
                c.raw.insert(path.clone(), bytes);
            }
        }
        let ctx = &spec["context"];
        if let Some(repo) = ctx["repo"].as_object() {
            for (path, text) in repo {
                match text.as_str() {
                    Some(t) => c.repo.insert(path.clone(), t.as_bytes().to_vec()),
                    None => c.repo.remove(path),
                };
            }
        }
        for l in ctx["links_out"].as_array().into_iter().flatten() {
            c.links_out.push(l.as_str().unwrap().to_owned());
        }
        if let Some(b) = ctx["branches"].as_array() {
            c.branches = b.iter().map(|b| b.as_str().unwrap().to_owned()).collect();
        }
        if let Some(t) = ctx["today"].as_str() {
            c.today = t.to_owned();
        }
        c
    }
}

/// The negative suite: (file name, case).
fn suite() -> Vec<(String, Value)> {
    let dir = schemas_dir().join("veltrix/tests/invalid");
    let mut out: Vec<(String, Value)> = std::fs::read_dir(&dir)
        .unwrap()
        .map(|e| {
            let p = e.unwrap().path();
            let name = p.file_name().unwrap().to_string_lossy().into_owned();
            let v: Value = serde_json::from_slice(&std::fs::read(&p).unwrap())
                .unwrap_or_else(|e| panic!("{name}: {e}"));
            (name, v)
        })
        .collect();
    out.sort_by(|a, b| a.0.cmp(&b.0));
    out
}

#[test]
fn every_rule_has_a_negative_case_and_a_near_miss() {
    let suite = suite();
    for r in RULES {
        assert!(
            suite.iter().any(|(_, c)| c["rule"] == r.id),
            "no negative case for {} in schemas/veltrix/tests/invalid",
            r.id
        );
        assert!(
            NEAR_MISSES.iter().any(|(id, _, _)| *id == r.id),
            "no near miss for {}",
            r.id
        );
    }
    let ids: BTreeSet<&str> = RULES.iter().map(|r| r.id).collect();
    assert_eq!(ids.len(), RULES.len(), "rule ids are unique");
    assert_eq!(
        RULES.len(),
        5 + 7 + 8 + 14 + 23,
        "Config Spec §6 has 57 rules"
    );
}

#[test]
fn every_negative_case_fails_on_its_rule() {
    let suite = suite();
    assert!(suite.len() >= 100, "{} cases", suite.len());
    for (name, spec) in &suite {
        let id = spec["rule"].as_str().unwrap();
        // File names start with the rule: `P010-…`, `S-additionalProperties-…`.
        assert!(
            name.starts_with(&format!("{}-", id.replace(':', "-"))),
            "{name} is tagged {id}"
        );
        assert!(
            spec["description"].as_str().is_some_and(|d| !d.is_empty()),
            "{name}"
        );
        let r = Case::from_suite(spec).run();
        // `file` and `pointer`, when given, say exactly where.
        let hits: Vec<&Finding> = r
            .findings
            .iter()
            .filter(|f| f.rule == id)
            .filter(|f| spec["file"].as_str().is_none_or(|x| f.file == x))
            .filter(|f| spec["pointer"].as_str().is_none_or(|x| f.pointer == x))
            .collect();
        assert!(
            !hits.is_empty(),
            "{name}: no {id} finding there:\n{}",
            show(&r)
        );
        let severity = find(id).map_or(Severity::Error, |r| r.severity);
        for f in hits {
            assert_eq!(f.severity, severity, "{name}");
            assert!(
                !f.message.is_empty() && f.message.ends_with(['.', '?']),
                "{name}: {}",
                f.message
            );
        }
    }
}

#[test]
fn no_near_miss_is_reported() {
    for (i, (id, example, edit)) in NEAR_MISSES.iter().enumerate() {
        let mut c = Case::example(example);
        edit(&mut c);
        let r = c.run();
        assert!(
            !rules_of(&r).contains(*id),
            "near miss {i} ({id}, {example}) reported:\n{}",
            show(&r)
        );
    }
}

#[test]
fn findings_point_at_the_node_and_offer_unambiguous_fixes() {
    let mut c = Case::example("laravel");
    c.file("pipeline.json")["stages"][3]["secrets"] = json!(["TEST_API_KEY", "OTHER_KEY"]);
    c.file("environments/production.json")["name"] = json!("prod");
    let r = c.run();
    let p010 = r.findings.iter().find(|f| f.rule == "P010").unwrap();
    assert_eq!(
        p010.json(),
        json!({
            "file": ".veltrix/pipeline.json",
            "pointer": "/stages/3/secrets/1",
            "rule": "P010",
            "severity": "error",
            "message": "Stage 'tests' uses secret OTHER_KEY, which isn't declared in the pipeline's secrets.",
            "explanation_id": "config.pipeline.secret_undeclared",
            "fix": { "kind": "add", "pointer": "/secrets/-", "value": { "name": "OTHER_KEY" } },
        })
    );
    let e001 = r.findings.iter().find(|f| f.rule == "E001").unwrap();
    assert_eq!(e001.file, ".veltrix/environments/production.json");
    assert_eq!(
        e001.fix,
        Some(json!({ "kind": "replace", "pointer": "/name", "value": "production" }))
    );
    assert!(!r.passes());
}

#[test]
fn all_findings_are_reported_not_just_the_first() {
    let mut c = Case::example("laravel");
    c.file("pipeline.json")["stages"][3]["network"] = json!("egress");
    c.file("environments/production.json")["deploy"]["method"] = json!("static");
    c.file("project.json")["migrations"]["release_task"] = json!("nope");
    c.raw
        .insert(".veltrix/environments/qa.json".into(), b"{".to_vec());
    let rules = rules_of(&c.run());
    for id in ["P019", "E008", "R002", "S:json"] {
        assert!(rules.contains(id), "{id} in {rules:?}");
    }
}

#[test]
fn an_invalid_file_is_reported_structurally_and_skipped_by_the_rules() {
    let mut c = Case::example("laravel");
    // Structurally broken staging file: its rules don't run, and it still counts as present.
    c.file("environments/staging.json")["deploy"] = json!({ "method": "ftp" });
    let r = c.run();
    assert!(
        r.findings
            .iter()
            .any(|f| f.rule.starts_with("S:") && f.file.ends_with("staging.json"))
    );
    assert!(!rules_of(&r).contains("E004"), "{}", show(&r));
    assert!(!rules_of(&r).contains("P012"), "{}", show(&r));
}

#[test]
fn rules_without_their_context_are_listed_as_not_checked() {
    let c = Case::example("laravel");
    let mut bytes: BTreeMap<String, Vec<u8>> = c
        .files
        .iter()
        .map(|(p, v)| (p.clone(), serde_json::to_vec(v).unwrap()))
        .collect();
    let r = check(&bytes, &Context::default());
    let skipped: Vec<&str> = r.not_checked.iter().map(|n| n.rule).collect();
    assert_eq!(
        skipped,
        [
            "G001", "R006", "D008", "D002", "D003", "D004", "D007", "P022", "P021"
        ]
    );
    assert!(r.findings.is_empty(), "{}", show(&r));

    // A catalogue that doesn't have the named version still checks D004.
    let catalogue = Catalogue {
        newest: "2026.10.1".into(),
        named: None,
    };
    let ctx = Context {
        catalogue: Some(&catalogue),
        ..Context::default()
    };
    let r = check(&bytes, &ctx);
    assert!(rules_of(&r).contains("D004"));
    let reasons: Vec<(&str, &str)> = r
        .not_checked
        .iter()
        .map(|n| (n.rule, n.reason.as_str()))
        .collect();
    assert!(
        reasons.contains(&("D002", "Catalogue 2026.11.1 isn't stored on this computer.")),
        "{reasons:?}"
    );

    // Files that aren't configuration are ignored.
    bytes.insert(
        ".veltrix/ui/pipeline.layout.json".into(),
        b"not json".to_vec(),
    );
    bytes.insert(".veltrix/README.md".into(), b"notes".to_vec());
    assert!(check(&bytes, &Context::default()).findings.is_empty());
}

#[test]
fn cycles_are_named_once() {
    let mut c = Case::example("laravel");
    c.file("pipeline.json")["stages"][0]["depends_on"] = json!(["tests"]);
    let r = c.run();
    let p003: Vec<&Finding> = r.findings.iter().filter(|f| f.rule == "P003").collect();
    assert_eq!(p003.len(), 1, "{}", show(&r));
    assert_eq!(
        p003[0].message,
        "Stages depend on each other in a circle: install → tests → install."
    );
    assert_eq!(p003[0].pointer, "/stages/0/depends_on");

    // A dense graph: the search is bounded, with at most one cycle per stage.
    let stages: Vec<Value> = (0..100)
        .map(|i| {
            let deps: Vec<String> = (0..100).filter(|j| *j != i).map(|j| format!("s{j}")).collect();
            json!({ "id": format!("s{i}"), "type": "custom", "commands": ["true"], "depends_on": deps })
        })
        .collect();
    c.file("pipeline.json")["stages"] = json!(stages);
    let r = c.run();
    let n = r.findings.iter().filter(|f| f.rule == "P003").count();
    assert!((1..=100).contains(&n), "{n}");
}

#[test]
fn promotion_cycles_are_named() {
    let mut c = Case::example("laravel");
    c.file("environments/staging.json")["deploy"]["promote_from"] = json!("production");
    let r = c.run();
    let msgs: Vec<&str> = r
        .findings
        .iter()
        .filter(|f| f.rule == "E004")
        .map(|f| f.message.as_str())
        .collect();
    assert_eq!(
        msgs,
        [
            "Promotion goes round in a circle: production → staging → production.",
            "Promotion goes round in a circle: staging → production → staging.",
        ]
    );
}

#[test]
fn branch_filters_match_like_globs() {
    use super::pipeline::glob;
    assert!(glob("main", "main"));
    assert!(!glob("main", "main2"));
    assert!(glob("release/*", "release/1.0"));
    assert!(!glob("release/*", "release/1.0/hotfix"));
    assert!(glob("release/**", "release/1.0/hotfix"));
    assert!(glob("feature-?", "feature-a"));
    assert!(!glob("feature-?", "feature-ab"));
    assert!(glob("*", "main"));
    assert!(!glob("*", "a/b"));
}

#[test]
fn secret_looking_values_follow_detect_secrets_limits() {
    use super::environments::{entropy, looks_secret};
    assert!((entropy("aaaa") - 0.0).abs() < 1e-9);
    assert!((entropy("abcd") - 2.0).abs() < 1e-9);
    for name in [
        "MAIL_PASSWORD",
        "app_secret",
        "GITHUB_TOKEN",
        "SIGNING_PRIVATE_KEY",
        "MAPS_API_KEY",
    ] {
        assert!(looks_secret(name, &json!("")), "{name}");
    }
    // Hex: 3.0 bits per character or more, at 20 characters or more.
    assert!(looks_secret(
        "X",
        &json!("9f86d081884c7d659a2feaa0c55ad015")
    ));
    assert!(
        !looks_secret("X", &json!("9f86d081884c7d659a2")),
        "19 characters"
    );
    assert!(!looks_secret("X", &json!("aaaaaaaaaabbbbbbbbbb")));
    // Digits only are discounted.
    assert!(!looks_secret("X", &json!("11111111112222222222")));
    // Base64: 4.5 or more.
    assert!(looks_secret(
        "X",
        &json!("sk9Qz4Lm2Xv7Rb1Tn8Wc3Ye6Hf5Jg0Kd")
    ));
    assert!(!looks_secret("X", &json!("production-environment")));
    // Anything else (spaces, URLs) isn't a candidate.
    assert!(!looks_secret(
        "X",
        &json!("https://a.example.com/x?y=1&z=2")
    ));
    assert!(!looks_secret("X", &json!(12345678901234567890u64)));
}

#[test]
fn selected_versions_are_tested_as_lines_or_exactly() {
    use super::dependencies::satisfies;
    assert_eq!(satisfies("php", "8.4", "^8.3"), Some(true));
    assert_eq!(satisfies("php", "8.2", "^8.3"), Some(false));
    assert_eq!(
        satisfies("php", "8.4", ">=8.4.10"),
        Some(true),
        "part of the line"
    );
    assert_eq!(satisfies("php", "8.4.1", ">=8.4.10"), Some(false));
    assert_eq!(satisfies("node", "22", ">=20 <25"), Some(true));
    assert_eq!(satisfies("node", "25", ">=20 <25"), Some(false));
    assert_eq!(satisfies("node", "22.11.0", "^22.12"), Some(false));
    assert_eq!(satisfies("node", "22", "^22.12"), Some(true));
    assert_eq!(satisfies("php", "8.4", "not a constraint"), None);
}

#[cfg(unix)]
#[test]
fn a_directory_repository_follows_symbolic_links() {
    let tmp = crate::test_support::TempDir::new("rules-repo");
    let repo_dir = tmp.path().join("repo");
    let other = tmp.path().join("other");
    std::fs::create_dir_all(repo_dir.join("app/src")).unwrap();
    std::fs::create_dir_all(&other).unwrap();
    std::fs::write(repo_dir.join("app/composer.json"), b"{}").unwrap();
    std::os::unix::fs::symlink(&other, repo_dir.join("app/shared")).unwrap();
    std::os::unix::fs::symlink("src", repo_dir.join("app/inside")).unwrap();
    std::os::unix::fs::symlink("../../nowhere", repo_dir.join("app/dangling")).unwrap();
    let repo = DirRepo::new(&repo_dir);
    assert_eq!(repo.read("app/composer.json"), Some(b"{}".to_vec()));
    assert_eq!(repo.read("app/src"), None, "a directory isn't a file");
    assert!(repo.exists("app/src") && !repo.exists("app/missing"));
    assert!(repo.outside("app/shared"));
    assert!(
        repo.outside("app/shared/migrations"),
        "below a link that leaves"
    );
    assert!(!repo.outside("app/inside/x"));
    assert!(!repo.outside("app/missing/x"));
    assert!(repo.outside("app/dangling"));
}

#[test]
fn paths_are_normalised_within_the_repository() {
    assert_eq!(normalise("app", "src/../lib").as_deref(), Some("app/lib"));
    assert_eq!(normalise("app", "../shared").as_deref(), Some("shared"));
    assert_eq!(normalise("app", "../../x"), None);
    assert_eq!(normalise("", "./a/./b/").as_deref(), Some("a/b"));
    assert_eq!(normalise("", "/etc"), None);
}
