//! Trusted proxies and the CSRF rename (Discovery Spec §9.2a, spike S10; E15-08, owner decisions
//! 2026-12-10).
//!
//! - **Trusted proxies:** every deployment puts the edge Caddy in front of the app, so Laravel
//!   must trust its forwarded headers. When the `laravel.http` detector finds no
//!   `http.trust_proxies`, discovery warns (`DISCOVERY_TRUST_PROXIES_MISSING`) and, when it can
//!   see where, proposes the change as a [`CodeChange`]:
//!   - Laravel 11 and later: `$middleware->trustProxies(at: '*');` at the start of
//!     `withMiddleware` in `bootstrap/app.php`, replacing its `//` placeholder; or a new
//!     `withMiddleware` (and its `use`) before `withExceptions` or `create()`;
//!   - Laravel 10 and earlier: `protected $proxies = '*';` in
//!     `app/Http/Middleware/TrustProxies.php`.
//!
//!   Trusting every source is safe because the app container is reachable only on the internal
//!   network. The change is only proposed: E17-03 writes it once the user confirms, and only if
//!   the file still has `base_sha256`. Until then the warning stays (readiness picks it up).
//! - **CSRF rename:** Laravel 13 calls the middleware `PreventRequestForgery`; code that still
//!   names `ValidateCsrfToken` (to exempt routes, say) has no effect there, so a Laravel 13 app
//!   that does gets `DISCOVERY_CSRF_RENAMED`.

use regex::Regex;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

use super::index::Index;
use super::resolve::Profile;

/// A proposed change to one of the app's own files.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CodeChange {
    /// What it's for: `laravel.trust_proxies`.
    pub id: String,
    /// Relative to the app's root.
    pub file: String,
    /// `sha256:<hex>` of the file the change was computed from.
    pub base_sha256: String,
    /// What the change does, for the user.
    pub description: String,
    /// A unified diff, for the preview.
    pub diff: String,
    /// The whole file after the change.
    pub content: String,
}

impl CodeChange {
    pub fn json(&self) -> Value {
        json!({
            "id": self.id,
            "file": self.file,
            "base_sha256": self.base_sha256,
            "description": self.description,
            "diff": self.diff,
            "content": self.content,
        })
    }
}

pub(crate) fn sha256(bytes: &[u8]) -> String {
    let mut s = String::from("sha256:");
    for b in Sha256::digest(bytes) {
        s.push_str(&format!("{b:02x}"));
    }
    s
}

/// The biggest file a diff is computed for, in lines.
const MAX_DIFF_LINES: usize = 2000;

/// A unified diff of `old` and `new` (three lines of context), or `None` if either is too long.
pub fn unified_diff(path: &str, old: &str, new: &str) -> Option<String> {
    let a: Vec<&str> = old.split_inclusive('\n').collect();
    let b: Vec<&str> = new.split_inclusive('\n').collect();
    if a.len() > MAX_DIFF_LINES || b.len() > MAX_DIFF_LINES {
        return None;
    }
    // Longest common subsequence, from the end.
    let mut lcs = vec![vec![0u32; b.len() + 1]; a.len() + 1];
    for i in (0..a.len()).rev() {
        for j in (0..b.len()).rev() {
            lcs[i][j] = if a[i] == b[j] {
                lcs[i + 1][j + 1] + 1
            } else {
                lcs[i + 1][j].max(lcs[i][j + 1])
            };
        }
    }
    // The edit script: (kind, old index, new index), kind ' ', '-' or '+'.
    let mut ops: Vec<(char, usize, usize)> = Vec::new();
    let (mut i, mut j) = (0, 0);
    while i < a.len() || j < b.len() {
        if i < a.len() && j < b.len() && a[i] == b[j] {
            ops.push((' ', i, j));
            i += 1;
            j += 1;
        } else if i < a.len() && (j == b.len() || lcs[i + 1][j] >= lcs[i][j + 1]) {
            // Removals before additions, as diff prints them.
            ops.push(('-', i, j));
            i += 1;
        } else {
            ops.push(('+', i, j));
            j += 1;
        }
    }
    let line = |op: &(char, usize, usize)| {
        let text = if op.0 == '+' { b[op.2] } else { a[op.1] };
        let mut l = format!("{}{text}", op.0);
        if !l.ends_with('\n') {
            l.push_str("\n\\ No newline at end of file\n");
        }
        l
    };
    let mut out = format!("--- a/{path}\n+++ b/{path}\n");
    let changed: Vec<usize> = (0..ops.len()).filter(|&k| ops[k].0 != ' ').collect();
    let mut k = 0;
    while k < changed.len() {
        // A hunk: changes no more than six context lines apart.
        let start = changed[k].saturating_sub(3);
        let mut end = changed[k];
        while k + 1 < changed.len() && changed[k + 1] <= end + 7 {
            k += 1;
            end = changed[k];
        }
        let end = (end + 4).min(ops.len());
        let hunk = &ops[start..end];
        let old_count = hunk.iter().filter(|o| o.0 != '+').count();
        let new_count = hunk.iter().filter(|o| o.0 != '-').count();
        let old_start = if old_count == 0 {
            hunk[0].1
        } else {
            hunk[0].1 + 1
        };
        let new_start = if new_count == 0 {
            hunk[0].2
        } else {
            hunk[0].2 + 1
        };
        out.push_str(&format!(
            "@@ -{old_start},{old_count} +{new_start},{new_count} @@\n"
        ));
        for op in hunk {
            out.push_str(&line(op));
        }
        k += 1;
    }
    Some(out)
}

/// `bootstrap/app.php` with the proxies trusted, if its shape is one discovery knows.
fn trust_in_bootstrap(text: &str) -> Option<String> {
    // An existing withMiddleware closure: trust at its start.
    let open = Regex::new(
        r"(?m)^([ \t]*)->withMiddleware\(\s*(?:static\s+)?function\s*\(\s*(?:[\\A-Za-z_]+\s+)?\$([A-Za-z_][A-Za-z0-9_]*)\s*\)\s*(?::\s*void\s*)?\{[ \t]*\n",
    )
    .ok()?;
    if let Some(c) = open.captures(text) {
        let whole = c.get(0)?;
        let indent = format!("{}    ", &c[1]);
        let statement = format!("{indent}${}->trustProxies(at: '*');\n", &c[2]);
        let rest = &text[whole.end()..];
        // Replace the skeleton's `//` placeholder rather than keep it.
        let first = rest.split_inclusive('\n').next().unwrap_or("");
        let skip = if first.trim() == "//" { first.len() } else { 0 };
        return Some(format!(
            "{}{statement}{}",
            &text[..whole.end()],
            &rest[skip..]
        ));
    }
    if text.contains("->withMiddleware(") {
        // Some other form (an arrow function, a callable): leave it to the user.
        return None;
    }
    // No withMiddleware: add one before withExceptions or create().
    let anchor = Regex::new(r"(?m)^([ \t]*)->(?:withExceptions\(|create\(\))").ok()?;
    let c = anchor.captures(text)?;
    let at = c.get(0)?.start();
    let indent = &c[1];
    let block = format!(
        "{indent}->withMiddleware(function (Middleware $middleware): void {{\n{indent}    $middleware->trustProxies(at: '*');\n{indent}}})\n"
    );
    let mut out = format!("{}{block}{}", &text[..at], &text[at..]);
    let import = "use Illuminate\\Foundation\\Configuration\\Middleware;";
    if !out.contains(import) {
        let uses = Regex::new(r"(?m)^use [^;\n]+;\n").ok()?;
        let after = uses.find_iter(&out).last().map(|m| m.end())?;
        out.insert_str(after, &format!("{import}\n"));
    }
    Some(out)
}

/// `TrustProxies.php` (Laravel 10 and earlier) trusting every proxy.
fn trust_in_middleware(text: &str) -> Option<String> {
    let unset = Regex::new(r"(?m)^([ \t]*)protected \$proxies;[ \t]*$").ok()?;
    let c = unset.captures(text)?;
    let m = c.get(0)?;
    Some(format!(
        "{}{}protected $proxies = '*';{}",
        &text[..m.start()],
        &c[1],
        &text[m.end()..]
    ))
}

/// The Laravel major version, from the locked framework or its constraint.
fn laravel_major(p: &Profile) -> Option<u64> {
    let text = |k: &str| {
        p.fields
            .get(k)
            .and_then(|f| f.value.as_ref())
            .and_then(Value::as_str)
            .map(str::to_owned)
    };
    let v = text("framework.version_locked").or_else(|| text("framework.version_constraint"))?;
    let digits: String = v
        .trim_start_matches(|c: char| !c.is_ascii_digit())
        .chars()
        .take_while(char::is_ascii_digit)
        .collect();
    digits.parse().ok()
}

fn flag(p: &Profile, key: &str) -> bool {
    p.fields.get(key).and_then(|f| f.value.as_ref()) == Some(&json!(true))
}

const MISSING: &str = "Laravel doesn't trust the proxy in front of it yet, so behind VELTRIX's edge it would build http:// URLs and see the proxy's address instead of each visitor's.";

/// Adds the trusted-proxies change and warnings for a Laravel app.
pub fn propose(index: &Index, p: &mut Profile) {
    let major = laravel_major(p);
    if major.is_some_and(|m| m >= 13) && flag(p, "http.csrf.validate_csrf_token") {
        p.warnings.push((
            "DISCOVERY_CSRF_RENAMED".into(),
            "Laravel 13 renamed the CSRF middleware to PreventRequestForgery: code that still names ValidateCsrfToken (for example to exempt a route) has no effect.".into(),
        ));
    }
    if flag(p, "http.trust_proxies") {
        return;
    }
    let read = |path: &str| index.read(path).and_then(|b| String::from_utf8(b).ok());
    let (file, changed) = if let Some(text) =
        read("bootstrap/app.php").filter(|t| t.contains("Application::configure("))
    {
        let new = trust_in_bootstrap(&text);
        ("bootstrap/app.php", new.map(|n| (text, n)))
    } else if let Some(text) = read("app/Http/Middleware/TrustProxies.php") {
        let new = trust_in_middleware(&text);
        (
            "app/Http/Middleware/TrustProxies.php",
            new.map(|n| (text, n)),
        )
    } else {
        ("bootstrap/app.php", None)
    };
    match changed.and_then(|(old, new)| unified_diff(file, &old, &new).map(|d| (old, new, d))) {
        Some((old, new, diff)) => {
            p.code_changes.push(CodeChange {
                id: "laravel.trust_proxies".into(),
                file: file.into(),
                base_sha256: sha256(old.as_bytes()),
                description: "Trust the forwarded headers from VELTRIX's edge proxy. Only the proxy can reach the app, on the internal network.".into(),
                diff,
                content: new,
            });
            p.warnings.push((
                "DISCOVERY_TRUST_PROXIES_MISSING".into(),
                format!("{MISSING} A change to {file} is proposed."),
            ));
        }
        None => p.warnings.push((
            "DISCOVERY_TRUST_PROXIES_MISSING".into(),
            format!(
                "{MISSING} Add $middleware->trustProxies(at: '*'); to withMiddleware in bootstrap/app.php (or set protected $proxies = '*'; in app/Http/Middleware/TrustProxies.php before Laravel 11)."
            ),
        )),
    }
}

#[cfg(test)]
mod tests;
