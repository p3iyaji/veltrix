use super::*;
use crate::cancel::CancelReason;
use crate::git::{Detection, Search, detect};

// ---- Validation ----------------------------------------------------------------------------

const GOOD_REFS: &[&str] = &[
    "main",
    "feature/login",
    "release-1.2",
    "v1.0.0",
    "user/a.b",
    "x@y",
    "a/b/c",
    "ünïcode",
];
const BAD_REFS: &[&str] = &[
    "",
    "@",
    "/main",
    "main/",
    "a//b",
    "a..b",
    "main.",
    ".hidden",
    "a/.b",
    "x.lock",
    "a/x.lock/b",
    "a@{1}",
    "a b",
    "a~1",
    "a^",
    "a:b",
    "a?",
    "a*",
    "a[",
    "a\\b",
    "a\tb",
    "a\u{7f}",
];

#[test]
fn ref_names_follow_check_ref_format_and_never_start_with_a_dash() {
    for good in GOOD_REFS {
        assert!(RefName::new(good).is_ok(), "{good:?}");
    }
    for bad in BAD_REFS {
        assert!(
            matches!(RefName::new(bad), Err(GitError::InvalidRef(_))),
            "{bad:?}"
        );
    }
    for dash in ["-x", "--output=/tmp/x", "--exec=sh"] {
        assert!(RefName::new(dash).is_err(), "{dash:?}");
    }
}

/// The local rules agree with Git's own `check-ref-format`.
#[tokio::test]
async fn ref_rules_match_the_real_git() {
    let git = system_git().await;
    for name in GOOD_REFS.iter().chain(BAD_REFS).filter(|n| !n.is_empty()) {
        let ok = std::process::Command::new(&git)
            .args(["check-ref-format", "--allow-onelevel", name])
            .status()
            .unwrap()
            .success();
        assert_eq!(RefName::new(name).is_ok(), ok, "{name:?}");
    }
}

#[test]
fn commit_ids_are_full_lowercase_hex() {
    assert!(Oid::new(&"a".repeat(40)).is_ok());
    assert!(Oid::new(&"0".repeat(64)).is_ok());
    for bad in [
        "abc",
        &"A".repeat(40),
        &"g".repeat(40),
        &"a".repeat(41),
        "--all",
    ] {
        assert!(Oid::new(bad).is_err(), "{bad:?}");
    }
}

#[test]
fn repo_paths_stay_inside_the_repository() {
    for good in ["src/main.rs", "-rf", "--output=x", "a b/c", "a..b"] {
        assert!(RepoPath::new(good).is_ok(), "{good:?}");
    }
    for bad in [
        "",
        "../x",
        "a/../../x",
        "a\\..\\x",
        "/etc/passwd",
        "\\\\server\\share",
        "C:\\x",
        "c:x",
        "a\0b",
    ] {
        assert!(
            matches!(RepoPath::new(bad), Err(GitError::InvalidPath(_))),
            "{bad:?}"
        );
    }
}

// ---- Arguments and environment -------------------------------------------------------------

fn cli() -> GitCli {
    GitCli {
        git: PathBuf::from("git"),
        no_hooks: PathBuf::from("/data/git/no-hooks"),
    }
}

/// A fully trusted repository at `path`.
fn full(path: impl AsRef<Path>) -> Repo {
    Repo::new(path.as_ref(), Trust::Full)
}

fn strings(v: &[OsString]) -> Vec<String> {
    v.iter().map(|s| s.to_string_lossy().into_owned()).collect()
}

#[test]
fn every_command_carries_the_overrides_and_internal_ones_switch_hooks_off() {
    let cli = cli();
    let argv = strings(&cli.command(&full("/r"), "status").argv());
    for o in OVERRIDES {
        let i = argv
            .iter()
            .position(|a| a == o)
            .unwrap_or_else(|| panic!("{o}"));
        assert_eq!(argv[i - 1], "-c");
    }
    let hooks = format!(
        "core.hooksPath={}",
        Path::new("/data/git/no-hooks").display()
    );
    assert!(argv.contains(&hooks), "{argv:?}");
    // Overrides come before the subcommand.
    let sub = argv.iter().position(|a| a == "status").unwrap();
    assert_eq!(sub, OVERRIDES.len() * 2 + 2);

    let user = strings(&cli.user_command(&full("/r"), "commit").unwrap().argv());
    assert!(
        !user.iter().any(|a| a.starts_with("core.hooksPath")),
        "{user:?}"
    );
    assert!(user.contains(&"core.fsmonitor=false".to_owned()));
}

#[test]
fn user_values_go_after_end_of_options_and_dashdash() {
    let rev = Rev::Ref(RefName::new("main").unwrap());
    let path = RepoPath::new("-rf").unwrap();
    let argv = strings(
        &cli()
            .command(&full("/r"), "log")
            .flag("-z")
            .count("--max-count", 5)
            .revs(&[rev, Rev::Head])
            .paths(&[path])
            .argv(),
    );
    let tail: Vec<&str> = argv
        .iter()
        .skip_while(|a| *a != "log")
        .map(String::as_str)
        .collect();
    assert_eq!(
        tail,
        [
            "log",
            "--no-ext-diff",
            "-z",
            "--max-count=5",
            "--end-of-options",
            "main",
            "HEAD",
            "--",
            "-rf"
        ]
    );
}

#[test]
#[should_panic(expected = "options come before revisions and paths")]
fn options_after_user_values_are_a_programming_error() {
    let _ = cli()
        .command(&full("/r"), "log")
        .paths(&[RepoPath::new("a").unwrap()])
        .flag("--all");
}

#[test]
fn inherited_git_variables_are_removed_and_prompts_and_proxies_switched_off() {
    let cmd = cli().command(&full("/work/repo"), "status");
    let inherited = [
        "GIT_DIR",
        "git_config_global",
        "GIT_SSH_COMMAND",
        "HOME",
        "PATH",
    ]
    .map(OsString::from)
    .into_iter();
    let changes: Vec<(String, Option<String>)> = cmd
        .env_changes(inherited)
        .into_iter()
        .map(|(k, v)| {
            (
                k.to_string_lossy().into_owned(),
                v.map(|v| v.to_string_lossy().into_owned()),
            )
        })
        .collect();
    let get = |k: &str| changes.iter().find(|(n, _)| n == k).map(|(_, v)| v.clone());
    for removed in ["GIT_DIR", "git_config_global", "GIT_SSH_COMMAND"] {
        assert_eq!(get(removed), Some(None), "{removed}");
    }
    assert_eq!(get("HOME"), None);
    assert_eq!(get("PATH"), None);
    for (k, v) in [
        ("LC_ALL", "C"),
        ("GIT_TERMINAL_PROMPT", "0"),
        ("GIT_LITERAL_PATHSPECS", "1"),
        ("GIT_PROXY_COMMAND", ""),
        ("GIT_ASKPASS", ""),
        ("GIT_OPTIONAL_LOCKS", "0"),
    ] {
        assert_eq!(get(k), Some(Some(v.to_owned())), "{k}");
    }
    assert_eq!(
        get("GIT_CEILING_DIRECTORIES"),
        Some(Some(Path::new("/work").display().to_string()))
    );
    // Writing commands may take Git's optional locks.
    let w = cli().command(&full("/work/repo"), "commit").writes();
    assert!(
        !w.env_changes(std::iter::empty())
            .iter()
            .any(|(k, _)| k == "GIT_OPTIONAL_LOCKS")
    );
}

#[test]
fn only_diff_commands_get_no_ext_diff() {
    for (sub, want) in [
        ("diff", true),
        ("log", true),
        ("show", true),
        ("status", false),
    ] {
        let argv = strings(&cli().command(&full("/r"), sub).argv());
        assert_eq!(argv.contains(&"--no-ext-diff".to_owned()), want, "{sub}");
    }
}

// ---- Parsing -------------------------------------------------------------------------------

#[test]
fn status_parses_every_entry_kind() {
    let h = "a".repeat(40);
    let out = format!(
        "# branch.oid {h}\0# branch.head main\0# branch.upstream origin/main\0# branch.ab +2 -1\0\
         1 .M N... 100644 100644 100644 {h} {h} src/a b.rs\0\
         1 A. N... 000000 100644 100644 {h} {h} new\0\
         1 .M SC.. 160000 160000 160000 {h} {h} vendor/sub\0\
         2 R. N... 100644 100644 100644 {h} {h} R100 to name\0from name\0\
         u UU N... 100644 100644 100644 100644 {h} {h} {h} both\0\
         ? untracked file\0! ignored\0"
    );
    let s = parse_status(out.as_bytes()).unwrap();
    assert_eq!(
        s.branch,
        BranchState {
            oid: Some(h.clone()),
            head: Some("main".into()),
            upstream: Some("origin/main".into()),
            ahead: 2,
            behind: 1
        }
    );
    assert_eq!(
        s.entries,
        vec![
            StatusEntry::Changed {
                index: '.',
                worktree: 'M',
                submodule: false,
                path: "src/a b.rs".into()
            },
            StatusEntry::Changed {
                index: 'A',
                worktree: '.',
                submodule: false,
                path: "new".into()
            },
            StatusEntry::Changed {
                index: '.',
                worktree: 'M',
                submodule: true,
                path: "vendor/sub".into()
            },
            StatusEntry::Renamed {
                index: 'R',
                worktree: '.',
                submodule: false,
                score: "R100".into(),
                path: "to name".into(),
                from: "from name".into()
            },
            StatusEntry::Unmerged {
                index: 'U',
                worktree: 'U',
                path: "both".into()
            },
            StatusEntry::Untracked {
                path: "untracked file".into()
            },
            StatusEntry::Ignored {
                path: "ignored".into()
            },
        ]
    );
}

#[test]
fn status_reads_initial_and_detached_heads() {
    let s = parse_status(b"# branch.oid (initial)\0# branch.head (detached)\0").unwrap();
    assert_eq!(s.branch.oid, None);
    assert_eq!(s.branch.head, None);
    assert!(parse_status(b"").unwrap().entries.is_empty());
}

#[test]
fn malformed_status_is_an_error_not_a_guess() {
    for bad in [
        &b"1 .M N..."[..],
        b"2 R. N... 1 1 1 h h R100 x\0",
        b"Z what\0",
        b"1 .MX N... 1 1 1 h h p\0",
        b"# branch.ab +x -1\0",
    ] {
        assert!(
            matches!(parse_status(bad), Err(GitError::Failed(_))),
            "{bad:?}"
        );
    }
}

#[test]
fn log_splits_nul_separated_commits() {
    let (a, b) = ("a".repeat(40), "b".repeat(40));
    let out = format!(
        "{a}\0{b}\0Ann\0ann@x\0 2026-12-01T10:00:00+00:00\0Subject: with \"quotes\"\0\
         {b}\0\0Bob\0bob@x\02026-11-30T09:00:00Z\0First\0"
    );
    let log = parse_log(out.as_bytes()).unwrap();
    assert_eq!(log.len(), 2);
    assert_eq!(log[0].oid, a);
    assert_eq!(log[0].parents, vec![b.clone()]);
    assert_eq!(log[0].subject, "Subject: with \"quotes\"");
    assert!(log[1].parents.is_empty());
    assert!(parse_log(b"").unwrap().is_empty());
    assert!(parse_log(b"x\0y").is_err());
}

#[test]
fn branches_parse_with_upstream_and_current() {
    let h = "c".repeat(40);
    let out = format!(
        "refs/heads/main\0{h}\0refs/remotes/origin/main\0*\nrefs/remotes/origin/main\0{h}\0\0 \n"
    );
    let b = parse_branches(out.as_bytes()).unwrap();
    assert_eq!(
        b,
        vec![
            Branch {
                name: "refs/heads/main".into(),
                oid: h.clone(),
                upstream: Some("refs/remotes/origin/main".into()),
                current: true
            },
            Branch {
                name: "refs/remotes/origin/main".into(),
                oid: h,
                upstream: None,
                current: false
            },
        ]
    );
}

// ---- Against a real Git --------------------------------------------------------------------

async fn system_git() -> PathBuf {
    match detect(&Search::system()).await {
        Detection::Ready(g) => g.path,
        other => panic!("tests need Git 2.34+: {other:?}"),
    }
}

/// A scratch directory, removed on drop.
struct Scratch(PathBuf);

impl Scratch {
    fn new(name: &str) -> Self {
        let p = std::env::temp_dir().join(format!(
            "veltrix-gitcli-{name}-{}-{:?}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir_all(&p).unwrap();
        // Canonical, so GIT_CEILING_DIRECTORIES and Git agree (macOS /var → /private/var).
        // Not on Windows, where it gives `\\?\` paths.
        #[cfg(unix)]
        let p = p.canonicalize().unwrap();
        Self(p)
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// A repository with one commit of `a.txt`, and the wrapper.
async fn repo(name: &str) -> (Scratch, PathBuf, GitCli) {
    let dir = Scratch::new(name);
    let repo = dir.0.join("repo");
    std::fs::create_dir_all(&repo).unwrap();
    let cli = GitCli::new(system_git().await, dir.0.join("no-hooks")).unwrap();
    let t = CancelToken::new();
    cli.command(&full(&repo), "init")
        .flag("-q")
        .flag("-b")
        .flag("main")
        .writes()
        .run(&t)
        .await
        .unwrap();
    for (k, v) in [
        ("user.name", "Test"),
        ("user.email", "test@example.com"),
        ("commit.gpgsign", "false"),
    ] {
        cli.command(&full(&repo), "config")
            .flag(k)
            .flag(v)
            .writes()
            .run(&t)
            .await
            .unwrap();
    }
    std::fs::write(repo.join("a.txt"), "one\n").unwrap();
    commit(&cli, &repo, "first").await;
    (dir, repo, cli)
}

async fn commit(cli: &GitCli, repo: &Path, message: &'static str) {
    let t = CancelToken::new();
    cli.command(&full(repo), "add")
        .flag("-A")
        .writes()
        .run(&t)
        .await
        .unwrap();
    cli.command(&full(repo), "commit")
        .flag("-q")
        .flag("-m")
        .flag(message)
        .writes()
        .run(&t)
        .await
        .unwrap();
}

#[tokio::test]
async fn status_log_branches_and_resolve_work_on_a_real_repository() {
    let (_dir, repo, cli) = repo("reads").await;
    let t = CancelToken::new();
    std::fs::write(repo.join("b c.txt"), "two\n").unwrap();
    commit(&cli, &repo, "second").await;
    // A rename, a change and an untracked file.
    std::fs::rename(repo.join("b c.txt"), repo.join("renamed.txt")).unwrap();
    std::fs::write(repo.join("a.txt"), "changed\n").unwrap();
    std::fs::write(repo.join("new file.txt"), "x\n").unwrap();
    cli.command(&full(&repo), "add")
        .flag("-A")
        .writes()
        .paths(&[
            RepoPath::new("renamed.txt").unwrap(),
            RepoPath::new("b c.txt").unwrap(),
        ])
        .run(&t)
        .await
        .unwrap();

    let s = cli.status(&full(&repo), &t).await.unwrap();
    assert_eq!(s.branch.head.as_deref(), Some("main"));
    assert!(s.entries.contains(&StatusEntry::Changed {
        index: '.',
        worktree: 'M',
        submodule: false,
        path: "a.txt".into()
    }));
    assert!(s.entries.iter().any(|e| matches!(e,
        StatusEntry::Renamed { path, from, .. } if path == "renamed.txt" && from == "b c.txt")));
    assert!(s.entries.contains(&StatusEntry::Untracked {
        path: "new file.txt".into()
    }));

    let log = cli
        .log(&full(&repo), &Rev::Head, None, 10, &t)
        .await
        .unwrap();
    assert_eq!(
        log.iter().map(|c| c.subject.as_str()).collect::<Vec<_>>(),
        ["second", "first"]
    );
    assert_eq!(log[0].parents, vec![log[1].oid.clone()]);
    let only_a = cli
        .log(
            &full(&repo),
            &Rev::Head,
            Some(&RepoPath::new("a.txt").unwrap()),
            10,
            &t,
        )
        .await
        .unwrap();
    assert_eq!(only_a.len(), 1);

    let branches = cli.branches(&full(&repo), &t).await.unwrap();
    assert_eq!(branches.len(), 1);
    assert!(branches[0].current && branches[0].name == "refs/heads/main");
    assert_eq!(branches[0].oid, log[0].oid);

    let main = Rev::Ref(RefName::new("main").unwrap());
    assert_eq!(
        cli.resolve(&full(&repo), &main, &t).await.unwrap().as_str(),
        log[0].oid
    );
    let missing = Rev::Ref(RefName::new("nope").unwrap());
    let e = cli.resolve(&full(&repo), &missing, &t).await.unwrap_err();
    assert_eq!(e.code(), "GIT_FAILED");
}

/// Even a value that slipped past validation is read as a revision or a path, never as an
/// option (`--output=<file>` would make `git log` write a file).
#[tokio::test]
async fn injected_options_are_not_options() {
    let (dir, repo, cli) = repo("inject").await;
    let t = CancelToken::new();
    let target = dir.0.join("pwned");
    let evil = format!("--output={}", target.display());
    // Bypass RefName's checks on purpose.
    let e = cli
        .log(&full(&repo), &Rev::Ref(RefName(evil.clone())), None, 1, &t)
        .await
        .unwrap_err();
    assert_eq!(e.code(), "GIT_FAILED", "{e}");
    let e = cli
        .resolve(&full(&repo), &Rev::Ref(RefName(evil.clone())), &t)
        .await
        .unwrap_err();
    assert_eq!(e.code(), "GIT_FAILED", "{e}");
    // As a path it's just a file name that matches nothing.
    let log = cli
        .log(&full(&repo), &Rev::Head, Some(&RepoPath(evil)), 1, &t)
        .await
        .unwrap();
    assert!(log.is_empty());
    assert!(!target.exists(), "git wrote {}", target.display());
}

#[tokio::test]
async fn git_never_looks_above_the_repository() {
    let (_dir, repo, cli) = repo("ceiling").await;
    let inner = repo.join("not-a-repo");
    std::fs::create_dir_all(&inner).unwrap();
    // `inner` is inside a repository, but it isn't one: Git must not use the parent.
    let e = cli
        .status(&full(&inner), &CancelToken::new())
        .await
        .unwrap_err();
    assert!(e.to_string().contains("not a git repository"), "{e}");
}

#[tokio::test]
async fn a_cancelled_token_stops_before_git_runs() {
    let (_dir, repo, cli) = repo("cancel").await;
    let t = CancelToken::new();
    t.cancel(CancelReason::User);
    let e = cli.status(&full(&repo), &t).await.unwrap_err();
    assert_eq!(e.code(), "JOB_CANCELLED");
}

#[tokio::test]
async fn the_hooks_directory_is_made_empty() {
    let dir = Scratch::new("nohooks");
    let hooks = dir.0.join("no-hooks");
    std::fs::create_dir_all(&hooks).unwrap();
    std::fs::write(hooks.join("pre-commit"), "planted").unwrap();
    GitCli::new(system_git().await, hooks.clone()).unwrap();
    assert_eq!(std::fs::read_dir(&hooks).unwrap().count(), 0);
}

/// Repository configuration that would run programs doesn't, under the wrapper (T-GIT-1).
#[cfg(unix)]
mod hardening {
    use super::*;
    use std::os::unix::fs::PermissionsExt;

    /// A script that records it ran by creating `<dir>/<name>.ran`.
    fn tripwire(dir: &Path, name: &str, exit: i32) -> (PathBuf, PathBuf) {
        let script = dir.join(format!("{name}.sh"));
        let marker = dir.join(format!("{name}.ran"));
        std::fs::write(
            &script,
            format!("#!/bin/sh\ntouch '{}'\nexit {exit}\n", marker.display()),
        )
        .unwrap();
        std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();
        (script, marker)
    }

    /// Sets repository config directly, as an attacker's `.git/config` would.
    async fn set(repo: &Path, key: &str, value: &Path) {
        let ok = tokio::process::Command::new("git")
            .current_dir(repo)
            .args(["config", key])
            .arg(value)
            .status()
            .await
            .unwrap()
            .success();
        assert!(ok);
    }

    #[tokio::test]
    async fn fsmonitor_pager_editor_external_diff_and_proxy_never_run() {
        let (dir, repo, cli) = repo("hardening").await;
        let t = CancelToken::new();
        let (fsm, fsm_ran) = tripwire(&dir.0, "fsmonitor", 1);
        let (pager, pager_ran) = tripwire(&dir.0, "pager", 0);
        let (ext, ext_ran) = tripwire(&dir.0, "external-diff", 0);
        let (proxy, proxy_ran) = tripwire(&dir.0, "proxy", 1);
        set(&repo, "core.fsmonitor", &fsm).await;
        set(&repo, "core.pager", &pager).await;
        set(&repo, "pager.status", &pager).await;
        set(&repo, "diff.external", &ext).await;
        set(&repo, "core.gitProxy", &proxy).await;
        std::fs::write(repo.join("a.txt"), "changed\n").unwrap();

        cli.status(&full(&repo), &t).await.unwrap();
        cli.command(&full(&repo), "diff").run(&t).await.unwrap();
        cli.command(&full(&repo), "log")
            .flag("-p")
            .run(&t)
            .await
            .unwrap();
        // The git:// transport is the one core.gitProxy serves. Nothing listens on port 9.
        let _ = cli
            .command(&full(&repo), "ls-remote")
            .flag("git://127.0.0.1:9/x")
            .run(&t)
            .await;

        for (what, marker) in [
            ("core.fsmonitor", fsm_ran),
            ("core.pager", pager_ran),
            ("diff.external", ext_ran),
            ("core.gitProxy", proxy_ran),
        ] {
            assert!(!marker.exists(), "{what} ran");
        }
    }

    #[tokio::test]
    async fn hooks_run_only_for_user_commits() {
        let (dir, repo, cli) = repo("hooks").await;
        let t = CancelToken::new();
        let (hook, hook_ran) = tripwire(&dir.0, "pre-commit", 0);
        let hooks_dir = repo.join(".git").join("hooks");
        std::fs::create_dir_all(&hooks_dir).unwrap();
        std::fs::copy(&hook, hooks_dir.join("pre-commit")).unwrap();

        std::fs::write(repo.join("a.txt"), "internal\n").unwrap();
        commit(&cli, &repo, "internal").await;
        assert!(!hook_ran.exists(), "an engine-internal commit ran the hook");

        std::fs::write(repo.join("a.txt"), "user\n").unwrap();
        cli.command(&full(&repo), "add")
            .flag("-A")
            .writes()
            .run(&t)
            .await
            .unwrap();
        cli.user_command(&full(&repo), "commit")
            .unwrap()
            .flag("-q")
            .flag("-m")
            .flag("user")
            .writes()
            .run(&t)
            .await
            .unwrap();
        assert!(hook_ran.exists(), "a user commit skipped the hook");
    }

    #[tokio::test]
    async fn a_cancel_stops_a_running_git() {
        let (dir, repo, cli) = repo("cancel-running").await;
        // A pre-commit hook that sleeps, run through a user commit.
        let hook = repo.join(".git").join("hooks").join("pre-commit");
        std::fs::create_dir_all(hook.parent().unwrap()).unwrap();
        std::fs::write(&hook, "#!/bin/sh\nsleep 30\n").unwrap();
        std::fs::set_permissions(&hook, std::fs::Permissions::from_mode(0o755)).unwrap();
        std::fs::write(repo.join("a.txt"), "x\n").unwrap();
        let t = CancelToken::new();
        cli.command(&full(&repo), "add")
            .flag("-A")
            .writes()
            .run(&t)
            .await
            .unwrap();
        let canceller = {
            let t = t.clone();
            tokio::spawn(async move {
                tokio::time::sleep(std::time::Duration::from_millis(300)).await;
                t.cancel(CancelReason::User);
            })
        };
        let started = std::time::Instant::now();
        let e = cli
            .user_command(&full(&repo), "commit")
            .unwrap()
            .flag("-q")
            .flag("-m")
            .flag("x")
            .writes()
            .run(&t)
            .await
            .unwrap_err();
        canceller.await.unwrap();
        assert_eq!(e.code(), "JOB_CANCELLED");
        assert!(started.elapsed() < std::time::Duration::from_secs(15));
        drop(dir);
    }
}

#[tokio::test]
async fn file_at_reads_a_committed_file() {
    let (_dir, repo, cli) = repo("file-at").await;
    let t = CancelToken::new();
    std::fs::create_dir_all(repo.join(".veltrix")).unwrap();
    std::fs::write(repo.join(".veltrix/dependencies.json"), "{\"v\":1}\n").unwrap();
    commit(&cli, &repo, "config").await;
    // Changed on disk after the commit: the committed version is read.
    std::fs::write(repo.join(".veltrix/dependencies.json"), "{\"v\":2}\n").unwrap();
    let head = cli.resolve(&full(&repo), &Rev::Head, &t).await.unwrap();
    let got = cli
        .file_at(
            &full(&repo),
            &head,
            &RepoPath::new(".veltrix/dependencies.json").unwrap(),
            &t,
        )
        .await;
    assert_eq!(got.as_deref(), Some(&b"{\"v\":1}\n"[..]));
    assert_eq!(
        cli.file_at(
            &full(&repo),
            &head,
            &RepoPath::new("missing.json").unwrap(),
            &t
        )
        .await,
        None
    );
    // A path that would read as an option is still a path.
    assert_eq!(
        cli.file_at(&full(&repo), &head, &RepoPath::new("--help").unwrap(), &t)
            .await,
        None
    );
}

#[cfg(unix)]
#[tokio::test]
async fn tree_lists_files_and_links() {
    let (_dir, repo, cli) = repo("tree").await;
    let t = CancelToken::new();
    std::fs::create_dir_all(repo.join("sub dir")).unwrap();
    std::fs::write(repo.join("sub dir/b.txt"), "b\n").unwrap();
    std::os::unix::fs::symlink("../outside", repo.join("link")).unwrap();
    commit(&cli, &repo, "more").await;
    let head = cli.resolve(&full(&repo), &Rev::Head, &t).await.unwrap();
    let entries = cli
        .tree(&full(&repo), &head, 100, &t)
        .await
        .unwrap()
        .unwrap();
    let got: Vec<(&str, bool)> = entries
        .iter()
        .map(|e| (e.path.as_str(), e.symlink))
        .collect();
    assert_eq!(
        got,
        [("a.txt", false), ("link", true), ("sub dir/b.txt", false)]
    );
    assert_eq!(
        cli.tree(&full(&repo), &head, 2, &t).await.unwrap(),
        None,
        "over the limit"
    );
}

#[tokio::test]
async fn changed_paths_between_commits() {
    let (_dir, repo, cli) = repo("changed").await;
    let t = CancelToken::new();
    let first = cli.resolve(&full(&repo), &Rev::Head, &t).await.unwrap();
    std::fs::create_dir_all(repo.join("src")).unwrap();
    std::fs::write(repo.join("src/x y.php"), "<?php\n").unwrap();
    std::fs::write(repo.join("a.txt"), "two\n").unwrap();
    commit(&cli, &repo, "second").await;
    let second = cli.resolve(&full(&repo), &Rev::Head, &t).await.unwrap();
    let mut got = cli
        .changed_paths(&full(&repo), &first, &second, &t)
        .await
        .unwrap();
    got.sort();
    assert_eq!(got, ["a.txt", "src/x y.php"]);
    assert!(
        cli.changed_paths(&full(&repo), &second, &second, &t)
            .await
            .unwrap()
            .is_empty()
    );
}
