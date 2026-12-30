use super::*;
use crate::ssh::testing::docker;

fn file(values: &[(&str, &str)]) -> Result<String, Refused> {
    render(
        &values
            .iter()
            .map(|(n, v)| ((*n).to_owned(), SecretString::from((*v).to_owned())))
            .collect(),
    )
    .map(|t| t.to_string())
}

/// Reads an env file as Compose does (compose-go's `dotenv`), for quoted values.
fn compose_reads(text: &str) -> BTreeMap<String, String> {
    let text = text.replace("\r\n", "\n");
    let mut rest = text.as_str();
    let mut out = BTreeMap::new();
    while !rest.is_empty() {
        let (name, after) = rest.split_once('=').expect("a name");
        let quote = after.chars().next().unwrap();
        assert!("'\"".contains(quote), "every value is quoted: {after:?}");
        // The closing quote: the first one without a backslash that escapes it.
        let (mut raw, mut escaped, mut end) = (String::new(), false, None);
        for (i, c) in after.char_indices().skip(1) {
            if c != quote {
                if !escaped && c == '\\' {
                    escaped = true;
                    continue;
                }
                if std::mem::take(&mut escaped) {
                    raw.push('\\');
                }
                raw.push(c);
            } else if std::mem::take(&mut escaped) {
                raw.push(c);
            } else {
                end = Some(i + 1);
                break;
            }
        }
        let value = if quote == '"' {
            let mut v = String::new();
            let mut cs = raw.chars();
            while let Some(c) = cs.next() {
                match c {
                    '\\' => v.push(match cs.next().expect("an escape") {
                        'n' => '\n',
                        'r' => '\r',
                        e @ ('\\' | '"' | '$') => e,
                        e => panic!("escape {e:?}"),
                    }),
                    '$' => panic!("{name} would be interpolated"),
                    c => v.push(c),
                }
            }
            v
        } else {
            raw
        };
        out.insert(name.to_owned(), value);
        rest = after[end.expect("a closing quote")..]
            .strip_prefix('\n')
            .expect("one value per line");
    }
    out
}

/// Values that have broken env files before.
const AWKWARD: &[&str] = &[
    "plain",
    "",
    "a b",
    " lead",
    "trail ",
    "#x",
    "a #b",
    "$HOME",
    "${HOME}",
    "${X:-y}'",
    "$$x",
    "a'b",
    "a\"b",
    "a\\",
    "a\\\\",
    "\\'",
    "'\\\\'$X\"",
    "l1\nl2",
    "l1\r\nl2",
    "\\n",
    "\\$HOME'",
    "a'\n$b\\",
    "tab'\tx",
    "é☃'",
    "`x`$(id)",
    "a=b=c",
    "'",
    "\"",
    "\\",
    "-----BEGIN KEY-----\nabc+/=\n-----END KEY-----\n",
    "'\\u0041\\x41\\101\\0'",
    "X\nEVIL=1",
    "'\nEVIL=1",
];

#[test]
fn every_value_reads_back_as_it_went_in() {
    let names: Vec<String> = (0..AWKWARD.len()).map(|i| format!("V{i}")).collect();
    let values: Vec<(&str, &str)> = names
        .iter()
        .map(String::as_str)
        .zip(AWKWARD.iter().copied())
        .collect();
    let read = compose_reads(&file(&values).unwrap());
    assert_eq!(read.len(), values.len());
    for (n, v) in values {
        assert_eq!(read[n], v, "{n}");
    }
}

#[test]
fn random_values_read_back_too() {
    let alphabet: Vec<char> = "'\"\\$\n\r#= {}abnrt0é\t`".chars().collect();
    // A fixed sequence, so a failure repeats.
    let mut x: u32 = 0x9e37_79b9;
    let mut next = |n: usize| {
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        x as usize % n
    };
    for _ in 0..20_000 {
        let v: String = (0..next(12))
            .map(|_| alphabet[next(alphabet.len())])
            .collect();
        let read = compose_reads(&file(&[("A", &v), ("B", "after")]).unwrap());
        assert_eq!(read["A"], v);
        assert_eq!(read["B"], "after", "{v:?} swallowed the next line");
    }
}

#[test]
fn nul_and_bad_names_are_refused_without_the_value() {
    let e = file(&[("KEY", "hunter2\0")]).unwrap_err();
    assert_eq!(e, Refused::Nul("KEY".into()));
    assert!(!format!("{e} {e:?}").contains("hunter2"));
    for name in ["", "a", "A B", "A=B", "A\nB", "1A"] {
        assert!(
            matches!(file(&[(name, "x")]), Err(Refused::Name(_))),
            "{name:?}"
        );
    }
}

/// The same values through the real Docker Compose, into a container.
#[test]
fn a_real_container_gets_every_value() {
    if docker(&["info", "--format", "{{.OSType}}"], None).as_deref() != Some("linux")
        || docker(&["compose", "version"], None).is_none()
    {
        eprintln!("skipped: no Docker running Linux containers");
        return;
    }
    let t = crate::test_support::TempDir::new("envfile");
    let names: Vec<String> = (0..AWKWARD.len()).map(|i| format!("V{i:02}")).collect();
    let values: Vec<(&str, &str)> = names
        .iter()
        .map(String::as_str)
        .zip(AWKWARD.iter().copied())
        .collect();
    std::fs::write(t.path().join("app.env"), file(&values).unwrap()).unwrap();
    let project = format!("veltrix-test-envfile-{}", std::process::id());
    let compose = t.path().join("compose.yaml");
    std::fs::write(
        &compose,
        format!(
            "name: {project}\nservices:\n  app:\n    image: debian:trixie-slim\n    network_mode: none\n    env_file: [app.env]\n"
        ),
    )
    .unwrap();
    // NULs become a marker no value has, so nothing is trimmed or lost on the way.
    let out = docker(
        &[
            "compose",
            "-f",
            compose.to_str().unwrap(),
            "run",
            "--rm",
            "-T",
            "app",
            "sh",
            "-c",
            "sed 's/\\x00/<NUL>/g' /proc/self/environ",
        ],
        None,
    )
    .expect("compose runs");
    let got: BTreeMap<&str, &str> = out
        .split("<NUL>")
        .filter_map(|p| p.split_once('='))
        .collect();
    for (n, v) in values {
        assert_eq!(got.get(n).copied(), Some(v), "{n}");
    }
    assert!(!got.contains_key("EVIL"));
}
