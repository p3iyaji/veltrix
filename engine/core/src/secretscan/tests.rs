use super::*;
use crate::test_support::TempDir;

/// `n` characters from a fixed alphabet: sample bodies that match a rule's shape but are no
/// one's key. Samples are assembled at run time, so no key-shaped literal is in the source
/// (GitHub push protection refuses those).
fn body(n: usize) -> String {
    "Ab3Cd5Ef7Gh9Jk2Mn4Pq6Rs8Tv0Wx1Yz"
        .chars()
        .cycle()
        .take(n)
        .collect()
}

fn upper(n: usize) -> String {
    "AB3CD5EF7GH9JK2MN4PQ6RS8TV0WX1YZ"
        .chars()
        .cycle()
        .take(n)
        .collect()
}

/// A sample for each rule (the same prefixes the rules name, joined at run time).
fn samples() -> Vec<(&'static str, String)> {
    let j = |parts: &[&str]| parts.concat();
    vec![
        (PRIVATE_KEY, j(&["-----BEGIN ", "RSA PRIVATE", " KEY-----"])),
        (
            PRIVATE_KEY,
            j(&["-----BEGIN ", "OPENSSH PRIVATE", " KEY-----"]),
        ),
        (PRIVATE_KEY, j(&["-----BEGIN ", "PRIVATE", " KEY-----"])),
        (
            PRIVATE_KEY,
            j(&["-----BEGIN ", "PGP PRIVATE", " KEY BLOCK-----"]),
        ),
        ("aws_access_key_id", j(&["AK", "IA", &upper(16)])),
        ("github_token", j(&["gh", "p_", &body(36)])),
        ("github_token", j(&["github", "_pat_", &body(82)])),
        ("gitlab_token", j(&["gl", "pat-", &body(20)])),
        ("slack_token", j(&["xo", "xb-", &body(24)])),
        ("stripe_live_key", j(&["sk", "_live_", &body(24)])),
        ("google_api_key", j(&["AI", "za", &body(35)])),
        ("npm_token", j(&["np", "m_", &body(36)])),
        ("pypi_token", j(&["py", "pi-AgEIcHlwaS5vcmc", &body(60)])),
        ("docker_hub_token", j(&["dckr", "_pat_", &body(27)])),
        ("sendgrid_key", j(&["S", "G.", &body(22), ".", &body(43)])),
        (
            "openai_key",
            j(&["s", "k-proj-", &body(20), "T3Blbk", "FJ", &body(20)]),
        ),
        ("anthropic_key", j(&["sk-", "ant-api03-", &body(90)])),
    ]
}

fn none() -> GlobSet {
    GlobSet::empty()
}

#[test]
fn every_rule_compiles_and_finds_its_sample() {
    assert_eq!(
        compiled().len(),
        RULES.len(),
        "a rule's pattern doesn't compile"
    );
    for (rule, sample) in samples() {
        let line = format!("  KEY = \"{sample}\" # in config");
        let f = scan_text("config/app.php", &line, &none());
        assert_eq!(
            f.iter().map(|f| f.rule).collect::<Vec<_>>(),
            [rule],
            "{rule}: {sample}"
        );
        assert_eq!(f[0].line, Some(1));
        assert!(!f[0].message.contains(&sample), "the value never appears");
        if rule != PRIVATE_KEY {
            // A header isn't secret; for tokens the hint is only the fixed prefix.
            assert!(!f[0].hint.contains(&sample[sample.len() - 6..]));
        }
    }
}

#[test]
fn look_alikes_are_not_findings() {
    let j = |parts: &[&str]| parts.concat();
    for text in [
        // Public keys and certificates.
        j(&["-----BEGIN ", "PUBLIC KEY-----"]),
        j(&["-----BEGIN ", "CERTIFICATE-----"]),
        // Test-mode and placeholder values.
        j(&["sk", "_test_", &body(24)]),
        j(&["gh", "p_", "short"]),
        j(&["AK", "IA", "lowercase", &body(8)]),
        "STRIPE_SECRET=".to_owned(),
        "DB_PASSWORD=${DB_PASSWORD}".to_owned(),
        "token: <your token here>".to_owned(),
        // Inside a longer word, no boundary.
        j(&["xAK", "IA", &upper(16), "x"]),
    ] {
        assert!(scan_text("a.txt", &text, &none()).is_empty(), "{text}");
    }
}

#[test]
fn env_files_by_name() {
    for yes in [".env", ".env.production", ".env.local", ".env.backup"] {
        assert!(is_env_file(yes), "{yes}");
    }
    for no in [
        ".env.example",
        ".env.sample",
        ".env.dist",
        ".env.testing",
        "env",
        ".envrc",
        "x.env",
    ] {
        assert!(!is_env_file(no), "{no}");
    }
}

fn write(root: &Path, rel: &str, contents: &[u8]) {
    let p = root.join(rel);
    std::fs::create_dir_all(p.parent().unwrap()).unwrap();
    std::fs::write(p, contents).unwrap();
}

#[test]
fn a_worktree_scan_finds_reports_and_bounds() {
    let t = TempDir::new("secretscan");
    let r = t.path();
    let samples = samples();
    let key = &samples[0].1;
    let token = &samples
        .iter()
        .find(|(id, _)| *id == "github_token")
        .unwrap()
        .1;
    write(r, "README.md", b"nothing here\n");
    write(
        r,
        "config/deploy.yml",
        format!("one\ntoken: {token}\n").as_bytes(),
    );
    write(
        r,
        "storage/oauth-private.key",
        format!("{key}\nMIIE...\n").as_bytes(),
    );
    write(r, ".env", b"APP_KEY=\n");
    write(r, ".env.example", b"APP_KEY=\n");
    // Not entered, too big, binary.
    write(r, "node_modules/pkg/k.pem", key.as_bytes());
    write(r, "vendor/lib/k.pem", key.as_bytes());
    write(r, ".git/config", token.as_bytes());
    let mut big = token.clone().into_bytes();
    big.resize(usize::try_from(MAX_FILE).unwrap() + 10, b'x');
    write(r, "dump.sql", &big);
    let mut bin = vec![0u8, 1, 2];
    bin.extend_from_slice(key.as_bytes());
    write(r, "assets/logo.png", &bin);
    #[cfg(unix)]
    std::os::unix::fs::symlink(r.join("storage"), r.join("linked")).unwrap();

    let rep = scan(r, None).unwrap();
    let found: Vec<(&str, &str, Option<usize>)> = rep
        .findings
        .iter()
        .map(|f| (f.rule, f.file.as_str(), f.line))
        .collect();
    assert_eq!(
        found,
        [
            (ENV_FILE, ".env", None),
            ("github_token", "config/deploy.yml", Some(2)),
            (PRIVATE_KEY, "storage/oauth-private.key", Some(1)),
        ]
    );
    assert_eq!(rep.status, Status::Failed);
    assert!(rep.blocks_production());
    assert_eq!(rep.skipped, 2, "the big file and the binary");
    assert!(!rep.truncated);
    let json = rep.json().to_string();
    assert!(
        !json.contains(token.as_str()) && !json.contains("MIIE"),
        "no values in the report"
    );

    // The project ignores its test key: still listed, no longer blocking.
    let project = json!({ "security": { "secret_scan": { "ignore": ["storage/*.key"] } } });
    let rep = scan(r, Some(&project)).unwrap();
    let key_finding = rep.findings.iter().find(|f| f.rule == PRIVATE_KEY).unwrap();
    assert!(key_finding.ignored);
    assert_eq!(rep.status, Status::Warning, "the token and .env still warn");
    assert!(!rep.blocks_production());

    let all = json!({ "security": { "secret_scan": { "ignore": ["**"] } } });
    let rep = scan(r, Some(&all)).unwrap();
    assert_eq!(rep.status, Status::Passed);
    assert_eq!(rep.findings.len(), 3, "ignored findings are still listed");
}

#[test]
fn a_clean_tree_passes() {
    let t = TempDir::new("secretscan-clean");
    write(t.path(), "src/main.rs", b"fn main() {}\n");
    let rep = scan(t.path(), None).unwrap();
    assert_eq!(
        (rep.status, rep.files, rep.findings.len()),
        (Status::Passed, 1, 0)
    );
    assert_eq!(rep.json()["status"], "passed");
}

/// The golden fixtures are realistic apps: the scan mustn't cry wolf on them.
#[test]
fn the_golden_fixtures_have_no_findings() {
    let fixtures = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../fixtures");
    let mut scanned = 0;
    for e in std::fs::read_dir(&fixtures).unwrap() {
        let p = e.unwrap().path();
        if !p.is_dir() {
            continue;
        }
        let rep = scan(&p, None).unwrap();
        scanned += rep.files;
        let real: Vec<_> = rep.findings.iter().filter(|f| f.rule != ENV_FILE).collect();
        assert!(real.is_empty(), "{}: {real:?}", p.display());
    }
    assert!(scanned > 100, "{scanned} files");
}
