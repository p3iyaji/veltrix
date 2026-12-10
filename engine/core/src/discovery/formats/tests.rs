use serde_json::json;

use super::*;

#[test]
fn json_is_held_to_depth_64() {
    let ok = format!("{}1{}", "[".repeat(64), "]".repeat(64));
    assert!(json(ok.as_bytes()).is_ok());
    let deep = format!("{}1{}", "[".repeat(65), "]".repeat(65));
    assert!(
        json(deep.as_bytes())
            .unwrap_err()
            .contains("deeper than 64")
    );
    assert!(json(b"{").is_err());
}

#[test]
fn toml_becomes_json_and_deep_nesting_is_refused_before_parsing() {
    let v = toml("app = \"shop\"\n[build]\nbuilder = \"nixpacks\"\nport = 8080\n[[services]]\nname = \"web\" # comment [[[\n").unwrap();
    assert_eq!(
        v,
        json!({ "app": "shop", "build": { "builder": "nixpacks", "port": 8080 }, "services": [{ "name": "web" }] })
    );
    assert_eq!(
        toml("when = 2026-12-10T10:00:00Z\n").unwrap()["when"],
        "2026-12-10T10:00:00Z"
    );
    let deep = format!("a = {}1{}\n", "[".repeat(65), "]".repeat(65));
    assert!(toml(&deep).unwrap_err().contains("deeper than 64"));
    // Brackets in strings don't count.
    assert!(toml(&format!("a = \"{}\"\n", "[".repeat(100))).is_ok());
    assert!(toml(&format!("a = '''{}'''\n", "{".repeat(100))).is_ok());
    assert!(toml("a = ").is_err());
}

#[test]
fn json_lines_are_found_by_pointer() {
    let text = b"{\n  \"name\": \"shop\",\n  \"require\": {\n    \"php\": \"^8.3\",\n    \"laravel/framework\": \"^12.0\"\n  },\n  \"list\": [1,\n    {\"a\": true}]\n}\n";
    assert_eq!(json_line(text, ""), Some(1));
    assert_eq!(json_line(text, "/name"), Some(2));
    assert_eq!(json_line(text, "/require"), Some(3));
    assert_eq!(json_line(text, "/require/php"), Some(4));
    assert_eq!(json_line(text, "/require/laravel~1framework"), Some(5));
    assert_eq!(json_line(text, "/list/1/a"), Some(8));
    assert_eq!(json_line(text, "/missing"), None);
    // Escaped quotes and keys that look like values.
    assert_eq!(
        json_line(b"{\"a\\\"b\": \"x\",\n\"c\": \"\\\"\"}", "/c"),
        Some(2)
    );
}
