use super::*;

/// `composer audit --format=json`.
const COMPOSER: &str = r#"{
  "advisories": {
    "laravel/framework": [
      { "advisoryId": "PKSA-test-0001", "packageName": "laravel/framework",
        "affectedVersions": ">=11.0.0,<11.9.2", "title": "File validation bypass",
        "cve": "CVE-2099-0001", "link": "https://example.com/advisories/0001",
        "reportedAt": "2099-01-01T00:00:00+00:00", "sources": [], "severity": "medium" },
      { "advisoryId": "PKSA-test-0002", "packageName": "laravel/framework",
        "affectedVersions": "<11.31.0", "title": "Environment manipulation",
        "cve": null, "link": "https://example.com/advisories/0002",
        "reportedAt": "2099-01-02T00:00:00+00:00", "sources": [], "severity": null }
    ],
    "league/commonmark": [
      { "advisoryId": "PKSA-test-0003", "packageName": "league/commonmark",
        "affectedVersions": "<2.7.0", "title": "XSS", "cve": "CVE-2099-0003",
        "link": "https://example.com/advisories/0003", "severity": "high" }
    ]
  },
  "abandoned": {}
}"#;

/// `npm audit --json` (report version 2).
const NPM: &str = r#"{
  "auditReportVersion": 2,
  "vulnerabilities": {
    "axios": {
      "name": "axios", "severity": "high", "isDirect": true,
      "via": [ { "source": 1001, "name": "axios", "dependency": "axios",
                 "title": "SSRF in axios", "url": "https://example.com/advisories/GHSA-test-0001",
                 "severity": "high", "range": "<1.8.2" } ],
      "effects": [], "range": "<1.8.2", "fixAvailable": true
    },
    "follow-redirects": {
      "name": "follow-redirects", "severity": "moderate", "isDirect": false,
      "via": [ { "source": 1002, "name": "follow-redirects", "dependency": "follow-redirects",
                 "title": "Header leak", "url": "https://example.com/advisories/GHSA-test-0002",
                 "severity": "moderate", "range": "<1.15.6" } ],
      "effects": ["axios"], "range": "<1.15.6"
    },
    "some-wrapper": {
      "name": "some-wrapper", "severity": "moderate", "isDirect": true,
      "via": ["follow-redirects"], "effects": [], "range": "*"
    }
  },
  "metadata": { "vulnerabilities": { "info": 0, "low": 0, "moderate": 2, "high": 1, "critical": 0, "total": 3 } }
}"#;

/// `pnpm audit --json`.
const PNPM: &str = r#"{
  "actions": [],
  "advisories": {
    "1003": { "id": 1003, "module_name": "esbuild", "severity": "moderate",
              "title": "Dev server request leak", "url": "https://example.com/advisories/GHSA-test-0003",
              "vulnerable_versions": "<=0.24.2", "cves": [], "github_advisory_id": "GHSA-test-0003" },
    "1004": { "id": 1004, "module_name": "cookie", "severity": "low",
              "title": "Out-of-bounds characters", "url": "https://example.com/advisories/GHSA-test-0004",
              "vulnerable_versions": "<0.7.0", "cves": ["CVE-2099-0004"], "github_advisory_id": "GHSA-test-0004" }
  },
  "muted": [],
  "metadata": { "vulnerabilities": { "info": 0, "low": 1, "moderate": 1, "high": 0, "critical": 0 } }
}"#;

/// `yarn audit --json` (Yarn 1): one object per line.
const YARN: &str = r#"{"type":"auditAdvisory","data":{"resolution":{"id":1005,"path":"a>b","dev":false},"advisory":{"id":1005,"module_name":"minimist","severity":"critical","title":"Prototype pollution","url":"https://example.com/advisories/GHSA-test-0005","vulnerable_versions":"<1.2.6","cves":["CVE-2099-0005"],"github_advisory_id":"GHSA-test-0005"}}}
{"type":"auditAdvisory","data":{"resolution":{"id":1005,"path":"c>b","dev":false},"advisory":{"id":1005,"module_name":"minimist","severity":"critical","title":"Prototype pollution","url":"https://example.com/advisories/GHSA-test-0005","vulnerable_versions":"<1.2.6","cves":["CVE-2099-0005"],"github_advisory_id":"GHSA-test-0005"}}}
{"type":"auditSummary","data":{"vulnerabilities":{"info":0,"low":0,"moderate":0,"high":0,"critical":2},"dependencies":120}}
"#;

/// `yarn npm audit --json` (Yarn 2+): one object per line.
const YARN_BERRY: &str = r#"{"value":"semver","children":{"ID":1006,"Issue":"ReDoS in semver","URL":"https://example.com/advisories/GHSA-test-0006","Severity":"moderate","Vulnerable Versions":"<7.5.2","Tree Versions":["7.5.1"],"Dependents":["app@workspace:."]}}
"#;

fn ids(f: &[Finding]) -> Vec<(&str, &str, &str)> {
    f.iter()
        .map(|f| (f.package.as_str(), f.advisory.as_str(), f.severity.as_str()))
        .collect()
}

#[test]
fn every_tool_is_read() {
    let (t, f) = parse(COMPOSER).unwrap();
    assert_eq!(t, Tool::Composer);
    assert_eq!(
        ids(&f),
        [
            ("league/commonmark", "PKSA-test-0003", "high"),
            ("laravel/framework", "PKSA-test-0002", "unknown"),
            ("laravel/framework", "PKSA-test-0001", "moderate"),
        ]
    );
    let cve = &f.iter().find(|f| f.advisory == "PKSA-test-0001").unwrap();
    assert_eq!(cve.cves, ["CVE-2099-0001"]);
    assert_eq!(cve.affected.as_deref(), Some(">=11.0.0,<11.9.2"));

    let (t, f) = parse(NPM).unwrap();
    assert_eq!(t, Tool::Npm);
    assert_eq!(
        ids(&f),
        [
            ("axios", "GHSA-test-0001", "high"),
            ("follow-redirects", "GHSA-test-0002", "moderate")
        ],
        "a package affected only through another isn't counted twice"
    );

    let (t, f) = parse(PNPM).unwrap();
    assert_eq!(t, Tool::NpmLegacy);
    assert_eq!(
        ids(&f),
        [
            ("esbuild", "GHSA-test-0003", "moderate"),
            ("cookie", "GHSA-test-0004", "low")
        ]
    );
    assert_eq!(f[1].cves, ["CVE-2099-0004"]);

    let (t, f) = parse(YARN).unwrap();
    assert_eq!(t, Tool::Yarn);
    assert_eq!(
        ids(&f),
        [("minimist", "GHSA-test-0005", "critical")],
        "one advisory, two paths"
    );

    let (t, f) = parse(YARN_BERRY).unwrap();
    assert_eq!(t, Tool::YarnBerry);
    assert_eq!(ids(&f), [("semver", "1006", "moderate")]);
}

#[test]
fn clean_reports_have_no_findings() {
    assert_eq!(
        parse(r#"{"advisories": [], "abandoned": []}"#).unwrap(),
        (Tool::Composer, vec![])
    );
    let npm = r#"{"auditReportVersion": 2, "vulnerabilities": {}, "metadata": {}}"#;
    assert_eq!(parse(npm).unwrap(), (Tool::Npm, vec![]));
    let pnpm = r#"{"actions": [], "advisories": {}, "muted": [], "metadata": {}}"#;
    assert_eq!(parse(pnpm).unwrap(), (Tool::NpmLegacy, vec![]));
    let yarn = r#"{"type":"auditSummary","data":{"vulnerabilities":{"critical":0}}}"#;
    assert_eq!(parse(yarn).unwrap(), (Tool::Yarn, vec![]));
}

#[test]
fn unreadable_reports_are_errors() {
    for bad in [
        "",
        "   \n",
        "Found 2 security vulnerability advisories affecting 1 package",
        r#"{"error": {"code": "ENOLOCK", "summary": "This command requires an existing lockfile."}}"#,
        r#"{"something": "else"}"#,
        "{\"type\":\"info\",\"data\":\"no summary\"}",
        "{\"value\": \"x\"}",
    ] {
        assert!(parse(bad).is_err(), "{bad:?}");
    }
    let e = parse(r#"{"error": {"code": "ENOLOCK", "summary": "This command requires an existing lockfile."}}"#).unwrap_err();
    assert!(e.contains("existing lockfile"), "{e}");
}

fn reports(list: &[(&str, &str)]) -> Vec<(String, String)> {
    list.iter()
        .map(|(f, c)| ((*f).to_owned(), (*c).to_owned()))
        .collect()
}

#[test]
fn the_policy_decides_and_unknown_counts_as_high() {
    let r = reports(&[
        ("reports/audit/composer.json", COMPOSER),
        ("reports/audit/frontend.json", NPM),
    ]);
    // Production's default blocks on critical only: high and unknown warn.
    let critical = evaluate(&r, "critical", None);
    assert_eq!(critical.status, Status::Warning);
    assert_eq!(
        critical.counts(),
        [("high", 2), ("unknown", 1), ("moderate", 2)]
    );
    assert_eq!(
        critical.read,
        [
            ("reports/audit/composer.json".to_owned(), "composer"),
            ("reports/audit/frontend.json".to_owned(), "npm")
        ]
    );
    // `high` blocks on high and on unknown.
    assert_eq!(evaluate(&r, "high", None).status, Status::Failed);
    let only_unknown = reports(&[(
        "c.json",
        r#"{"advisories": {"a/b": [{"advisoryId": "X", "title": "t", "severity": null}]}}"#,
    )]);
    assert_eq!(evaluate(&only_unknown, "high", None).status, Status::Failed);
    assert_eq!(
        evaluate(&only_unknown, "critical", None).status,
        Status::Warning
    );
    // A critical finding blocks the default production policy; `never` only warns.
    let y = reports(&[("y.json", YARN)]);
    assert_eq!(evaluate(&y, "critical", None).status, Status::Failed);
    assert_eq!(evaluate(&y, "never", None).status, Status::Warning);
    // Clean.
    let clean = reports(&[("c.json", r#"{"advisories": []}"#)]);
    assert_eq!(evaluate(&clean, "critical", None).status, Status::Passed);
}

#[test]
fn no_report_or_an_unreadable_one_is_not_run() {
    assert_eq!(evaluate(&[], "critical", None).status, Status::NotRun);
    let r = reports(&[
        ("composer.json", COMPOSER),
        ("frontend.json", "npm ERR! network"),
    ]);
    let e = evaluate(&r, "critical", None);
    assert_eq!(
        e.status,
        Status::NotRun,
        "never passed or warned on half an audit"
    );
    assert_eq!(e.findings.len(), 3, "what could be read is still listed");
    assert_eq!(e.unreadable[0].0, "frontend.json");
    let j = e.json();
    assert_eq!(j["status"], "not_run");
    assert_eq!(j["unreadable"][0]["file"], "frontend.json");
}

#[test]
fn an_out_of_support_framework_warns_without_changing_the_policy() {
    let eol = OutOfSupport {
        framework: "Laravel 11".into(),
        since: Some("2026-03-12".into()),
    };
    let clean = reports(&[("c.json", r#"{"advisories": []}"#)]);
    let r = evaluate(&clean, "critical", Some(&eol));
    assert_eq!(r.status, Status::Warning);
    assert!(
        r.notes[0].starts_with("Laravel 11 is out of support (since 2026-03-12)"),
        "{:?}",
        r.notes
    );
    // A critical advisory still blocks.
    let y = reports(&[("y.json", YARN)]);
    assert_eq!(evaluate(&y, "critical", Some(&eol)).status, Status::Failed);
}
