use super::*;

const TEXT: &str = "# comment\nAPP_NAME=Shop\nexport APP_ENV=local\nAPP_KEY=\nMAIL_PASSWORD=\"s3cr\\\"et\" # inline\nMAIL_FROM='a@example.com'\nMULTI=\"line one\nline two\"\nPLAIN=value # note\n bad line\n1BAD=x\nWITH.DOT=ok\n";

#[test]
fn variables_are_read_with_their_values() {
    let v = parse(TEXT, false);
    let got: Vec<(&str, &str, usize)> = v
        .iter()
        .map(|v| (v.name.as_str(), v.value.as_deref().unwrap(), v.line))
        .collect();
    assert_eq!(
        got,
        [
            ("APP_NAME", "Shop", 2),
            ("APP_ENV", "local", 3),
            ("APP_KEY", "", 4),
            ("MAIL_PASSWORD", "s3cr\"et", 5),
            ("MAIL_FROM", "a@example.com", 6),
            ("MULTI", "line one\nline two", 7),
            ("PLAIN", "value", 9),
            ("WITH.DOT", "ok", 12),
        ]
    );
}

#[test]
fn names_only_keeps_no_values() {
    let v = parse(TEXT, true);
    assert!(v.iter().all(|v| v.value.is_none()));
    let names: Vec<&str> = v.iter().map(|v| v.name.as_str()).collect();
    assert_eq!(
        names,
        [
            "APP_NAME",
            "APP_ENV",
            "APP_KEY",
            "MAIL_PASSWORD",
            "MAIL_FROM",
            "MULTI",
            "PLAIN",
            "WITH.DOT"
        ]
    );
    // A multi-line value's continuation isn't read as a variable.
    assert!(!names.contains(&"line two\""));
}
