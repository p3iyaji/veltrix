use super::*;
use crate::git::{Detection, Search, detect};
use crate::test_support::TempDir;

const PROJECT: [u8; 16] = [3; 16];

fn run_id(n: u8) -> [u8; 16] {
    [0x10 + n; 16]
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

struct Setup {
    dir: TempDir,
    repo: PathBuf,
    cli: GitCli,
    worktrees: Worktrees,
    db: Database,
}

async fn git(cli: &GitCli, repo: &Path, args: &[&'static str]) -> String {
    let mut cmd = cli.command(&full(repo), args[0]);
    for a in &args[1..] {
        cmd = cmd.flag(a);
    }
    String::from_utf8(cmd.writes().run(&CancelToken::new()).await.unwrap()).unwrap()
}

/// A repository with two commits of `a.txt` ("one", then "two"), an uncommitted change on
/// top, its project and repository rows, and the worktrees under `<dir>/data`.
async fn setup(name: &str) -> (Setup, Oid, Oid) {
    let dir = TempDir::new(name);
    let repo = dir.path().join("repo");
    std::fs::create_dir_all(&repo).unwrap();
    let repo = std::fs::canonicalize(&repo).unwrap();
    #[cfg(windows)]
    let repo = PathBuf::from(repo.to_string_lossy().trim_start_matches(r"\\?\"));
    let cli = GitCli::new(system_git().await, dir.path().join("no-hooks")).unwrap();
    git(&cli, &repo, &["init", "-q"]).await;
    git(&cli, &repo, &["config", "user.name", "t"]).await;
    git(&cli, &repo, &["config", "user.email", "t@example.com"]).await;
    // As on a Windows machine set to convert line endings: worktrees must not.
    git(&cli, &repo, &["config", "core.autocrlf", "true"]).await;
    let mut shas = Vec::new();
    for text in ["one\n", "two\n"] {
        std::fs::write(repo.join("a.txt"), text).unwrap();
        git(&cli, &repo, &["add", "-A"]).await;
        git(&cli, &repo, &["commit", "-qm", "c"]).await;
        shas.push(Oid::new(git(&cli, &repo, &["rev-parse", "HEAD"]).await.trim()).unwrap());
    }
    std::fs::write(repo.join("a.txt"), "uncommitted\n").unwrap();

    let data = dir.path().join("data");
    std::fs::create_dir_all(&data).unwrap();
    let db = Database::open(&data).unwrap();
    let path = repo.to_string_lossy().into_owned();
    db.write(move |tx| {
        tx.execute(
            "INSERT INTO workspaces (id, name, created_at) VALUES (?1, 'W', 't')",
            [[1u8; 16].as_slice()],
        )?;
        tx.execute(
            "INSERT INTO repositories (id, path, created_at) VALUES (?1, ?2, 't')",
            rusqlite::params![[2u8; 16].as_slice(), path],
        )?;
        tx.execute(
            "INSERT INTO projects (id, workspace_id, repository_id, name, slug, created_at)
             VALUES (?1, ?2, ?3, 'App', 'app', 't')",
            rusqlite::params![
                PROJECT.as_slice(),
                [1u8; 16].as_slice(),
                [2u8; 16].as_slice()
            ],
        )
        .map(drop)
    })
    .await
    .unwrap();
    let worktrees = Worktrees::new(&data);
    let two = shas.pop().unwrap();
    let one = shas.pop().unwrap();
    (
        Setup {
            dir,
            repo,
            cli,
            worktrees,
            db,
        },
        one,
        two,
    )
}

impl Setup {
    /// A pipeline run `n` in `state`, pinned until `pinned_until`.
    async fn run(&self, n: u8, state: &'static str, pinned_until: Option<String>) -> [u8; 16] {
        let id = run_id(n);
        self.db
            .write(move |tx| {
                tx.execute(
                    "INSERT INTO jobs (id, kind, project_id, state, input_hash, input,
                       correlation_id, created_at)
                     VALUES (?1, 'pipeline_run', ?2, 'running', 'h', '{}', ?1, 't')",
                    rusqlite::params![id.as_slice(), PROJECT.as_slice()],
                )?;
                tx.execute(
                    "INSERT INTO pipeline_runs (id, project_id, number, trigger_type, commit_sha,
                       config_hash, pipeline_name, state, created_at, pinned_until)
                     VALUES (?1, ?2, ?3, 'manual', 'x', 'h', 'main', ?4, 't', ?5)",
                    rusqlite::params![id.as_slice(), PROJECT.as_slice(), n, state, pinned_until],
                )
                .map(drop)
            })
            .await
            .unwrap();
        id
    }

    /// A job `n` in `state` with no pipeline run.
    async fn job(&self, n: u8, state: &'static str) -> [u8; 16] {
        let id = run_id(n);
        self.db
            .write(move |tx| {
                tx.execute(
                    "INSERT INTO jobs (id, kind, project_id, state, input_hash, input,
                       correlation_id, created_at)
                     VALUES (?1, 'compat.level2', ?2, ?3, 'h', '{}', ?1, 't')",
                    rusqlite::params![id.as_slice(), PROJECT.as_slice(), state],
                )
                .map(drop)
            })
            .await
            .unwrap();
        id
    }

    async fn create(&self, run: &[u8; 16], sha: &Oid) -> Result<PathBuf, GitError> {
        self.worktrees
            .create(
                &self.cli,
                &full(&self.repo),
                &PROJECT,
                run,
                sha,
                &CancelToken::new(),
            )
            .await
    }

    /// Worktrees Git knows of, other than the repository itself.
    async fn registered(&self) -> usize {
        git(&self.cli, &self.repo, &["worktree", "list", "--porcelain"])
            .await
            .lines()
            .filter(|l| l.starts_with("worktree "))
            .count()
            - 1
    }
}

#[test]
fn worktrees_live_under_data_by_project_and_run() {
    let w = Worktrees::new(Path::new("/data"));
    assert_eq!(
        w.path(&PROJECT, &run_id(1)),
        Path::new("/data/worktrees/03030303-0303-0303-0303-030303030303")
            .join("11111111-1111-1111-1111-111111111111")
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn a_worktree_holds_the_commit_not_the_working_copy() {
    let (s, one, _two) = setup("wt-create").await;
    let run = s.run(1, "preparing", None).await;
    let path = s.create(&run, &one).await.unwrap();
    assert_eq!(path, s.worktrees.path(&PROJECT, &run));
    assert_eq!(
        std::fs::read_to_string(path.join("a.txt")).unwrap(),
        "one\n"
    );
    // Detached at the commit; the user's copy is untouched.
    assert_eq!(
        git(&s.cli, &path, &["rev-parse", "HEAD"]).await.trim(),
        one.as_str()
    );
    let head = git(&s.cli, &path, &["rev-parse", "--abbrev-ref", "HEAD"]).await;
    assert_eq!(head.trim(), "HEAD");
    assert_eq!(
        std::fs::read_to_string(s.repo.join("a.txt")).unwrap(),
        "uncommitted\n"
    );
    assert_eq!(s.registered().await, 1);

    // A leftover from an earlier attempt is replaced.
    std::fs::write(path.join("stray"), "x").unwrap();
    let again = s.create(&run, &one).await.unwrap();
    assert!(!again.join("stray").exists());
    assert_eq!(s.registered().await, 1);
}

#[tokio::test(flavor = "multi_thread")]
async fn failed_or_cancelled_checkouts_leave_nothing() {
    let (s, _one, _two) = setup("wt-fail").await;
    let run = s.run(1, "preparing", None).await;
    let missing = Oid::new(&"0".repeat(40)).unwrap();
    let e = s.create(&run, &missing).await.unwrap_err();
    assert_eq!(e.code(), "GIT_FAILED");
    assert!(!s.worktrees.path(&PROJECT, &run).exists());

    let token = CancelToken::new();
    token.cancel(crate::cancel::CancelReason::User);
    let one = Oid::new(git(&s.cli, &s.repo, &["rev-parse", "HEAD~1"]).await.trim()).unwrap();
    let e = s
        .worktrees
        .create(&s.cli, &full(&s.repo), &PROJECT, &run, &one, &token)
        .await
        .unwrap_err();
    assert_eq!(e.code(), "JOB_CANCELLED");
    assert!(!s.worktrees.path(&PROJECT, &run).exists());
    assert_eq!(s.registered().await, 0);
}

#[tokio::test(flavor = "multi_thread")]
async fn untrusted_filters_block_the_checkout_other_untrusted_keys_dont() {
    let (s, one, _two) = setup("wt-trust").await;
    let run = s.run(1, "preparing", None).await;
    let with_filters = Repo::new(
        &s.repo,
        Trust::Reduced {
            filters: vec!["lfs".into()],
            ssh_command: false,
        },
    );
    let e = s
        .worktrees
        .create(
            &s.cli,
            &with_filters,
            &PROJECT,
            &run,
            &one,
            &CancelToken::new(),
        )
        .await
        .unwrap_err();
    assert_eq!(e.code(), "GIT_REPO_UNTRUSTED");
    assert!(e.to_string().contains("lfs"), "{e}");
    s.worktrees
        .create(
            &s.cli,
            &bare_trust(&s.repo),
            &PROJECT,
            &run,
            &one,
            &CancelToken::new(),
        )
        .await
        .unwrap();
}

#[tokio::test(flavor = "multi_thread")]
async fn finishing_removes_the_worktree_unless_pinned() {
    let (s, one, two) = setup("wt-finish").await;
    let plain_run = s.run(1, "running", None).await;
    let pinned_run = s.run(2, "running", None).await;
    let a = s.create(&plain_run, &one).await.unwrap();
    let b = s.create(&pinned_run, &two).await.unwrap();

    let until = pin(&s.db, &pinned_run, true).await.unwrap().unwrap();
    assert!(until > now());
    assert_eq!(pinned_until(&s.db, &pinned_run).await.unwrap(), Some(until));
    let e = pin(&s.db, &run_id(9), true).await.unwrap_err();
    assert_eq!(e.data["code"], "JOB_NOT_FOUND", "{e:?}");

    let repo = full(&s.repo);
    assert!(
        s.worktrees
            .finish(&s.db, &s.cli, &repo, &PROJECT, &plain_run)
            .await
            .unwrap()
    );
    assert!(
        !s.worktrees
            .finish(&s.db, &s.cli, &repo, &PROJECT, &pinned_run)
            .await
            .unwrap()
    );
    assert!(!a.exists());
    assert!(b.exists());
    assert_eq!(s.registered().await, 1);

    // Unpinned, it goes.
    assert_eq!(pin(&s.db, &pinned_run, false).await.unwrap(), None);
    assert!(
        s.worktrees
            .finish(&s.db, &s.cli, &repo, &PROJECT, &pinned_run)
            .await
            .unwrap()
    );
    assert!(!b.exists());
    assert_eq!(s.registered().await, 0);
}

#[tokio::test(flavor = "multi_thread")]
async fn the_sweep_keeps_only_what_runs_need() {
    let (s, one, _two) = setup("wt-sweep").await;
    let later = rfc3339_utc_millis(now_millis() + 60_000);
    let earlier = rfc3339_utc_millis(now_millis() - 60_000);
    let running = s.run(1, "running", None).await;
    let interrupted = s.run(2, "interrupted", None).await;
    let done = s.run(3, "succeeded", None).await;
    let pinned = s.run(4, "failed", Some(later)).await;
    let expired = s.run(5, "cancelled", Some(earlier)).await;
    let no_row = run_id(6);
    // Jobs owning a worktree without a pipeline run (Level 2).
    let job_running = s.job(7, "running").await;
    let job_done = s.job(8, "succeeded").await;
    for r in [
        &running,
        &interrupted,
        &done,
        &pinned,
        &expired,
        &no_row,
        &job_running,
        &job_done,
    ] {
        s.create(r, &one).await.unwrap();
    }
    // A run's workspace copies live with it (E20-03).
    let copy_kept = s
        .worktrees
        .path(&PROJECT, &running)
        .with_file_name(format!("{}.ws-0", uuid_string(&running)));
    let copy_gone = s
        .worktrees
        .path(&PROJECT, &done)
        .with_file_name(format!("{}.ws-1", uuid_string(&done)));
    std::fs::create_dir_all(copy_kept.join("src")).unwrap();
    std::fs::create_dir_all(copy_gone.join("src")).unwrap();
    // Stray entries: a non-UUID folder in the project, a folder for an unknown project.
    let project_dir = s.worktrees.path(&PROJECT, &running);
    let project_dir = project_dir.parent().unwrap();
    std::fs::create_dir_all(project_dir.join("junk")).unwrap();
    let unknown = s.worktrees.root().join(uuid_string(&[9; 16])).join("x");
    std::fs::create_dir_all(&unknown).unwrap();

    let swept = s.worktrees.sweep(&s.db, &s.cli).await.unwrap();
    assert_eq!(
        swept,
        Swept {
            removed: 7,
            kept: 5
        }
    );
    for (r, kept) in [
        (&running, true),
        (&interrupted, true),
        (&pinned, true),
        (&done, false),
        (&expired, false),
        (&no_row, false),
        (&job_running, true),
        (&job_done, false),
    ] {
        assert_eq!(
            s.worktrees.path(&PROJECT, r).exists(),
            kept,
            "{}",
            uuid_string(r)
        );
    }
    assert!(!project_dir.join("junk").exists());
    assert!(
        copy_kept.exists() && !copy_gone.exists(),
        "workspace copies follow their run"
    );
    assert!(
        !unknown.parent().unwrap().exists(),
        "empty project folders go"
    );
    assert_eq!(s.registered().await, 4, "removed ones are unregistered");

    // A repository that vanished: the folders still go.
    std::fs::remove_dir_all(&s.repo).unwrap();
    s.db.write(move |tx| {
        tx.execute(
            "UPDATE pipeline_runs SET state = 'succeeded', pinned_until = NULL",
            [],
        )?;
        tx.execute("UPDATE jobs SET state = 'failed'", [])
    })
    .await
    .unwrap();
    let swept = s.worktrees.sweep(&s.db, &s.cli).await.unwrap();
    assert_eq!(
        swept,
        Swept {
            removed: 5,
            kept: 0
        }
    );
    assert!(!s.worktrees.path(&PROJECT, &running).exists());
    assert!(
        !s.worktrees.path(&PROJECT, &job_running).exists(),
        "a failed job's goes"
    );
    drop(s.dir);
}
