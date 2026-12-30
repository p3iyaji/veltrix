//! Pack templates (Catalogue Spec §17; Discovery Spec §14.4; E15-04, owner decisions
//! 2026-12-10): files such as Dockerfiles, generated from a pack's template and inputs.
//!
//! - **Templates** are text files in the packs (`packs/<pack>/templates/*.tmpl`), embedded
//!   with `include_str!`. They hold `{{name}}` placeholders and `{{#if name}}…{{else}}…{{/if}}`
//!   blocks; a line holding only a block tag disappears with its line break. Nothing else:
//!   no loops, expressions or escapes, so a template reads as the file it makes.
//! - **Inputs** are checked by each template's module before rendering (for example
//!   [`laravel`]), because the renderer copies values in as they are. A placeholder with no
//!   value, or a block left open, is an error: a template bug, caught by the tests.
//! - **Output** ([`Generated`]) is the files in memory plus their `templates.lock` entry
//!   ([`Generated::lock_entry`]). Previewing and writing them is E17-03's.

pub mod caddy;
pub mod compose;
pub mod laravel;
pub mod node;
pub mod pipeline;
pub mod yaml;

use std::collections::BTreeMap;

use serde::Serialize;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

use crate::canonical::canonical_json;

/// A value a template can use.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Var {
    Text(String),
    /// Joined with spaces where it's placed.
    List(Vec<String>),
    /// Only for `{{#if}}`.
    Flag(bool),
}

impl Var {
    fn truthy(&self) -> bool {
        match self {
            Var::Text(t) => !t.is_empty(),
            Var::List(l) => !l.is_empty(),
            Var::Flag(f) => *f,
        }
    }
}

pub type Vars = BTreeMap<&'static str, Var>;

#[derive(Debug, Clone, PartialEq, Eq)]
enum Token {
    Text(String),
    Var(String),
    If(String),
    Else,
    EndIf,
}

fn tag(inner: &str) -> Result<Token, String> {
    let inner = inner.trim();
    Ok(if let Some(name) = inner.strip_prefix("#if ") {
        Token::If(name.trim().to_owned())
    } else if inner == "else" {
        Token::Else
    } else if inner == "/if" {
        Token::EndIf
    } else if !inner.is_empty()
        && inner
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_')
    {
        Token::Var(inner.to_owned())
    } else {
        return Err(format!("unknown tag {{{{{inner}}}}}"));
    })
}

fn tokens(template: &str) -> Result<Vec<Token>, String> {
    let mut out = Vec::new();
    for line in template.split_inclusive('\n') {
        // A block tag alone on its line takes the line with it.
        let t = line.trim();
        if t.starts_with("{{") && t.ends_with("}}") && t[2..].find("{{").is_none() {
            let tok = tag(&t[2..t.len() - 2])?;
            if !matches!(tok, Token::Var(_)) {
                out.push(tok);
                continue;
            }
        }
        let mut rest = line;
        while let Some(start) = rest.find("{{") {
            out.push(Token::Text(rest[..start].to_owned()));
            let end = rest[start..]
                .find("}}")
                .ok_or_else(|| "a tag isn't closed".to_owned())?;
            out.push(tag(&rest[start + 2..start + end])?);
            rest = &rest[start + end + 2..];
        }
        out.push(Token::Text(rest.to_owned()));
    }
    Ok(out)
}

/// Fills in `template` from `vars`.
pub fn render(template: &str, vars: &Vars) -> Result<String, String> {
    let get = |name: &str| {
        vars.get(name)
            .ok_or_else(|| format!("no value for {{{{{name}}}}}"))
    };
    let mut out = String::new();
    // For each open block: whether its current branch is shown.
    let mut shown: Vec<(bool, bool)> = Vec::new(); // (condition, in else)
    let visible = |s: &[(bool, bool)]| s.iter().all(|(c, e)| c != e);
    for tok in tokens(template)? {
        match tok {
            Token::If(name) => {
                let c = get(&name)?.truthy();
                shown.push((c, false));
            }
            Token::Else => match shown.last_mut() {
                Some((_, e)) if !*e => *e = true,
                _ => return Err("{{else}} outside a block".into()),
            },
            Token::EndIf => {
                shown.pop().ok_or("{{/if}} without {{#if}}")?;
            }
            Token::Text(t) => {
                if visible(&shown) {
                    out.push_str(&t);
                }
            }
            Token::Var(name) => {
                let v = get(&name)?;
                if visible(&shown) {
                    match v {
                        Var::Text(t) => out.push_str(t),
                        Var::List(l) => out.push_str(&l.join(" ")),
                        Var::Flag(_) => return Err(format!("{{{{{name}}}}} is a flag")),
                    }
                }
            }
        }
    }
    if !shown.is_empty() {
        return Err("a block isn't closed".into());
    }
    Ok(out)
}

/// Why a template produced nothing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Error {
    /// An input the template can't take safely.
    Input {
        input: &'static str,
        reason: &'static str,
    },
    /// The template itself is wrong: an engine bug, which the tests catch.
    Template(String),
}

/// A catalogue image, pinned by digest (Catalogue Spec §5.1).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Image {
    /// `catalogue:…`.
    pub id: String,
    /// `<name>:<tag>@sha256:<digest>`: what `FROM` and `COPY --from` use.
    pub reference: String,
}

impl Image {
    /// The image `id` from a catalogue bundle's `images.json`.
    pub fn from_catalogue(images: &Value, id: &str) -> Option<Image> {
        let e = images.get(id)?;
        let r = e.get("ref")?.as_str()?;
        let d = e.get("index_digest")?.as_str()?;
        Some(Image {
            id: id.to_owned(),
            reference: format!("{r}@{d}"),
        })
    }

    fn valid(&self) -> bool {
        let Some((name, digest)) = self.reference.split_once("@sha256:") else {
            return false;
        };
        digest.len() == 64
            && digest
                .bytes()
                .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
            && !name.is_empty()
            && name.bytes().all(|b| {
                b.is_ascii_lowercase()
                    || b.is_ascii_uppercase()
                    || b.is_ascii_digit()
                    || b"._/:-".contains(&b)
            })
            && name.as_bytes()[0].is_ascii_alphanumeric()
    }
}

/// A generated file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct File {
    /// Relative to the app's root.
    pub path: String,
    pub contents: String,
}

/// What a template produced.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Generated {
    /// `<pack>/<template>`, as `templates.lock` names it.
    pub template: &'static str,
    pub version: &'static str,
    /// `sha256:<hex>` of the inputs' canonical JSON.
    pub inputs_hash: String,
    pub files: Vec<File>,
}

fn sha256(bytes: &[u8]) -> String {
    let d = Sha256::digest(bytes);
    let mut s = String::with_capacity(71);
    s.push_str("sha256:");
    for b in d {
        s.push_str(&format!("{b:02x}"));
    }
    s
}

impl Generated {
    fn new(
        template: &'static str,
        version: &'static str,
        inputs: &impl Serialize,
        files: Vec<File>,
    ) -> Result<Generated, Error> {
        let inputs = serde_json::to_value(inputs).map_err(|e| Error::Template(e.to_string()))?;
        Ok(Generated {
            template,
            version,
            inputs_hash: sha256(canonical_json(&inputs).as_bytes()),
            files,
        })
    }

    /// The `templates.lock` entry for these files (Config Spec: `templates-lock`).
    pub fn lock_entry(&self) -> Value {
        json!({
            "id": self.template,
            "version": self.version,
            "inputs_hash": self.inputs_hash,
            "files": self.files.iter().map(|f| json!({
                "path": f.path,
                "sha256": sha256(f.contents.as_bytes()),
            })).collect::<Vec<_>>(),
        })
    }
}

#[cfg(test)]
mod tests;
