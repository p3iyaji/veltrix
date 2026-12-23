//! `veltrix-engine trigger --repo <path> --event <name>` (Engine Spec §3.1, §13; E23-02): what
//! an installed Git hook runs, through the launcher (`git::hooks`).
//!
//! It never blocks or fails Git: it exits 0 whatever happens, quietly, within a few seconds.
//! With no engine running it exits at once. Otherwise it connects as a `trigger` client (which
//! may call only `trigger.fire`) and hands over the repository and the event; the engine
//! decides whether a run starts.

use std::time::Duration;

use serde_json::json;

use crate::ExitCode;
use crate::client::{EngineClient, read_published};
use crate::git::hooks::EVENTS;
use crate::paths::EnginePaths;

/// The longest the subcommand waits for the engine.
pub const TIMEOUT: Duration = Duration::from_secs(5);

/// `(repo, event)` from `--repo <path> --event <name>`, in either order.
pub fn parse(args: &[String]) -> Option<(String, String)> {
    let (mut repo, mut event) = (None, None);
    let mut it = args.iter();
    while let Some(a) = it.next() {
        match a.as_str() {
            "--repo" => repo = Some(it.next()?.clone()),
            "--event" => event = Some(it.next()?.clone()),
            _ => return None,
        }
    }
    let event = event.filter(|e| EVENTS.contains(&e.as_str()))?;
    Some((repo.filter(|r| !r.is_empty())?, event))
}

/// Runs the subcommand. Always [`ExitCode::Ok`].
pub fn run(args: &[String]) -> ExitCode {
    let Some((repo, event)) = parse(args) else {
        return ExitCode::Ok;
    };
    let Ok(paths) = EnginePaths::from_env() else {
        return ExitCode::Ok;
    };
    let Ok(Some(engine)) = read_published(&paths) else {
        return ExitCode::Ok;
    };
    let Ok(rt) = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
    else {
        return ExitCode::Ok;
    };
    rt.block_on(async {
        let _ = tokio::time::timeout(TIMEOUT, async {
            let mut c = EngineClient::connect(&engine, "trigger", crate::ENGINE_VERSION).await?;
            c.call("trigger.fire", json!({ "repo": repo, "event": event }))
                .await
                .map(|_| ())
        })
        .await;
    });
    ExitCode::Ok
}

#[cfg(test)]
mod tests {
    use super::*;

    fn v(a: &[&str]) -> Vec<String> {
        a.iter().map(|s| (*s).to_owned()).collect()
    }

    #[test]
    fn arguments() {
        assert_eq!(
            parse(&v(&["--repo", "/r", "--event", "post-commit"])),
            Some(("/r".into(), "post-commit".into()))
        );
        assert_eq!(
            parse(&v(&["--event", "pre-push", "--repo", "/a b"])),
            Some(("/a b".into(), "pre-push".into()))
        );
        assert_eq!(parse(&v(&["--repo", "/r", "--event", "pre-commit"])), None);
        assert_eq!(parse(&v(&["--repo", "/r"])), None);
        assert_eq!(parse(&v(&["--repo"])), None);
        assert_eq!(
            parse(&v(&["--repo", "/r", "--event", "post-merge", "x"])),
            None
        );
    }
}
