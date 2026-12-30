//! Env files for Docker Compose on servers (Deployment Spec §20, SR-10; backlog E29-09).
//!
//! One `NAME=value` per line, sorted, every value quoted so Compose gives the container exactly
//! the value that went in, and never interpolates it:
//!
//! - **Single quotes** by default. Inside them Compose takes everything literally, line breaks
//!   included, except `\'`.
//! - **Double quotes** when the value has a `'`, a carriage return (Compose turns `\r\n` into
//!   `\n`) or ends with `\` (which would escape the closing quote): `\`, `"`, `$` and line
//!   breaks are escaped.
//!
//! A value with a NUL is refused: no environment variable can hold one. The text holds secrets:
//! it's zeroed when dropped, never logged, and sent to the server on stdin.

use secrecy::{ExposeSecret, SecretString};
use std::collections::BTreeMap;
use zeroize::Zeroizing;

/// Why a value can't be written: the variable's name, never its value.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Refused {
    Name(String),
    Nul(String),
}

impl std::fmt::Display for Refused {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Name(n) => write!(f, "{n:?} isn't a variable name"),
            Self::Nul(n) => write!(f, "{n} has a NUL character, which no variable can hold"),
        }
    }
}

fn quote_into(out: &mut String, value: &str) {
    if !value.contains(['\'', '\r']) && !value.ends_with('\\') {
        out.push('\'');
        out.push_str(value);
        out.push('\'');
        return;
    }
    out.push('"');
    for c in value.chars() {
        match c {
            '\\' | '"' | '$' => {
                out.push('\\');
                out.push(c);
            }
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            c => out.push(c),
        }
    }
    out.push('"');
}

/// The env file for `values`.
pub fn render(values: &BTreeMap<String, SecretString>) -> Result<Zeroizing<String>, Refused> {
    // Sized for the worst case, so the text never moves and leaves a copy behind.
    let room: usize = values
        .iter()
        .map(|(n, v)| n.len() + 2 * v.expose_secret().len() + 4)
        .sum();
    let mut out = Zeroizing::new(String::with_capacity(room));
    for (name, value) in values {
        if !crate::secrets::valid_name(name) {
            return Err(Refused::Name(name.clone()));
        }
        let value = value.expose_secret();
        if value.contains('\0') {
            return Err(Refused::Nul(name.clone()));
        }
        out.push_str(name);
        out.push('=');
        quote_into(&mut out, value);
        out.push('\n');
    }
    Ok(out)
}

#[cfg(test)]
mod tests;
