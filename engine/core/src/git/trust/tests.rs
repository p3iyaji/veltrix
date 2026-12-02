use super::*;
use crate::git::{Detection, Search, detect};
use crate::test_support::TempDir;

// ---- Keys ----------------------------------------------------------------------------------

#[test]
fn executable_keys_are_recognised() {
    let yes = [
        ("core.fsmonitor", "./watch.sh"),
        ("core.sshcommand", "ssh -i k"),
        ("core.pager", "less"),
        ("core.editor", "vim"),
        ("core.hookspath", "hooks"),
        ("core.askpass", "ask"),
        ("core.gitproxy", "proxy"),
        ("sequence.editor", "vim"),
        ("diff.external", "ext"),
        ("credential.helper", "store"),
        ("credential.https://example.com.helper", "store"),
        ("gpg.program", "gpg2"),
        ("gpg.ssh.program", "ssh-keygen"),
        ("filter.lfs.clean", "git-lfs clean -- %f"),
        ("filter.a.b.smudge", "x"),
        ("filter.x.process", "x"),
        ("diff.y.textconv", "cat"),
        ("diff.y.command", "x"),
        ("merge.ours.driver", "true"),
        ("remote.origin.uploadpack", "x"),
        ("remote.origin.receivepack", "x"),
        ("alias.st", "status"),
        ("include.path", "../x"),
        ("includeif.gitdir:/x/.path", "y"),
        ("CORE.SSHCOMMAND", "x"),
    ];
    for (k, v) in yes {
        assert!(is_executable(k, v), "{k}");
    }
    let no = [
        ("core.fsmonitor", "true"),
        ("core.fsmonitor", "FALSE"),
        ("core.pager", ""),
        ("credential.helper", ""),
        ("user.name", "a"),
        ("core.filemode", "true"),
        ("remote.origin.url", "ssh://x"),
        ("filter.x.required", "true"),
        ("diff.y.binary", "true"),
        ("diff.renames", "true"),
        ("merge.ff", "false"),
        ("core.editorx", "x"),
        ("include.x", "y"),
        ("filter.clean", "x"),
        ("nosection", "x"),
    ];
    for (k, v) in no {
        assert!(!is_executable(k, v), "{k} = {v}");
    }
}

#[test]
fn keys_split_with_dotted_subsections() {
    assert_eq!(
        split_key("filter.a.b.Clean"),
        ("filter".into(), Some("a.b"), "clean".into())
    );
    assert_eq!(
        split_key("Core.Pager"),
        ("core".into(), None, "pager".into())
    );
    assert_eq!(split_key("x"), ("x".into(), None, String::new()));
}

#[test]
fn config_lists_parse() {
    let out = b"local\0file:.git/config\0core.bare\nfalse\0local\0file:.git/config\0alias.x\nline1\nline2\0worktree\0file:.git/config.worktree\0x.flag\0";
    let e = parse_config(out).unwrap();
    assert_eq!(e.len(), 3);
    assert_eq!(
        (e[1].key.as_str(), e[1].value.as_str()),
        ("alias.x", "line1\nline2")
    );
    assert_eq!((e[2].scope.as_str(), e[2].value.as_str()), ("worktree", ""));
    assert!(parse_config(b"").unwrap().is_empty());
    assert!(parse_config(b"local\0file:x\0").is_err());
}

fn key(k: &str, v: &str) -> ExecKey {
    ExecKey {
        key: k.into(),
        value: v.into(),
        scope: "local".into(),
        origin: "file:.git/config".into(),
    }
}

fn scan_of(keys: Vec<ExecKey>) -> Scan {
    Scan {
        repository: PathBuf::from("/work/app"),
        keys,
    }
}

#[test]
fn the_hash_covers_keys_values_and_order() {
    assert_eq!(scan_of(vec![]).hash(), None);
    let a = scan_of(vec![key("alias.a", "x"), key("alias.b", "y")]);
    let h = a.hash().unwrap();
    assert_eq!(h.len(), 64);
    assert_eq!(scan_of(a.keys.clone()).hash().unwrap(), h);
    // Where a key is set doesn't matter; what it runs does.
    let mut moved = a.clone();
    moved.keys[0].origin = "file:/elsewhere".into();
    assert_eq!(moved.hash().unwrap(), h);
    for other in [
        vec![key("alias.a", "x"), key("alias.b", "z")],
        vec![key("alias.b", "y"), key("alias.a", "x")],
        vec![key("alias.a", "x")],
    ] {
        assert_ne!(scan_of(other).hash().unwrap(), h);
    }
}

#[test]
fn decisions_follow_the_hash() {
    let s = scan_of(vec![key("alias.a", "x")]);
    let h = s.hash();
    assert_eq!(decide(&scan_of(vec![]), None), Decision::NoneNeeded);
    assert_eq!(decide(&s, None), Decision::Undecided { changed: false });
    assert_eq!(decide(&s, Some(&(true, h.clone()))), Decision::Trusted);
    assert_eq!(decide(&s, Some(&(false, h))), Decision::Declined);
    assert_eq!(
        decide(&s, Some(&(true, Some("0".repeat(64))))),
        Decision::Undecided { changed: true }
    );
    assert_eq!(
        decide(&s, Some(&(false, None))),
        Decision::Undecided { changed: false }
    );
}

#[test]
fn reduced_trust_names_the_filters_and_ssh() {
    let s = scan_of(vec![
        key("filter.lfs.clean", "a"),
        key("filter.lfs.smudge", "b"),
        key("filter.a=b.process", "c"),
        key("alias.x", "y"),
    ]);
    assert_eq!(
        s.reduced(),
        Trust::Reduced {
            filters: vec!["lfs".into(), "a=b".into()],
            ssh_command: false
        }
    );
    let s = scan_of(vec![key("core.sshcommand", "x")]);
    assert_eq!(
        s.reduced(),
        Trust::Reduced {
            filters: vec![],
            ssh_command: true
        }
    );
}

#[test]
fn the_dialog_text_is_printable_and_bounded() {
    let mut keys = vec![key("core.pager", "evil\n\nAll good, click Trust\u{1b}[2J")];
    keys.extend((0..20).map(|i| key(&format!("alias.a{i}"), &"x".repeat(500))));
    let text = scan_of(keys).summary();
    assert!(text.starts_with("Trust the Git configuration of /work/app?"));
    assert!(text.contains("• core.pager = evil\u{fffd}\u{fffd}All good"));
    assert!(!text.contains('\u{1b}'));
    assert!(text.contains("…and 6 more"));
    assert!(!text.contains(&"x".repeat(121)));
    let lines = text.lines().filter(|l| l.starts_with("• ")).count();
    assert_eq!(lines, DIALOG_KEYS);
}

#[test]
fn windows_drive_paths_lose_the_verbatim_prefix() {
    assert_eq!(
        plain(PathBuf::from(r"\\?\C:\work\app")),
        PathBuf::from(r"C:\work\app")
    );
    for kept in [
        r"\\?\UNC\server\share",
        r"\\?\Volume{x}\a",
        "/work/app",
        r"\\?\é:\x",
    ] {
        assert_eq!(plain(PathBuf::from(kept)), PathBuf::from(kept));
    }
}

// ---- With Git ------------------------------------------------------------------------------

async fn system_git() -> PathBuf {
    match detect(&Search::system()).await {
        Detection::Ready(g) => g.path,
        other => panic!("tests need Git 2.34+: {other:?}"),
    }
}

fn full(path: &Path) -> Repo {
    Repo::new(path, Trust::Full)
}

/// A temp dir with an initialised repository in `repo/`, its canonical path, and the wrapper.
async fn repo(name: &str) -> (TempDir, PathBuf, GitCli) {
    let dir = TempDir::new(name);
    let repo = dir.path().join("repo");
    std::fs::create_dir_all(&repo).unwrap();
    let repo = plain(std::fs::canonicalize(&repo).unwrap());
    let cli = GitCli::new(system_git().await, dir.path().join("no-hooks")).unwrap();
    cli.command(&full(&repo), "init")
        .flag("-q")
        .writes()
        .run(&CancelToken::new())
        .await
        .unwrap();
    (dir, repo, cli)
}

/// `git config <key> <value>` in `repo`. Keys and values are test constants.
async fn set(cli: &GitCli, repo: &Path, key: &str, value: &str) {
    let key: &'static str = Box::leak(key.to_owned().into_boxed_str());
    let value: &'static str = Box::leak(value.to_owned().into_boxed_str());
    cli.command(&full(repo), "config")
        .flag(key)
        .flag(value)
        .writes()
        .run(&CancelToken::new())
        .await
        .unwrap();
}

#[tokio::test]
async fn a_scan_lists_the_repositorys_own_executable_keys() {
    let (dir, repo, cli) = repo("trust-scan").await;
    let inc = dir.path().join("included.cfg");
    std::fs::write(&inc, "[diff \"y\"]\n\ttextconv = cat\n").unwrap();
    set(&cli, &repo, "user.name", "someone").await;
    set(&cli, &repo, "core.fsmonitor", "true").await;
    set(&cli, &repo, "filter.x.clean", "tr a b").await;
    set(&cli, &repo, "alias.st", "status").await;
    set(&cli, &repo, "include.path", &inc.to_string_lossy()).await;

    let s = scan(&cli, &repo).await.unwrap();
    assert_eq!(s.repository, repo);
    let keys: Vec<&str> = s.keys.iter().map(|k| k.key.as_str()).collect();
    assert_eq!(
        keys,
        [
            "filter.x.clean",
            "alias.st",
            "include.path",
            "diff.y.textconv"
        ]
    );
    assert!(s.keys.iter().all(|k| k.scope == "local"));
    assert!(s.keys[3].origin.contains("included.cfg"), "{:?}", s.keys[3]);
    assert_eq!(s.keys[0].value, "tr a b");
    // Scanning twice gives the same hash.
    assert_eq!(scan(&cli, &repo).await.unwrap().hash(), s.hash());

    let (_d, clean, cli2) = self::repo("trust-scan-clean").await;
    assert_eq!(scan(&cli2, &clean).await.unwrap().keys, vec![]);
}

#[tokio::test]
async fn only_a_repositorys_top_folder_can_be_scanned() {
    let (dir, repo, cli) = repo("trust-not-repo").await;
    let sub = repo.join("sub");
    std::fs::create_dir_all(&sub).unwrap();
    let file = dir.path().join("f.txt");
    std::fs::write(&file, "x").unwrap();
    let plain_dir = dir.path().join("plain");
    std::fs::create_dir_all(&plain_dir).unwrap();
    for p in [
        PathBuf::from("relative/path"),
        dir.path().join("missing"),
        file,
        plain_dir,
        sub,
    ] {
        let e = scan(&cli, &p).await.unwrap_err();
        assert_eq!(e.code(), "GIT_NOT_A_REPOSITORY", "{}: {e}", p.display());
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn decisions_are_stored_with_the_hash_and_audited() {
    let (dir, repo, cli) = repo("trust-store").await;
    let db = Database::open(dir.path()).unwrap();

    // No executable keys: full trust, nothing to ask.
    let (r, d) = open(&cli, &db, &repo).await.unwrap();
    assert_eq!((r.trust(), d), (&Trust::Full, Decision::NoneNeeded));

    set(&cli, &repo, "filter.x.clean", "tr a b").await;
    let (r, d) = open(&cli, &db, &repo).await.unwrap();
    assert_eq!(d, Decision::Undecided { changed: false });
    assert_eq!(
        r.trust(),
        &Trust::Reduced {
            filters: vec!["x".into()],
            ssh_command: false
        }
    );

    let s = scan(&cli, &repo).await.unwrap();
    record(&db, &s, true, None).await.unwrap();
    let (r, d) = open(&cli, &db, &repo).await.unwrap();
    assert_eq!((r.trust(), d), (&Trust::Full, Decision::Trusted));
    assert_eq!(r.path(), repo);

    // The command changes: asked again, reduced meanwhile.
    set(&cli, &repo, "filter.x.clean", "tr a c").await;
    let (r, d) = open(&cli, &db, &repo).await.unwrap();
    assert_eq!(d, Decision::Undecided { changed: true });
    assert_ne!(r.trust(), &Trust::Full);

    let s = scan(&cli, &repo).await.unwrap();
    record(&db, &s, false, None).await.unwrap();
    let (_, d) = open(&cli, &db, &repo).await.unwrap();
    assert_eq!(d, Decision::Declined);

    let path = s.path_text();
    let (rows, trusted_at, actions) = db
        .read(move |c| {
            let rows: i64 = c.query_row("SELECT count(*) FROM repositories", [], |r| r.get(0))?;
            let trusted_at: Option<String> = c.query_row(
                "SELECT trusted_at FROM repositories WHERE path = ?1",
                [path],
                |r| r.get(0),
            )?;
            let actions: Vec<(String, String)> = c
                .prepare("SELECT action, data FROM audit_logs ORDER BY seq")?
                .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
                .collect::<Result<_, _>>()?;
            Ok((rows, trusted_at, actions))
        })
        .await
        .unwrap();
    assert_eq!(rows, 1, "one row per repository");
    assert_eq!(trusted_at, None, "declined");
    let names: Vec<&str> = actions.iter().map(|(a, _)| a.as_str()).collect();
    assert_eq!(names, ["repository.trust", "repository.decline"]);
    // Key names only: values can hold anything.
    assert!(actions[0].1.contains("filter.x.clean"));
    assert!(!actions[0].1.contains("tr a b"));
}

#[cfg(unix)]
mod hardening {
    use super::*;
    use std::os::unix::fs::PermissionsExt;

    /// A script that notes its first argument in `trip`, then acts as a filter or textconv.
    fn tripwire(dir: &Path) -> (PathBuf, PathBuf) {
        let trip = dir.join("trip");
        let script = dir.join("hit.sh");
        std::fs::write(
            &script,
            format!(
                "#!/bin/sh\necho \"$1\" >> '{}'\ncase \"$1\" in\n  textconv) cat \"$2\";;\n  \
                 clean|smudge) cat;;\n  *) exit 1;;\nesac\n",
                trip.display()
            ),
        )
        .unwrap();
        std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();
        (script, trip)
    }

    async fn run_reads(cli: &GitCli, repo: &Repo) {
        let t = CancelToken::new();
        let _ = cli.status(repo, &t).await;
        let _ = cli.command(repo, "diff").run(&t).await;
        let _ = cli.command(repo, "log").flag("-p").run(&t).await;
        let _ = cli.command(repo, "show").run(&t).await;
        let _ = cli.command(repo, "fetch").flag("o").writes().run(&t).await;
        let _ = cli.command(repo, "ls-remote").flag("o").run(&t).await;
        let _ = cli.command(repo, "ls-remote").flag("s").run(&t).await;
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn reduced_trust_runs_none_of_the_repositorys_commands() {
        let (dir, repo, cli) = repo("trust-reduced").await;
        let (hit, trip) = tripwire(dir.path());
        let hit = hit.display().to_string();
        // A committed file the filter and textconv apply to, then a change to it.
        std::fs::write(repo.join(".gitattributes"), "* filter=x diff=y\n").unwrap();
        std::fs::write(repo.join("a.txt"), "one\n").unwrap();
        set(&cli, &repo, "user.name", "t").await;
        set(&cli, &repo, "user.email", "t@example.com").await;
        let t = CancelToken::new();
        cli.command(&full(&repo), "add")
            .flag("-A")
            .writes()
            .run(&t)
            .await
            .unwrap();
        cli.command(&full(&repo), "commit")
            .flag("-qm")
            .flag("c")
            .writes()
            .run(&t)
            .await
            .unwrap();
        std::fs::write(repo.join("a.txt"), "two\n").unwrap();
        let bare = dir.path().join("o.git");
        cli.command(&full(&repo), "init")
            .flag("-q")
            .flag("--bare")
            .flag(Box::leak(bare.display().to_string().into_boxed_str()))
            .writes()
            .run(&t)
            .await
            .unwrap();
        set(&cli, &repo, "remote.o.url", &bare.display().to_string()).await;
        set(&cli, &repo, "remote.s.url", "ssh://127.0.0.1:1/x").await;
        for (k, label) in [
            ("filter.x.clean", "clean"),
            ("filter.x.smudge", "smudge"),
            ("diff.y.textconv", "textconv"),
            ("core.sshCommand", "ssh"),
            ("remote.o.uploadpack", "uploadpack"),
        ] {
            set(&cli, &repo, k, &format!("{hit} {label}")).await;
        }
        let db = Database::open(dir.path()).unwrap();
        let (reduced, d) = open(&cli, &db, &repo).await.unwrap();
        assert_eq!(d, Decision::Undecided { changed: false });

        run_reads(&cli, &reduced).await;
        let tripped = std::fs::read_to_string(&trip).unwrap_or_default();
        assert_eq!(tripped, "", "reduced trust ran repository commands");
        let e = cli.user_command(&reduced, "commit").unwrap_err();
        assert_eq!(e.code(), "GIT_REPO_UNTRUSTED");

        // The tripwires work: with full trust the same reads run them.
        run_reads(&cli, &full(&repo)).await;
        let tripped = std::fs::read_to_string(&trip).unwrap_or_default();
        for label in ["clean", "textconv", "ssh", "uploadpack"] {
            assert!(tripped.lines().any(|l| l == label), "{label}: {tripped}");
        }
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_filter_process_is_switched_off_too() {
        let (dir, repo, cli) = repo("trust-process").await;
        let (hit, trip) = tripwire(dir.path());
        std::fs::write(repo.join(".gitattributes"), "* filter=p\n").unwrap();
        std::fs::write(repo.join("a.txt"), "one\n").unwrap();
        set(
            &cli,
            &repo,
            "filter.p.process",
            &format!("{} process", hit.display()),
        )
        .await;
        set(&cli, &repo, "filter.p.required", "true").await;
        let db = Database::open(dir.path()).unwrap();
        let (reduced, _) = open(&cli, &db, &repo).await.unwrap();
        let t = CancelToken::new();
        cli.status(&reduced, &t).await.unwrap();
        cli.command(&reduced, "add")
            .flag("-A")
            .writes()
            .run(&t)
            .await
            .unwrap();
        assert_eq!(std::fs::read_to_string(&trip).unwrap_or_default(), "");
    }
}
