//! Dockerfiles (Discovery Spec §6.2 `dockerfile`, §11; E14-03): each stage's base image and
//! name, `EXPOSE`, `CMD` and `ENTRYPOINT`, read as text. Nothing is built or evaluated:
//! `ARG` references stay as written.
//!
//! Lines continue with the escape character (`\`, or the one an `# escape=` directive sets);
//! comments and blank lines are skipped; heredoc bodies (`<<EOF`) are skipped to their end
//! marker.

/// `CMD` or `ENTRYPOINT`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Command {
    /// Exec form (`["php", "artisan", …]`) rather than shell form.
    pub exec: bool,
    /// The exec form's arguments, or the shell form's text as one item.
    pub args: Vec<String>,
    pub line: usize,
}

/// One build stage.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Stage {
    pub image: String,
    /// `AS <name>`.
    pub name: Option<String>,
    /// `--platform=`.
    pub platform: Option<String>,
    pub line: usize,
    /// `EXPOSE`d ports with their lines (`8080`, `8080/tcp`).
    pub expose: Vec<(String, usize)>,
    pub cmd: Option<Command>,
    pub entrypoint: Option<Command>,
}

/// The stages, in order; the last is the image that runs.
pub fn parse(bytes: &[u8]) -> Vec<Stage> {
    let text = String::from_utf8_lossy(bytes);
    let mut escape = '\\';
    // Parser directives come first, before any instruction or other comment.
    for line in text.lines() {
        let l = line.trim();
        let Some(d) = l.strip_prefix('#') else { break };
        let (k, v) = d.split_once('=').unwrap_or((d, ""));
        if k.trim().eq_ignore_ascii_case("escape") {
            if let Some(c) = v.trim().chars().next() {
                escape = c;
            }
        } else if !k.trim().eq_ignore_ascii_case("syntax")
            && !k.trim().eq_ignore_ascii_case("check")
        {
            break;
        }
    }

    // Logical instructions: (first line, text).
    let mut instructions: Vec<(usize, String)> = Vec::new();
    let mut current: Option<(usize, String)> = None;
    let mut heredoc: Option<String> = None;
    for (i, raw) in text.lines().enumerate() {
        if let Some(end) = &heredoc {
            if raw.trim() == end {
                heredoc = None;
            }
            continue;
        }
        let trimmed = raw.trim();
        if current.is_none() && (trimmed.is_empty() || trimmed.starts_with('#')) {
            continue;
        }
        if current.is_some() && trimmed.starts_with('#') {
            continue;
        }
        let (start, mut acc) = current.take().unwrap_or((i + 1, String::new()));
        let continued = trimmed.ends_with(escape);
        let piece = if continued {
            &trimmed[..trimmed.len() - escape.len_utf8()]
        } else {
            trimmed
        };
        if !acc.is_empty() {
            acc.push(' ');
        }
        acc.push_str(piece);
        if continued {
            current = Some((start, acc));
        } else {
            // A heredoc starts: skip its body.
            if let Some(pos) = acc.find("<<") {
                let marker: String = acc[pos + 2..]
                    .trim_start_matches('-')
                    .trim_matches(|c| c == '"' || c == '\'')
                    .chars()
                    .take_while(|c| c.is_ascii_alphanumeric() || *c == '_')
                    .collect();
                if !marker.is_empty() {
                    heredoc = Some(marker);
                }
            }
            instructions.push((start, acc));
        }
    }
    if let Some(c) = current {
        instructions.push(c);
    }

    let mut stages: Vec<Stage> = Vec::new();
    for (line, ins) in instructions {
        let (word, rest) = ins.split_once(char::is_whitespace).unwrap_or((&ins, ""));
        let rest = rest.trim();
        match word.to_ascii_uppercase().as_str() {
            "FROM" => {
                let mut platform = None;
                let mut words = rest.split_whitespace().peekable();
                while let Some(w) = words.peek() {
                    if let Some(p) = w.strip_prefix("--platform=") {
                        platform = Some(p.to_owned());
                        words.next();
                    } else if w.starts_with("--") {
                        words.next();
                    } else {
                        break;
                    }
                }
                let Some(image) = words.next() else { continue };
                let name = match (words.next(), words.next()) {
                    (Some(a), Some(n)) if a.eq_ignore_ascii_case("as") => Some(n.to_owned()),
                    _ => None,
                };
                stages.push(Stage {
                    image: image.to_owned(),
                    name,
                    platform,
                    line,
                    expose: Vec::new(),
                    cmd: None,
                    entrypoint: None,
                });
            }
            "EXPOSE" => {
                if let Some(s) = stages.last_mut() {
                    s.expose
                        .extend(rest.split_whitespace().map(|p| (p.to_owned(), line)));
                }
            }
            w @ ("CMD" | "ENTRYPOINT") => {
                let exec = rest.starts_with('[');
                let args = if exec {
                    serde_json::from_str::<Vec<String>>(rest)
                        .unwrap_or_else(|_| vec![rest.to_owned()])
                } else {
                    vec![rest.to_owned()]
                };
                let c = Command { exec, args, line };
                if let Some(s) = stages.last_mut() {
                    if w == "CMD" {
                        s.cmd = Some(c);
                    } else {
                        s.entrypoint = Some(c);
                    }
                }
            }
            _ => {}
        }
    }
    stages
}
