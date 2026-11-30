//! JSON Canonicalization Scheme, RFC 8785 (Engine Spec §14, decision E17).
//!
//! The same JSON value always gives the same bytes, so a hash over it can be recomputed by
//! anyone, in any language:
//! - object members sorted by their names' UTF-16 code units; no whitespace;
//! - strings with only `"`, `\` and control characters escaped (the short forms where JSON has
//!   them, otherwise `\u00xx` in lowercase);
//! - numbers as IEEE-754 doubles printed the way ECMAScript's `Number.prototype.toString` does.

use serde_json::Value;

/// The canonical text of `value`.
pub fn canonical_json(value: &Value) -> String {
    let mut out = String::new();
    write_value(&mut out, value);
    out
}

fn write_value(out: &mut String, value: &Value) {
    match value {
        Value::Null => out.push_str("null"),
        Value::Bool(b) => out.push_str(if *b { "true" } else { "false" }),
        // RFC 8785 §3.2.2.3: every number is an IEEE-754 double.
        Value::Number(n) => out.push_str(&es_number(n.as_f64().unwrap_or(0.0))),
        Value::String(s) => write_string(out, s),
        Value::Array(items) => {
            out.push('[');
            for (i, item) in items.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                write_value(out, item);
            }
            out.push(']');
        }
        Value::Object(map) => {
            let mut members: Vec<(&String, &Value)> = map.iter().collect();
            members.sort_by(|a, b| a.0.encode_utf16().cmp(b.0.encode_utf16()));
            out.push('{');
            for (i, (k, v)) in members.into_iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                write_string(out, k);
                out.push(':');
                write_value(out, v);
            }
            out.push('}');
        }
    }
}

fn write_string(out: &mut String, s: &str) {
    out.push('"');
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\u{8}' => out.push_str("\\b"),
            '\u{c}' => out.push_str("\\f"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
}

/// ECMAScript `Number.prototype.toString` for a finite double (ECMA-262 §6.1.6.1.20), which
/// RFC 8785 adopts. Rust's `{:e}` gives the shortest digits that round-trip, as ECMAScript
/// requires; only the layout differs.
fn es_number(f: f64) -> String {
    if f == 0.0 || !f.is_finite() {
        return "0".into(); // -0 is "0"; JSON can't hold NaN or infinity
    }
    let (digits, exp) = shortest_digits(f.abs());
    let k = digits.len() as i32;
    // n: the decimal point's position relative to the digits (value = 0.digits × 10^n).
    let n = exp + 1;
    let body = if k <= n && n <= 21 {
        format!("{digits}{}", "0".repeat((n - k) as usize))
    } else if 0 < n && n <= 21 {
        format!("{}.{}", &digits[..n as usize], &digits[n as usize..])
    } else if -6 < n && n <= 0 {
        format!("0.{}{digits}", "0".repeat((-n) as usize))
    } else {
        let e = n - 1;
        let sign = if e < 0 { '-' } else { '+' };
        let rest = if k > 1 {
            format!(".{}", &digits[1..])
        } else {
            String::new()
        };
        format!("{}{rest}e{sign}{}", &digits[..1], e.abs())
    };
    if f < 0.0 { format!("-{body}") } else { body }
}

/// The shortest decimal digits that round-trip to `f` (positive, finite), and the exponent of
/// the first digit. When two such digit strings are equally close to `f`, ECMAScript takes the
/// even one; Rust's formatter may take the other, so ties are settled here from `f`'s exact
/// decimal expansion.
fn shortest_digits(f: f64) -> (String, i32) {
    let split = |sci: &str| -> (String, i32) {
        let (m, e) = sci.split_once('e').unwrap_or((sci, "0"));
        (
            m.chars().filter(char::is_ascii_digit).collect(),
            e.parse().unwrap_or(0),
        )
    };
    let (digits, exp) = split(&format!("{f:e}"));
    let k = digits.len();
    // A double's exact decimal expansion has at most 767 significant digits.
    let (exact, exact_exp) = split(&format!("{f:.800e}"));
    if exact_exp != exp || k >= exact.len() {
        return (digits, exp);
    }
    let (head, rest) = exact.split_at(k);
    let Ok(low) = head.parse::<u64>() else {
        return (digits, exp);
    };
    let high = low + 1;
    let fits = |c: u64| c.to_string().len() == k;
    let round_trips = |c: u64| {
        let s = c.to_string();
        format!("{}.{}e{exp}", &s[..1], &s[1..]).parse::<f64>() == Ok(f)
    };
    let below_half = rest.as_bytes()[0] < b'5';
    let tie = rest.as_bytes()[0] == b'5' && rest[1..].bytes().all(|b| b == b'0');
    let pick = if tie {
        let even = if low % 2 == 0 { low } else { high };
        Some(even)
    } else if below_half {
        Some(low)
    } else {
        Some(high)
    };
    match pick {
        Some(c) if fits(c) && round_trips(c) => (c.to_string(), exp),
        _ => (digits, exp),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    /// RFC 8785 Appendix B: IEEE-754 bit patterns and their canonical text.
    #[test]
    fn rfc8785_number_vectors() {
        let cases: &[(u64, &str)] = &[
            (0x0000000000000000, "0"),
            (0x8000000000000000, "0"),
            (0x0000000000000001, "5e-324"),
            (0x8000000000000001, "-5e-324"),
            (0x7fefffffffffffff, "1.7976931348623157e+308"),
            (0xffefffffffffffff, "-1.7976931348623157e+308"),
            (0x4340000000000000, "9007199254740992"),
            (0xc340000000000000, "-9007199254740992"),
            (0x4430000000000000, "295147905179352830000"),
            (0x44b52d02c7e14af5, "9.999999999999997e+22"),
            (0x44b52d02c7e14af6, "1e+23"),
            (0x44b52d02c7e14af7, "1.0000000000000001e+23"),
            (0x444b1ae4d6e2ef4e, "999999999999999700000"),
            (0x444b1ae4d6e2ef4f, "999999999999999900000"),
            (0x444b1ae4d6e2ef50, "1e+21"),
            (0x3eb0c6f7a0b5ed8c, "9.999999999999997e-7"),
            (0x3eb0c6f7a0b5ed8d, "0.000001"),
            (0x41b3de4355555553, "333333333.3333332"),
            (0x41b3de4355555554, "333333333.33333325"),
            (0x41b3de4355555555, "333333333.3333333"),
            (0x41b3de4355555556, "333333333.3333334"),
            (0x41b3de4355555557, "333333333.33333343"),
            (0xbecbf647612f3696, "-0.0000033333333333333333"),
            (0x43143ff3c1cb0959, "1424953923781206.2"),
        ];
        for (bits, want) in cases {
            assert_eq!(es_number(f64::from_bits(*bits)), *want, "{bits:#018x}");
        }
    }

    /// RFC 8785 §3.2.3: members sorted by UTF-16 code units (the emoji's surrogates sort
    /// before U+FB33).
    #[test]
    fn rfc8785_member_order() {
        let v: Value = serde_json::from_str(
            r#"{"€":"Euro Sign","\r":"Carriage Return","דּ":"Hebrew Letter Dalet With Dagesh",
               "1":"One","😀":"Emoji: Grinning Face","\u0080":"Control",
               "ö":"Latin Small Letter O With Diaeresis"}"#,
        )
        .unwrap();
        let keys: Vec<String> = canonical_json(&v)
            .split("\",\"")
            .map(|s| s.to_owned())
            .collect();
        let order: Vec<&str> = [
            "\r",
            "1",
            "\u{80}",
            "\u{f6}",
            "\u{20ac}",
            "\u{1f600}",
            "\u{fb33}",
        ]
        .to_vec();
        let text = canonical_json(&v);
        let mut last = 0;
        for k in order {
            let at = text
                .find(&format!("\"{}\":", k.replace('\r', "\\r")))
                .unwrap();
            assert!(at >= last, "{k:?} out of order in {text}");
            last = at;
        }
        assert!(!keys.is_empty());
    }

    /// RFC 8785 §3.2.4 sample (numbers, literals and string escapes).
    #[test]
    fn rfc8785_sample() {
        let v: Value = serde_json::from_str(
            r#"{
              "numbers": [333333333.33333329, 1E30, 4.50, 2e-3, 0.000000000000000000000000001],
              "string": "\u20ac$\u000F\u000aA'\u0042\u0022\u005c\\\"\/",
              "literals": [null, true, false]
            }"#,
        )
        .unwrap();
        assert_eq!(
            canonical_json(&v),
            r#"{"literals":[null,true,false],"numbers":[333333333.3333333,1e+30,4.5,0.002,1e-27],"string":"€$\u000f\nA'B\"\\\\\"/"}"#
        );
    }

    #[test]
    fn integers_and_nesting() {
        assert_eq!(
            canonical_json(&json!({"b": [1, {"z": 2, "a": -0.0}], "a": "x"})),
            r#"{"a":"x","b":[1,{"a":0,"z":2}]}"#
        );
    }
}
