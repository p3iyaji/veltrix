//! `.env` files (Discovery Spec §6.2 `env_file`, §12; E14-02).
//!
//! Laravel/dotenv syntax: `NAME=value`, optional `export `, `#` comments, single quotes
//! (literal), double quotes (escapes; may span lines), unquoted values up to an inline ` #`
//! comment. **Names only** (DS5): for `.env` and other real environment files, values are
//! skipped while reading and never copied, so they can't reach facts, logs or the database.
//! Example files (`.env.example`, `.env.sample`, `.env.dist`) are read with their values.

/// One variable.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Var {
    pub name: String,
    /// `None` in names-only mode.
    pub value: Option<String>,
    /// The line (1-based) it is on.
    pub line: usize,
}

fn valid_name(n: &str) -> bool {
    let mut c = n.chars();
    c.next()
        .is_some_and(|f| f.is_ascii_alphabetic() || f == '_')
        && c.all(|ch| ch.is_ascii_alphanumeric() || ch == '_' || ch == '.')
}

/// The variables in `text`; with `names_only`, their values are never read.
pub fn parse(text: &str, names_only: bool) -> Vec<Var> {
    let mut out = Vec::new();
    let lines: Vec<&str> = text.lines().collect();
    let mut i = 0;
    while i < lines.len() {
        let start = i;
        let raw = lines[i].trim_start();
        i += 1;
        if raw.is_empty() || raw.starts_with('#') {
            continue;
        }
        let raw = raw.strip_prefix("export ").map_or(raw, str::trim_start);
        let Some((name, rest)) = raw.split_once('=') else {
            continue;
        };
        let name = name.trim_end();
        if !valid_name(name) {
            continue;
        }
        let rest = rest.trim_start();
        // A double-quoted value may continue on the next lines: find where it ends, whether
        // or not it is kept.
        let mut value = String::new();
        if let Some(q) = rest.strip_prefix('"') {
            let mut text = q.to_owned();
            loop {
                if let Some(end) = closing_quote(&text) {
                    text.truncate(end);
                    break;
                }
                if i >= lines.len() {
                    break;
                }
                text.push('\n');
                text.push_str(lines[i]);
                i += 1;
            }
            if !names_only {
                value = unescape(&text);
            }
        } else if !names_only {
            if let Some(q) = rest.strip_prefix('\'') {
                value = q.split_once('\'').map_or(q, |(v, _)| v).to_owned();
            } else {
                let v = rest.split_once(" #").map_or(rest, |(v, _)| v);
                value = v.trim_end().to_owned();
            }
        }
        out.push(Var {
            name: name.to_owned(),
            value: (!names_only).then_some(value),
            line: start + 1,
        });
    }
    out
}

/// The index of the unescaped `"` that closes a double-quoted value.
fn closing_quote(s: &str) -> Option<usize> {
    let mut escaped = false;
    for (i, c) in s.char_indices() {
        match c {
            '\\' if !escaped => escaped = true,
            '"' if !escaped => return Some(i),
            _ => escaped = false,
        }
    }
    None
}

fn unescape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut chars = s.chars();
    while let Some(c) = chars.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        match chars.next() {
            Some('n') => out.push('\n'),
            Some('t') => out.push('\t'),
            Some('"') => out.push('"'),
            Some('\\') => out.push('\\'),
            Some(other) => {
                out.push('\\');
                out.push(other);
            }
            None => out.push('\\'),
        }
    }
    out
}

#[cfg(test)]
mod tests;
