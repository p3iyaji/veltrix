//! Composer's `content-hash` (Catalogue Spec §12.2 L1-004; E19-01, owner decision 2026-12-17).
//!
//! Composer marks `composer.lock` out of date when its `content-hash` differs from
//! `Locker::getContentHash(composer.json)`: the MD5 of PHP's `json_encode($relevant, 0)`, where
//! `$relevant` holds `composer.json`'s keys `name`, `version`, `require`, `require-dev`,
//! `conflict`, `replace`, `provide`, `minimum-stability`, `prefer-stable`, `repositories` and
//! `extra`, plus `config.platform`, sorted by key at the top level only.
//!
//! `composer.json` is decoded as PHP does (`json_decode($json, true)`): key order is kept, an
//! empty object becomes an empty array (`[]`), an object whose keys are exactly `"0"`, `"1"`, …
//! in order becomes a list, and a repeated key keeps its first position with the last value.
//! It is then encoded as `json_encode` does with no flags: `/` as `\/`, every non-ASCII
//! character as `\uXXXX` (UTF-16, lowercase hex), control characters as `\b`, `\f`, `\n`,
//! `\r`, `\t` or `\u00XX`.

use md5::{Digest, Md5};

/// JSON with its key order kept.
#[derive(Debug, Clone, PartialEq)]
enum Node {
    Null,
    Bool(bool),
    /// The number as written.
    Num(String),
    Str(String),
    Arr(Vec<Node>),
    Obj(Vec<(String, Node)>),
}

const RELEVANT: &[&str] = &[
    "name",
    "version",
    "require",
    "require-dev",
    "conflict",
    "replace",
    "provide",
    "minimum-stability",
    "prefer-stable",
    "repositories",
    "extra",
];

/// Most nesting accepted.
const MAX_DEPTH: usize = 128;

/// Composer's `content-hash` of `composer.json`; `None` if it isn't valid JSON or isn't an
/// object.
pub fn content_hash(composer_json: &[u8]) -> Option<String> {
    let text = std::str::from_utf8(composer_json).ok()?;
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let mut p = Parser {
        s: text.as_bytes(),
        at: 0,
    };
    p.ws();
    let root = p.value(0)?;
    p.ws();
    if p.at != p.s.len() {
        return None;
    }
    let Node::Obj(fields) = root else {
        return None;
    };
    let get = |k: &str| fields.iter().find(|(n, _)| n == k).map(|(_, v)| v);
    let mut relevant: Vec<(String, Node)> = RELEVANT
        .iter()
        .filter_map(|k| Some(((*k).to_owned(), get(k)?.clone())))
        .collect();
    if let Some(Node::Obj(config)) = get("config")
        && let Some((_, platform)) = config.iter().find(|(k, _)| k == "platform")
    {
        relevant.push((
            "config".to_owned(),
            Node::Obj(vec![("platform".to_owned(), platform.clone())]),
        ));
    }
    relevant.sort_by(|a, b| a.0.as_bytes().cmp(b.0.as_bytes()));
    let mut out = String::new();
    encode(&Node::Obj(relevant), &mut out);
    let digest = Md5::digest(out.as_bytes());
    Some(digest.iter().map(|b| format!("{b:02x}")).collect())
}

struct Parser<'a> {
    s: &'a [u8],
    at: usize,
}

impl Parser<'_> {
    fn ws(&mut self) {
        while self
            .s
            .get(self.at)
            .is_some_and(|c| matches!(c, b' ' | b'\t' | b'\n' | b'\r'))
        {
            self.at += 1;
        }
    }

    fn eat(&mut self, c: u8) -> Option<()> {
        (self.s.get(self.at) == Some(&c)).then(|| self.at += 1)
    }

    fn value(&mut self, depth: usize) -> Option<Node> {
        if depth > MAX_DEPTH {
            return None;
        }
        match *self.s.get(self.at)? {
            b'{' => {
                self.at += 1;
                let mut fields: Vec<(String, Node)> = Vec::new();
                self.ws();
                if self.eat(b'}').is_none() {
                    loop {
                        self.ws();
                        let key = self.string()?;
                        self.ws();
                        self.eat(b':')?;
                        self.ws();
                        let v = self.value(depth + 1)?;
                        match fields.iter_mut().find(|(k, _)| *k == key) {
                            Some(slot) => slot.1 = v,
                            None => fields.push((key, v)),
                        }
                        self.ws();
                        if self.eat(b',').is_some() {
                            continue;
                        }
                        self.eat(b'}')?;
                        break;
                    }
                }
                Some(php_array(fields))
            }
            b'[' => {
                self.at += 1;
                let mut items = Vec::new();
                self.ws();
                if self.eat(b']').is_none() {
                    loop {
                        self.ws();
                        items.push(self.value(depth + 1)?);
                        self.ws();
                        if self.eat(b',').is_some() {
                            continue;
                        }
                        self.eat(b']')?;
                        break;
                    }
                }
                Some(Node::Arr(items))
            }
            b'"' => self.string().map(Node::Str),
            b't' => self.word("true", Node::Bool(true)),
            b'f' => self.word("false", Node::Bool(false)),
            b'n' => self.word("null", Node::Null),
            _ => self.number(),
        }
    }

    fn word(&mut self, w: &str, node: Node) -> Option<Node> {
        self.s[self.at..].starts_with(w.as_bytes()).then(|| {
            self.at += w.len();
            node
        })
    }

    fn number(&mut self) -> Option<Node> {
        let start = self.at;
        while self
            .s
            .get(self.at)
            .is_some_and(|c| matches!(c, b'-' | b'+' | b'.' | b'e' | b'E' | b'0'..=b'9'))
        {
            self.at += 1;
        }
        let text = std::str::from_utf8(&self.s[start..self.at]).ok()?;
        serde_json::from_str::<serde_json::Number>(text).ok()?;
        Some(Node::Num(text.to_owned()))
    }

    fn hex4(&mut self) -> Option<u32> {
        let h = std::str::from_utf8(self.s.get(self.at..self.at + 4)?).ok()?;
        self.at += 4;
        u32::from_str_radix(h, 16).ok()
    }

    fn string(&mut self) -> Option<String> {
        self.eat(b'"')?;
        let mut out = String::new();
        loop {
            let start = self.at;
            while self
                .s
                .get(self.at)
                .is_some_and(|c| *c != b'"' && *c != b'\\' && *c >= 0x20)
            {
                self.at += 1;
            }
            out.push_str(std::str::from_utf8(&self.s[start..self.at]).ok()?);
            match *self.s.get(self.at)? {
                b'"' => {
                    self.at += 1;
                    return Some(out);
                }
                b'\\' => {
                    self.at += 1;
                    let c = *self.s.get(self.at)?;
                    self.at += 1;
                    match c {
                        b'"' => out.push('"'),
                        b'\\' => out.push('\\'),
                        b'/' => out.push('/'),
                        b'b' => out.push('\u{8}'),
                        b'f' => out.push('\u{c}'),
                        b'n' => out.push('\n'),
                        b'r' => out.push('\r'),
                        b't' => out.push('\t'),
                        b'u' => {
                            let hi = self.hex4()?;
                            let code = if (0xd800..0xdc00).contains(&hi) {
                                self.eat(b'\\')?;
                                self.eat(b'u')?;
                                let lo = self.hex4()?;
                                if !(0xdc00..0xe000).contains(&lo) {
                                    return None;
                                }
                                0x10000 + ((hi - 0xd800) << 10) + (lo - 0xdc00)
                            } else {
                                hi
                            };
                            out.push(char::from_u32(code)?);
                        }
                        _ => return None,
                    }
                }
                _ => return None,
            }
        }
    }
}

/// An object as PHP's associative array: empty or `"0"`, `"1"`, … in order is a list.
fn php_array(fields: Vec<(String, Node)>) -> Node {
    let list = fields
        .iter()
        .enumerate()
        .all(|(i, (k, _))| *k == i.to_string());
    if list {
        Node::Arr(fields.into_iter().map(|(_, v)| v).collect())
    } else {
        Node::Obj(fields)
    }
}

fn encode(node: &Node, out: &mut String) {
    match node {
        Node::Null => out.push_str("null"),
        Node::Bool(b) => out.push_str(if *b { "true" } else { "false" }),
        Node::Num(n) => out.push_str(&php_number(n)),
        Node::Str(s) => encode_str(s, out),
        Node::Arr(items) => {
            out.push('[');
            for (i, v) in items.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                encode(v, out);
            }
            out.push(']');
        }
        Node::Obj(fields) => {
            out.push('{');
            for (i, (k, v)) in fields.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                encode_str(k, out);
                out.push(':');
                encode(v, out);
            }
            out.push('}');
        }
    }
}

/// A number as PHP re-encodes it (`serialize_precision = -1`): integers as written (without a
/// leading `+` or `-0`); other numbers as the shortest float that reads back the same, in
/// decimal with `.0` when whole, or as `1.5e-5` / `1.0e+15` when the exponent is below -4 or
/// 15 and above.
fn php_number(n: &str) -> String {
    if !n.contains(['.', 'e', 'E'])
        && let Ok(i) = n.parse::<i64>()
    {
        return i.to_string();
    }
    let Ok(f) = n.parse::<f64>() else {
        return n.to_owned();
    };
    if f == 0.0 {
        return if f.is_sign_negative() { "-0.0" } else { "0.0" }.to_owned();
    }
    let exponent = f.abs().log10().floor() as i32;
    if (-4..15).contains(&exponent) {
        let s = f.to_string();
        return if s.contains('.') { s } else { format!("{s}.0") };
    }
    let s = format!("{f:e}");
    match s.split_once('e') {
        Some((m, e)) => {
            let m = if m.contains('.') {
                m.to_owned()
            } else {
                format!("{m}.0")
            };
            let e = if e.starts_with('-') {
                e.to_owned()
            } else {
                format!("+{e}")
            };
            format!("{m}e{e}")
        }
        None => s,
    }
}

fn encode_str(s: &str, out: &mut String) {
    out.push('"');
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '/' => out.push_str("\\/"),
            '\u{8}' => out.push_str("\\b"),
            '\u{c}' => out.push_str("\\f"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 || (c as u32) > 0x7f => {
                let mut buf = [0u16; 2];
                for unit in c.encode_utf16(&mut buf) {
                    out.push_str(&format!("\\u{unit:04x}"));
                }
            }
            c => out.push(c),
        }
    }
    out.push('"');
}

#[cfg(test)]
mod tests {
    use super::*;

    fn encoded(json: &str) -> String {
        let mut p = Parser {
            s: json.as_bytes(),
            at: 0,
        };
        let mut out = String::new();
        encode(&p.value(0).unwrap(), &mut out);
        out
    }

    #[test]
    fn values_encode_as_php_does() {
        assert_eq!(
            encoded(r#"{"b": "x/y", "a": {}, "c": [], "d": {"0": 1, "1": 2}}"#),
            r#"{"b":"x\/y","a":[],"c":[],"d":[1,2]}"#
        );
        assert_eq!(encoded("\"\u{e9}\u{1f600}\\n\\u0001\""), {
            let bs = '\\';
            format!("\"{bs}u00e9{bs}ud83d{bs}ude00{bs}n{bs}u0001\"")
        });
        assert_eq!(encoded(r#"{"a": 1, "a": 2, "b": 3}"#), r#"{"a":2,"b":3}"#);
        assert_eq!(
            encoded("[1.0, 1.5, 10, -3, 2e3, 0.1, 1e15, 1.5e-5, -0]"),
            "[1.0,1.5,10,-3,2000.0,0.1,1.0e+15,1.5e-5,0]"
        );
        assert_eq!(encoded(r#"{"1": "x"}"#), r#"{"1":"x"}"#);
        assert_eq!(encoded(r#""\u007f~""#), "\"\u{7f}~\"");
    }

    #[test]
    fn only_the_relevant_keys_count_and_are_sorted() {
        let a = br#"{"require": {"php": "^8.2"}, "name": "a/b", "description": "x", "config": {"sort-packages": true}}"#;
        let b =
            br#"{"name": "a/b", "description": "y", "require": {"php": "^8.2"}, "scripts": {}}"#;
        assert_eq!(content_hash(a), content_hash(b));
        // Hashes `{"name":"a\/b","require":{"php":"^8.2"}}`.
        assert_eq!(
            content_hash(a).unwrap(),
            "f9392978c02f80cb37b9f00e47758dcd",
            "as Python's hashlib.md5 gives"
        );
        // `config.platform` counts; nested order counts.
        let c = br#"{"name": "a/b", "require": {"php": "^8.2"}, "config": {"platform": {"php": "8.2.15"}}}"#;
        assert_ne!(content_hash(c), content_hash(b));
        let d = br#"{"require": {"laravel/framework": "^12", "php": "^8.2"}}"#;
        let e = br#"{"require": {"php": "^8.2", "laravel/framework": "^12"}}"#;
        assert_ne!(content_hash(d), content_hash(e));
    }

    #[test]
    fn invalid_json_has_no_hash() {
        for bad in [&b"{"[..], b"[1]", b"{\"a\": 1} x", b"{\"a\": tru}", b"\xff"] {
            assert_eq!(content_hash(bad), None, "{bad:?}");
        }
        let deep = format!("{}{}", "[".repeat(200), "]".repeat(200));
        assert_eq!(content_hash(format!("{{\"a\":{deep}}}").as_bytes()), None);
    }
}
