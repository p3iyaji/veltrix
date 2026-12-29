//! Secret masking (Engine Spec §12.2; backlog E06-07).
//!
//! - **What is masked:** every secret value the engine releases to a job, registered with
//!   [`Masking::protect`] before it is released, plus derived forms: base64 (standard and
//!   URL-safe, with and without padding, at each of the three byte alignments a value can have
//!   inside longer encoded data), URL-encoded (`%XX` and form `+`), and JSON-escaped. Each line
//!   of a multi-line value is a pattern too, because output is masked line by line.
//! - **How:** one Aho–Corasick automaton per job, leftmost-longest. A match becomes `•••[NAME]`.
//!   [`StreamMasker`] masks output that arrives in chunks, holding back a carry-over of the
//!   longest pattern's length minus one so a value split across chunks is still caught.
//! - **Short values:** a pattern shorter than [`MIN_SECRET_LEN`] characters isn't matched
//!   (too many false positives); [`Masking::weak`] lists those secrets so readiness can warn.
//! - **Where:** log lines (through [`crate::joblogs::Masker`]), progress events, and job results
//!   and errors before they are stored.
//!
//! The automaton holds copies of the values in ordinary memory for as long as the job runs;
//! they are dropped (not zeroised) when it ends.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, MutexGuard};

use aho_corasick::{AhoCorasick, MatchKind};
use secrecy::{ExposeSecret, SecretString};
use serde_json::Value;

use crate::joblogs::Masker;

/// Shortest pattern matched, in characters (§12.2).
pub const MIN_SECRET_LEN: usize = 6;
/// What replaces a match: `•••[NAME]`.
pub const MASK: &str = "•••";

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}

pub(crate) const STANDARD: &[u8; 64] =
    b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
pub(crate) const URL_SAFE: &[u8; 64] =
    b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";

pub(crate) fn base64(bytes: &[u8], alphabet: &[u8; 64], pad: bool) -> String {
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let b = [
            chunk[0],
            chunk.get(1).copied().unwrap_or(0),
            chunk.get(2).copied().unwrap_or(0),
        ];
        let n = (u32::from(b[0]) << 16) | (u32::from(b[1]) << 8) | u32::from(b[2]);
        let chars = chunk.len() + 1;
        for i in 0..4 {
            if i < chars {
                out.push(alphabet[((n >> (18 - 6 * i)) & 63) as usize] as char);
            } else if pad {
                out.push('=');
            }
        }
    }
    out
}

/// The base64 text that `value` always produces wherever it sits in longer encoded data:
/// for each alignment (0, 1 or 2 bytes before it), the characters that depend only on it.
fn base64_forms(value: &[u8], alphabet: &[u8; 64]) -> Vec<String> {
    let mut out = vec![
        base64(value, alphabet, true),
        base64(value, alphabet, false),
    ];
    for lead in 1..3usize {
        let mut padded = vec![0u8; lead];
        padded.extend_from_slice(value);
        let encoded = base64(&padded, alphabet, false);
        // Characters touching the leading bytes, and the last one (it may mix in what
        // follows), aren't the value's alone.
        let skip = (lead * 8).div_ceil(6);
        let whole = (padded.len() * 8) / 6;
        if whole > skip {
            out.push(encoded[skip..whole].to_owned());
        }
    }
    let whole = (value.len() * 8) / 6;
    out.push(base64(value, alphabet, false)[..whole].to_owned());
    out
}

fn url_encoded(value: &str, plus_for_space: bool) -> String {
    let mut out = String::with_capacity(value.len() * 3);
    for b in value.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(b as char);
            }
            b' ' if plus_for_space => out.push('+'),
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

/// Every form of `value` to mask (§12.2), at least [`MIN_SECRET_LEN`] characters long.
pub fn forms(value: &str) -> Vec<String> {
    let mut out = vec![value.to_owned()];
    out.extend(value.lines().map(str::to_owned));
    for alphabet in [STANDARD, URL_SAFE] {
        out.extend(base64_forms(value.as_bytes(), alphabet));
    }
    out.push(url_encoded(value, false));
    out.push(url_encoded(value, true));
    out.push(url_encoded(value, false).to_lowercase_hex());
    if let Ok(json) = serde_json::to_string(value) {
        out.push(json[1..json.len() - 1].to_owned());
    }
    out.retain(|f| f.chars().count() >= MIN_SECRET_LEN);
    out.sort();
    out.dedup();
    out
}

trait LowerHex {
    fn to_lowercase_hex(&self) -> String;
}

impl LowerHex for String {
    /// `%2F` → `%2f`, leaving everything else as it is.
    fn to_lowercase_hex(&self) -> String {
        let mut out = String::with_capacity(self.len());
        let mut hex = 0;
        for c in self.chars() {
            if c == '%' {
                hex = 2;
                out.push(c);
            } else if hex > 0 {
                hex -= 1;
                out.push(c.to_ascii_lowercase());
            } else {
                out.push(c);
            }
        }
        out
    }
}

/// One job's secrets as an automaton.
pub struct SecretSet {
    automaton: Option<AhoCorasick>,
    /// The replacement for each pattern.
    replacements: Vec<String>,
    /// The longest pattern, in bytes.
    longest: usize,
    /// Every (name, value) registered, to rebuild with more.
    secrets: Vec<(String, SecretString)>,
    weak: Vec<String>,
}

impl std::fmt::Debug for SecretSet {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SecretSet")
            .field("secrets", &self.secrets.len())
            .field("weak", &self.weak)
            .finish()
    }
}

impl SecretSet {
    /// A set of `(name, value)` secrets.
    pub fn new(secrets: Vec<(String, SecretString)>) -> Self {
        let mut patterns = Vec::new();
        let mut replacements = Vec::new();
        let mut weak = Vec::new();
        for (name, value) in &secrets {
            let value = value.expose_secret();
            if value.chars().count() < MIN_SECRET_LEN {
                weak.push(name.clone());
            }
            for form in forms(value) {
                patterns.push(form);
                replacements.push(format!("{MASK}[{name}]"));
            }
        }
        let longest = patterns.iter().map(String::len).max().unwrap_or(0);
        let automaton = if patterns.is_empty() {
            None
        } else {
            AhoCorasick::builder()
                .match_kind(MatchKind::LeftmostLongest)
                .build(&patterns)
                .map_err(|e| tracing::error!("can't build the masking automaton: {e}"))
                .ok()
        };
        Self {
            automaton,
            replacements,
            longest,
            secrets,
            weak,
        }
    }

    /// `text` with every match replaced.
    pub fn mask(&self, text: &str) -> String {
        match &self.automaton {
            Some(ac) => ac.replace_all(text, &self.replacements),
            None => text.to_owned(),
        }
    }

    /// Masks `buf` up to `upto` (a char boundary): matches that start before it are replaced
    /// whole. Returns the masked text and how many bytes of `buf` it consumed.
    fn mask_prefix(&self, buf: &str, upto: usize) -> (String, usize) {
        let Some(ac) = &self.automaton else {
            return (buf[..upto].to_owned(), upto);
        };
        let mut out = String::with_capacity(upto);
        let mut at = 0;
        for m in ac.find_iter(buf) {
            if m.start() >= upto {
                break;
            }
            out.push_str(&buf[at..m.start()]);
            out.push_str(&self.replacements[m.pattern().as_usize()]);
            at = m.end();
        }
        let end = upto.max(at);
        if at < end {
            out.push_str(&buf[at..end]);
        }
        (out, end)
    }

    /// Secrets too short to mask.
    pub fn weak(&self) -> &[String] {
        &self.weak
    }

    /// Masks a JSON value's strings (and object keys).
    pub fn mask_value(&self, v: &Value) -> Value {
        match v {
            Value::String(s) => Value::String(self.mask(s)),
            Value::Array(a) => Value::Array(a.iter().map(|x| self.mask_value(x)).collect()),
            Value::Object(m) => Value::Object(
                m.iter()
                    .map(|(k, x)| (self.mask(k), self.mask_value(x)))
                    .collect(),
            ),
            other => other.clone(),
        }
    }
}

/// Masks output that arrives in chunks (§12.2): text is held back until no secret can still
/// be completed by the next chunk.
#[derive(Debug)]
pub struct StreamMasker {
    set: Arc<SecretSet>,
    carry: String,
}

impl StreamMasker {
    /// A stream masked with `set`.
    pub fn new(set: Arc<SecretSet>) -> Self {
        Self {
            set,
            carry: String::new(),
        }
    }

    /// Adds `chunk`; returns the text that is safe to pass on.
    pub fn push(&mut self, chunk: &str) -> String {
        self.carry.push_str(chunk);
        let keep = self.set.longest.saturating_sub(1);
        let mut upto = self.carry.len().saturating_sub(keep);
        while !self.carry.is_char_boundary(upto) {
            upto -= 1;
        }
        let (out, used) = self.set.mask_prefix(&self.carry, upto);
        self.carry.drain(..used);
        out
    }

    /// The rest, at the end of the stream.
    pub fn finish(&mut self) -> String {
        let rest = std::mem::take(&mut self.carry);
        self.set.mask(&rest)
    }
}

/// Each running job's secrets (see the module docs). The engine's [`Masker`].
#[derive(Debug, Default)]
pub struct Masking {
    jobs: Mutex<HashMap<[u8; 16], Arc<SecretSet>>>,
}

impl Masking {
    /// No secrets yet.
    pub fn new() -> Arc<Self> {
        Arc::new(Self::default())
    }

    /// Registers secret `name` = `value` for job `job`: call it before the value is released
    /// to the job. Returns whether it is long enough to be masked.
    pub fn protect(&self, job: [u8; 16], name: &str, value: &SecretString) -> bool {
        let mut jobs = lock(&self.jobs);
        let mut secrets = jobs
            .get(&job)
            .map(|s| s.secrets.clone())
            .unwrap_or_default();
        secrets.push((name.to_owned(), value.clone()));
        let set = SecretSet::new(secrets);
        let strong = !set.weak.iter().any(|w| w == name);
        if !strong {
            tracing::warn!(
                secret = name,
                "secret shorter than 6 characters isn't masked"
            );
        }
        jobs.insert(job, Arc::new(set));
        strong
    }

    /// Job `job`'s secrets, if any.
    pub fn set(&self, job: &[u8; 16]) -> Option<Arc<SecretSet>> {
        lock(&self.jobs).get(job).cloned()
    }

    /// Secrets of job `job` too short to mask (for readiness warnings).
    pub fn weak(&self, job: &[u8; 16]) -> Vec<String> {
        self.set(job).map(|s| s.weak.clone()).unwrap_or_default()
    }

    /// Drops job `job`'s secrets (it has ended).
    pub fn forget(&self, job: &[u8; 16]) {
        lock(&self.jobs).remove(job);
    }

    /// `v` with job `job`'s secrets masked in every string.
    pub fn mask_value(&self, job: &[u8; 16], v: &Value) -> Value {
        match self.set(job) {
            Some(set) => set.mask_value(v),
            None => v.clone(),
        }
    }
}

impl Masker for Masking {
    fn mask(&self, job: &[u8; 16], line: &str) -> String {
        match self.set(job) {
            Some(set) => set.mask(line),
            None => line.to_owned(),
        }
    }
    fn mask_value(&self, job: &[u8; 16], v: &Value) -> Value {
        Masking::mask_value(self, job, v)
    }
    fn protect(&self, job: [u8; 16], name: &str, value: &SecretString) -> bool {
        Masking::protect(self, job, name, value)
    }
    fn forget(&self, job: &[u8; 16]) {
        Masking::forget(self, job);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn secret(v: &str) -> SecretString {
        SecretString::from(v.to_owned())
    }

    fn set(pairs: &[(&str, &str)]) -> Arc<SecretSet> {
        Arc::new(SecretSet::new(
            pairs
                .iter()
                .map(|(n, v)| ((*n).to_owned(), secret(v)))
                .collect(),
        ))
    }

    #[test]
    fn base64_matches_the_reference_vectors() {
        assert_eq!(base64(b"foobar", STANDARD, true), "Zm9vYmFy");
        assert_eq!(base64(b"fooba", STANDARD, true), "Zm9vYmE=");
        assert_eq!(base64(b"foob", STANDARD, false), "Zm9vYg");
        assert_eq!(base64(&[0xfb, 0xff], URL_SAFE, false), "-_8");
    }

    #[test]
    fn values_and_their_encodings_are_masked_with_the_name() {
        let s = set(&[("db_password", "p@ss w/rd\"1")]);
        let plain = "p@ss w/rd\"1";
        let cases = [
            format!("password={plain}"),
            format!("auth: {}", base64(plain.as_bytes(), STANDARD, true)),
            format!("auth: {}", base64(plain.as_bytes(), URL_SAFE, false)),
            format!("url: https://x/?p={}", url_encoded(plain, false)),
            format!("form: p={}", url_encoded(plain, true)),
            format!("form: p={}", url_encoded(plain, false).to_lowercase_hex()),
            format!(r#"{{"p":{}}}"#, serde_json::to_string(plain).unwrap()),
        ];
        for text in cases {
            let masked = s.mask(&text);
            assert!(masked.contains("•••[db_password]"), "{text} → {masked}");
            assert!(!masked.contains("w/rd"), "{text} → {masked}");
        }
        // Inside longer base64 (Basic auth: user:password), at any alignment.
        for user in ["a", "ab", "abc"] {
            let basic = base64(format!("{user}:{plain}").as_bytes(), STANDARD, true);
            let masked = s.mask(&format!("Authorization: Basic {basic}"));
            assert!(masked.contains("•••[db_password]"), "{user}: {masked}");
        }
    }

    #[test]
    fn short_secrets_are_reported_not_masked() {
        let m = Masking::new();
        assert!(!m.protect([1; 16], "PIN", &secret("12345")));
        assert!(m.protect([1; 16], "TOKEN", &secret("abcdef")));
        assert_eq!(m.weak(&[1; 16]), ["PIN"]);
        assert_eq!(
            m.mask(&[1; 16], "pin 12345 token abcdef"),
            "pin 12345 token •••[TOKEN]"
        );
        // Other jobs aren't affected; forgetting drops them.
        assert_eq!(m.mask(&[2; 16], "abcdef"), "abcdef");
        m.forget(&[1; 16]);
        assert_eq!(m.mask(&[1; 16], "abcdef"), "abcdef");
    }

    #[test]
    fn multi_line_secrets_are_masked_line_by_line_and_json_everywhere() {
        let key = "-----BEGIN KEY-----\nMIIEvQIBADANBgkqhkiG9w0BAQEF\n-----END KEY-----";
        let s = set(&[("ssh_key", key)]);
        assert_eq!(s.mask("MIIEvQIBADANBgkqhkiG9w0BAQEF"), "•••[ssh_key]");
        let v = serde_json::json!({ "out": ["x MIIEvQIBADANBgkqhkiG9w0BAQEF"], "n": 1 });
        assert_eq!(
            s.mask_value(&v),
            serde_json::json!({ "out": ["x •••[ssh_key]"], "n": 1 })
        );
    }

    /// xorshift64*: deterministic, no dependency.
    struct Rng(u64);
    impl Rng {
        fn next(&mut self) -> u64 {
            self.0 ^= self.0 >> 12;
            self.0 ^= self.0 << 25;
            self.0 ^= self.0 >> 27;
            self.0.wrapping_mul(0x2545_F491_4F6C_DD1D)
        }
        fn below(&mut self, n: usize) -> usize {
            (self.next() % n as u64) as usize
        }
        fn text(&mut self, len: usize) -> String {
            const CHARS: &[char] = &[
                'a', 'b', 'z', 'Q', '0', '9', ' ', '/', '+', '=', '%', '"', '\\', '-', '_', 'é',
                '•', '\n',
            ];
            (0..len).map(|_| CHARS[self.below(CHARS.len())]).collect()
        }
    }

    #[test]
    fn property_a_secret_never_comes_through_whatever_the_chunking() {
        let mut rng = Rng(0x9E37_79B9_7F4A_7C15);
        for case in 0..400 {
            let value: String = {
                let len = MIN_SECRET_LEN + rng.below(30);
                let mut v = rng.text(len).replace('\n', "x");
                // Keep it distinctive so the noise around it can't form it by chance.
                v.insert_str(0, "S3c");
                v
            };
            let s = set(&[("S", &value)]);
            let encoded = [
                value.clone(),
                base64(value.as_bytes(), STANDARD, true),
                url_encoded(&value, false),
            ];
            let mut input = String::new();
            for _ in 0..3 {
                let n = rng.below(50);
                input.push_str(&rng.text(n));
                input.push_str(&encoded[rng.below(encoded.len())]);
            }
            let n = rng.below(50);
            input.push_str(&rng.text(n));

            // Random chunks, cut on char boundaries.
            let mut stream = StreamMasker::new(Arc::clone(&s));
            let mut out = String::new();
            let mut rest = input.as_str();
            while !rest.is_empty() {
                let mut n = 1 + rng.below(rest.len().min(40));
                while !rest.is_char_boundary(n) {
                    n += 1;
                }
                let (chunk, tail) = rest.split_at(n);
                out.push_str(&stream.push(chunk));
                rest = tail;
            }
            out.push_str(&stream.finish());

            for form in &encoded {
                assert!(
                    !out.contains(form.as_str()),
                    "case {case}: {form:?} in {out:?}"
                );
            }
            assert!(out.matches("•••[S]").count() >= 3, "case {case}: {out:?}");
            // Chunking changes nothing: the same as masking it whole.
            assert_eq!(out, s.mask(&input), "case {case}");
        }
    }

    #[test]
    fn text_without_secrets_streams_through_unchanged() {
        let s = set(&[("S", "no-such-value")]);
        let mut stream = StreamMasker::new(s);
        let mut out = String::new();
        for chunk in ["hello ", "wor", "ld\n", "ééé", ""] {
            out.push_str(&stream.push(chunk));
        }
        out.push_str(&stream.finish());
        assert_eq!(out, "hello world\nééé");
    }
}
