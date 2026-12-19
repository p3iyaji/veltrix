use super::*;
use crate::git::cli::{Rev, Trust};
use crate::git::{Detection, Search, detect};
use crate::test_support::TempDir;
use std::path::{Path, PathBuf};

#[test]
fn the_message_gets_the_trailer_once() {
    assert_eq!(
        message_with_trailer("  Add VELTRIX configuration \n").unwrap(),
        format!("Add VELTRIX configuration\n\n{TRAILER}\n")
    );
    let already = format!("Add files\n\n{TRAILER}");
    assert_eq!(
        message_with_trailer(&already).unwrap(),
        format!("{already}\n")
    );
    assert_eq!(
        message_with_trailer("Subject\r\n\r\nBody").unwrap(),
        format!("Subject\n\nBody\n\n{TRAILER}\n")
    );
    for bad in ["", "   \n", "bell\u{7}", "esc\u{1b}[31m"] {
        assert!(
            matches!(message_with_trailer(bad), Err(CommitError::Message(_))),
            "{bad:?}"
        );
    }
    assert!(message_with_trailer(&"x".repeat(MAX_MESSAGE)).is_ok());
    assert!(matches!(
        message_with_trailer(&"x".repeat(MAX_MESSAGE + 1)),
        Err(CommitError::Message(_))
    ));
}

async fn system_git() -> PathBuf {
    match detect(&Search::system()).await {
        Detection::Ready(g) => g.path,
        other => panic!("tests need Git 2.34+: {other:?}"),
    }
}

fn full(path: &Path) -> Repo {
    Repo::new(path, Trust::Full)
}

/// A repository with `user.name`, `user.email` and no signing, and (when `first`) one commit
/// of `a.txt`.
async fn repo(name: &str, first: bool) -> (TempDir, PathBuf, GitCli) {
    let dir = TempDir::new(name);
    // Canonical, so GIT_CEILING_DIRECTORIES and Git agree (macOS /var → /private/var).
    #[cfg(unix)]
    let base = dir.path().canonicalize().unwrap();
    #[cfg(not(unix))]
    let base = dir.path().to_path_buf();
    let repo = base.join("repo");
    std::fs::create_dir_all(&repo).unwrap();
    let cli = GitCli::new(system_git().await, base.join("no-hooks")).unwrap();
    git(&cli, &repo, &["init", "-q", "-b", "main"]).await;
    for (k, v) in [
        ("user.name", "Test"),
        ("user.email", "test@example.com"),
        ("commit.gpgsign", "false"),
    ] {
        git(&cli, &repo, &["config", k, v]).await;
    }
    if first {
        std::fs::write(repo.join("a.txt"), "one\n").unwrap();
        git(&cli, &repo, &["add", "-A"]).await;
        git(&cli, &repo, &["commit", "-q", "-m", "first"]).await;
    }
    (dir, repo, cli)
}

/// Test set-up through plain Git (not the wrapper, whose options are compile-time constants).
async fn git(_cli: &GitCli, repo: &Path, args: &[&str]) -> String {
    let out = tokio::process::Command::new("git")
        .current_dir(repo)
        .args(args)
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .output()
        .await
        .unwrap();
    assert!(
        out.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8_lossy(&out.stdout).into_owned()
}

fn paths(list: &[&str]) -> Vec<RepoPath> {
    list.iter().map(|p| RepoPath::new(p).unwrap()).collect()
}

#[tokio::test]
async fn commits_only_the_paths_asked_for_with_the_trailer() {
    let (_dir, repo, cli) = repo("only", true).await;
    let t = CancelToken::new();
    std::fs::create_dir_all(repo.join(".veltrix")).unwrap();
    std::fs::write(repo.join(".veltrix/project.json"), "{}\n").unwrap();
    std::fs::write(repo.join("Dockerfile"), "FROM scratch\n").unwrap();
    // The user's own work: one file staged, one changed and unstaged.
    std::fs::write(repo.join("mine.txt"), "mine\n").unwrap();
    git(&cli, &repo, &["add", "mine.txt"]).await;
    std::fs::write(repo.join("a.txt"), "two\n").unwrap();

    let sha = commit(
        &cli,
        &full(&repo),
        &paths(&[".veltrix/project.json", "Dockerfile", "not-there.txt"]),
        "Add VELTRIX configuration",
        true,
        &t,
    )
    .await
    .unwrap()
    .expect("a commit");

    let head = git(&cli, &repo, &["rev-parse", "HEAD"]).await;
    assert_eq!(head.trim(), sha.as_str());
    let files = git(&cli, &repo, &["show", "--name-only", "--format=", "HEAD"]).await;
    let mut files: Vec<&str> = files.lines().collect();
    files.sort();
    assert_eq!(files, [".veltrix/project.json", "Dockerfile"]);
    let message = git(&cli, &repo, &["log", "-1", "--format=%B"]).await;
    assert_eq!(
        message.trim_end(),
        format!("Add VELTRIX configuration\n\n{TRAILER}")
    );
    let trailer = git(
        &cli,
        &repo,
        &[
            "log",
            "-1",
            "--format=%(trailers:key=Veltrix-Generated,valueonly)",
        ],
    )
    .await;
    assert_eq!(trailer.trim(), "true");
    // The user's staged file is still staged, and their change still unstaged.
    let status = git(&cli, &repo, &["status", "--porcelain"]).await;
    assert!(status.contains("A  mine.txt"), "{status}");
    assert!(status.contains(" M a.txt"), "{status}");
}

#[tokio::test]
async fn an_editor_save_is_committed_without_the_trailer() {
    let (_dir, repo, cli) = repo("plain", true).await;
    let t = CancelToken::new();
    std::fs::write(repo.join("a.txt"), "edited\n").unwrap();
    commit(
        &cli,
        &full(&repo),
        &paths(&["a.txt"]),
        "Edit the pipeline",
        false,
        &t,
    )
    .await
    .unwrap()
    .expect("a commit");
    let message = git(&cli, &repo, &["log", "-1", "--format=%B"]).await;
    assert_eq!(message.trim(), "Edit the pipeline");
    assert_eq!(message_text("x", false).unwrap(), "x\n");
    assert_eq!(
        message_text("x", true).unwrap(),
        format!("x\n\n{TRAILER}\n")
    );
}

#[tokio::test]
async fn nothing_changed_means_no_commit() {
    let (_dir, repo, cli) = repo("nothing", true).await;
    let t = CancelToken::new();
    let before = git(&cli, &repo, &["rev-parse", "HEAD"]).await;
    let r = commit(&cli, &full(&repo), &paths(&["a.txt"]), "Again", true, &t)
        .await
        .unwrap();
    assert!(r.is_none());
    assert_eq!(git(&cli, &repo, &["rev-parse", "HEAD"]).await, before);
}

#[tokio::test]
async fn the_first_commit_of_a_new_repository_works() {
    let (_dir, repo, cli) = repo("first", false).await;
    let t = CancelToken::new();
    std::fs::create_dir_all(repo.join(".veltrix")).unwrap();
    std::fs::write(repo.join(".veltrix/project.json"), "{}\n").unwrap();
    let sha = commit(
        &cli,
        &full(&repo),
        &paths(&[".veltrix/project.json"]),
        "Add",
        true,
        &t,
    )
    .await
    .unwrap()
    .expect("a commit");
    assert_eq!(
        cli.resolve(&full(&repo), &Rev::Head, &t).await.unwrap(),
        sha
    );
}

#[tokio::test]
async fn an_untrusted_repository_is_refused_before_anything_runs() {
    let (_dir, repo, cli) = repo("untrusted", true).await;
    let t = CancelToken::new();
    std::fs::write(repo.join("b.txt"), "b\n").unwrap();
    let reduced = Repo::new(
        &repo,
        Trust::Reduced {
            filters: vec![],
            ssh_command: false,
        },
    );
    let e = commit(&cli, &reduced, &paths(&["b.txt"]), "Add", true, &t)
        .await
        .unwrap_err();
    assert!(
        matches!(e, CommitError::Git(GitError::Untrusted(_))),
        "{e:?}"
    );
    // Not even staged.
    let status = git(&cli, &repo, &["status", "--porcelain"]).await;
    assert!(status.contains("?? b.txt"), "{status}");
}

#[tokio::test]
async fn a_missing_identity_is_reported_not_filled_in() {
    let (_dir, repo, cli) = repo("identity", true).await;
    let t = CancelToken::new();
    // An empty name is refused by Git whatever the global configuration says.
    git(&cli, &repo, &["config", "user.name", ""]).await;
    std::fs::write(repo.join("b.txt"), "b\n").unwrap();
    let e = commit(&cli, &full(&repo), &paths(&["b.txt"]), "Add", true, &t)
        .await
        .unwrap_err();
    assert!(matches!(e, CommitError::Identity(_)), "{e:?}");
    let status = git(&cli, &repo, &["status", "--porcelain"]).await;
    assert!(status.contains("?? b.txt"), "{status}");
}

#[cfg(unix)]
#[tokio::test]
async fn the_repository_hooks_run_and_a_failing_hook_stops_the_commit() {
    use std::os::unix::fs::PermissionsExt;
    let (_dir, repo, cli) = repo("hooks", true).await;
    let t = CancelToken::new();
    let hook = repo.join(".git/hooks/pre-commit");
    std::fs::create_dir_all(hook.parent().unwrap()).unwrap();
    std::fs::write(&hook, "#!/bin/sh\necho 'lint failed' >&2\nexit 1\n").unwrap();
    std::fs::set_permissions(&hook, std::fs::Permissions::from_mode(0o755)).unwrap();
    std::fs::write(repo.join("b.txt"), "b\n").unwrap();
    let before = git(&cli, &repo, &["rev-parse", "HEAD"]).await;
    let e = commit(&cli, &full(&repo), &paths(&["b.txt"]), "Add", true, &t)
        .await
        .unwrap_err();
    match e {
        CommitError::Git(GitError::Failed(m)) => assert!(m.contains("lint failed"), "{m}"),
        other => panic!("{other:?}"),
    }
    assert_eq!(git(&cli, &repo, &["rev-parse", "HEAD"]).await, before);
}

#[tokio::test]
async fn a_message_that_looks_like_an_option_is_only_a_message() {
    let (_dir, repo, cli) = repo("option", true).await;
    let t = CancelToken::new();
    std::fs::write(repo.join("b.txt"), "b\n").unwrap();
    commit(&cli, &full(&repo), &paths(&["b.txt"]), "--amend", true, &t)
        .await
        .unwrap()
        .expect("a commit");
    let log = git(&cli, &repo, &["log", "--format=%s"]).await;
    assert_eq!(log.lines().collect::<Vec<_>>(), ["--amend", "first"]);
}
