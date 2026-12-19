//! User commits of files VELTRIX wrote (PRD §13.8 rule 2; Engine Spec §10; E17-04, owner
//! decisions 2026-12-14).
//!
//! - Only a trusted repository is committed to, because a user commit runs the repository's
//!   hooks and signing programs (`GitCli::user_command`). An untrusted one is refused with
//!   `GIT_REPO_UNTRUSTED`, never committed to with hooks off.
//! - Only the paths asked for are committed (`git add`, then `git commit --only`), so anything
//!   else the user staged stays staged and uncommitted.
//! - The message is the user's. For content VELTRIX generated, the `Veltrix-Generated: true`
//!   trailer is added, so the commit doesn't trigger a run (Engine Spec §13, loop protection);
//!   content the user wrote in an editor (`generated: false`, E21-06) gets none (Config Spec
//!   §8.4).
//! - A missing Git identity is reported (`GIT_IDENTITY_MISSING`), never filled in, and hooks
//!   are never skipped: a failing hook is Git's own error.

use super::cli::{GitCli, GitError, Oid, Repo, RepoPath, Rev, StatusEntry};
use crate::cancel::CancelToken;

/// Marks a commit VELTRIX made for the user.
pub const TRAILER: &str = "Veltrix-Generated: true";
/// The longest message accepted, in characters.
pub const MAX_MESSAGE: usize = 5_000;

/// Why a commit wasn't made.
#[derive(Debug)]
pub enum CommitError {
    Git(GitError),
    /// Git has no name or email to commit with. Holds Git's message.
    Identity(String),
    /// The message is empty, too long or holds control characters.
    Message(String),
}

impl From<GitError> for CommitError {
    fn from(e: GitError) -> Self {
        Self::Git(e)
    }
}

/// The message as committed: trimmed, with the trailer added once. Tabs and line breaks are
/// kept; other control characters are refused.
pub fn message_with_trailer(message: &str) -> Result<String, CommitError> {
    message_text(message, true)
}

/// The message as committed: trimmed, with the trailer added once when `generated`.
pub fn message_text(message: &str, generated: bool) -> Result<String, CommitError> {
    let text = message.trim();
    if text.is_empty() {
        return Err(CommitError::Message("the commit message is empty".into()));
    }
    if text.chars().count() > MAX_MESSAGE {
        return Err(CommitError::Message(format!(
            "the commit message is longer than {MAX_MESSAGE} characters"
        )));
    }
    if text
        .chars()
        .any(|c| c.is_control() && c != '\n' && c != '\t' && c != '\r')
    {
        return Err(CommitError::Message(
            "the commit message contains control characters".into(),
        ));
    }
    let text = text.replace("\r\n", "\n").replace('\r', "\n");
    if !generated || text.lines().any(|l| l.trim() == TRAILER) {
        return Ok(format!("{text}\n"));
    }
    Ok(format!("{text}\n\n{TRAILER}\n"))
}

/// Fails with `Identity` when Git couldn't name the author or committer (`git var` is as
/// strict as `git commit`).
pub async fn identity(cli: &GitCli, repo: &Repo, token: &CancelToken) -> Result<(), CommitError> {
    for var in ["GIT_AUTHOR_IDENT", "GIT_COMMITTER_IDENT"] {
        match cli.command(repo, "var").flag(var).run(token).await {
            Ok(_) => {}
            Err(GitError::Failed(m)) => return Err(CommitError::Identity(m)),
            Err(e) => return Err(e.into()),
        }
    }
    Ok(())
}

/// Commits `paths` with `message` (plus the trailer when `generated`). `None` when none of them
/// has changes.
pub async fn commit(
    cli: &GitCli,
    repo: &Repo,
    paths: &[RepoPath],
    message: &str,
    generated: bool,
    token: &CancelToken,
) -> Result<Option<Oid>, CommitError> {
    // The trust check comes first: nothing runs in an untrusted repository.
    let command = cli.user_command(repo, "commit")?;
    let text = message_text(message, generated)?;
    identity(cli, repo, token).await?;
    let status = cli.status(repo, token).await?;
    let changed: Vec<RepoPath> = paths
        .iter()
        .filter(|p| {
            status.entries.iter().any(|e| match e {
                StatusEntry::Changed { path, .. }
                | StatusEntry::Renamed { path, .. }
                | StatusEntry::Unmerged { path, .. }
                | StatusEntry::Untracked { path } => path == p.as_str(),
                StatusEntry::Ignored { .. } => false,
            })
        })
        .cloned()
        .collect();
    if changed.is_empty() {
        return Ok(None);
    }
    cli.command(repo, "add")
        .writes()
        .paths(&changed)
        .run(token)
        .await?;
    command
        .flag("--quiet")
        .flag("--cleanup=whitespace")
        .flag("--only")
        .option_value("--message=", &text)?
        .writes()
        .paths(&changed)
        .run(token)
        .await?;
    Ok(Some(cli.resolve(repo, &Rev::Head, token).await?))
}

#[cfg(test)]
mod tests;
