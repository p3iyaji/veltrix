use serde_json::json;

use super::*;

#[test]
fn values_follow_the_core_schema() {
    let p = parse(
        "name: shop\nport: 8080\nratio: 1.5\non: true\nnothing: ~\nempty:\nquoted: \"8080\"\nsingle: 'yes'\nversion: 1.2.3\nhex: 0x1f\nlist:\n  - a\n  - 2\n",
    )
    .unwrap();
    assert_eq!(
        p.value,
        json!({
            "name": "shop", "port": 8080, "ratio": 1.5, "on": true, "nothing": null, "empty": null,
            "quoted": "8080", "single": "yes", "version": "1.2.3", "hex": 31, "list": ["a", 2]
        })
    );
    assert_eq!(p.lines[""], 1);
    assert_eq!(p.lines["/port"], 2);
    assert_eq!(
        p.lines["/list"], 11,
        "a nested value is placed on its key's line"
    );
    assert_eq!(p.lines["/list/1"], 13);
}

#[test]
fn anchors_aliases_and_merge_keys() {
    let p = parse(
        "x-base: &base\n  image: php:8.4\n  restart: always\nservices:\n  web:\n    <<: *base\n    restart: unless-stopped\n  worker: *base\n",
    )
    .unwrap();
    assert_eq!(
        p.value["services"],
        json!({
            "web": { "image": "php:8.4", "restart": "unless-stopped" },
            "worker": { "image": "php:8.4", "restart": "always" }
        })
    );
    // An alias as a key, on its own line.
    let p = parse("k: &k name\n*k :\n  nested: 1\n").unwrap();
    assert_eq!(p.value, json!({ "k": "name", "name": { "nested": 1 } }));
    assert_eq!(p.lines["/name"], 2);
}

#[test]
fn alias_bombs_and_deep_nesting_are_refused() {
    let bomb = "a: &a [x, x, x, x, x, x, x, x, x, x]\nb: &b [*a, *a, *a, *a, *a, *a, *a, *a, *a, *a]\nc: &c [*b, *b, *b, *b, *b, *b, *b, *b, *b, *b]\nd: &d [*c, *c, *c, *c, *c, *c, *c, *c, *c, *c]\n";
    let e = parse(bomb).unwrap_err();
    assert!(e.contains("more than 1000 nodes"), "{e}");
    let deep = format!("{}1{}", "[".repeat(65), "]".repeat(65));
    assert!(parse(&deep).unwrap_err().contains("deeper than 64"));
    let ok = format!("{}1{}", "[".repeat(64), "]".repeat(64));
    assert!(parse(&ok).is_ok());
}

#[test]
fn only_core_tags_are_allowed() {
    assert_eq!(
        parse("a: !!str 42\nb: !!int \"7\"\nc: ! 3\n")
            .unwrap()
            .value,
        json!({ "a": "42", "b": 7, "c": "3" })
    );
    for bad in [
        "a: !!python/object:os.system ls\n",
        "a: !custom x\n",
        "a: !<tag:example.com,2000:x> y\n",
        "a: !!int nope\n",
    ] {
        assert!(parse(bad).is_err(), "{bad}");
    }
}

#[test]
fn only_the_first_document_is_read_and_errors_are_reported() {
    assert_eq!(parse("a: 1\n---\na: 2\n").unwrap().value, json!({ "a": 1 }));
    assert_eq!(parse("").unwrap().value, Value::Null);
    assert!(parse("a: [1, 2\n").is_err());
    assert!(parse("? [a, b]\n: c\n").is_err(), "complex keys");
}
