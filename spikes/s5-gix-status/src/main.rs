//! Spike S5: does `gix` status match `git status --porcelain=v2`, and how fast is it? (throwaway)
//!
//! Usage: spike-s5-gix-status <repo> [runs]
//! Normalises both into `path -> XY` (X = index vs HEAD, Y = worktree vs index, `??` untracked,
//! `UU` any conflict), prints differences, and times both (median of `runs`, default 5).

use std::collections::BTreeMap;
use std::process::Command;
use std::time::Instant;

use anyhow::{Result, bail};
use gix::bstr::ByteSlice;
use gix::status::index_worktree::Item as Iw;
use gix::status::plumbing::index_as_worktree::{Change as WtChange, EntryStatus};

type Status = BTreeMap<String, String>;

fn set(map: &mut Status, path: &str, x: Option<char>, y: Option<char>) {
    let e = map.entry(path.to_string()).or_insert_with(|| "..".to_string());
    let mut c: Vec<char> = e.chars().collect();
    if let Some(x) = x {
        c[0] = x;
    }
    if let Some(y) = y {
        c[1] = y;
    }
    *e = c.into_iter().collect();
}

fn kind(mode: gix::index::entry::Mode) -> u8 {
    use gix::index::entry::Mode;
    if mode.contains(Mode::SYMLINK) {
        1
    } else if mode.contains(Mode::COMMIT) {
        2
    } else {
        0
    }
}

fn gix_status(repo_path: &str) -> Result<(Status, usize)> {
    let repo = if std::env::var_os("REDUCED_TRUST").is_some() {
        // What the engine would use before the user trusts the repository's config.
        gix::open_opts(repo_path, gix::open::Options::default().with_enforced_trust(gix::sec::Trust::Reduced))?
    } else {
        gix::open(repo_path)?
    };
    let iter = repo
        .status(gix::progress::Discard)?
        .untracked_files(gix::status::UntrackedFiles::Files)
        .index_worktree_rewrites(None) // git status doesn't detect worktree renames
        .into_iter(None)?;
    let (mut map, mut stat_only) = (Status::new(), 0usize);
    for item in iter {
        match item? {
            gix::status::Item::TreeIndex(change) => {
                use gix::diff::index::ChangeRef::*;
                match change {
                    Addition { location, .. } => set(&mut map, &location.to_str_lossy(), Some('A'), None),
                    Deletion { location, .. } => set(&mut map, &location.to_str_lossy(), Some('D'), None),
                    Modification { location, previous_entry_mode, entry_mode, .. } => {
                        let x = if kind(previous_entry_mode) != kind(entry_mode) { 'T' } else { 'M' };
                        set(&mut map, &location.to_str_lossy(), Some(x), None)
                    }
                    Rewrite { location, copy, .. } => {
                        set(&mut map, &location.to_str_lossy(), Some(if copy { 'C' } else { 'R' }), None)
                    }
                }
            }
            gix::status::Item::IndexWorktree(item) => match item {
                Iw::Modification { rela_path, status, .. } => {
                    let p = rela_path.to_str_lossy();
                    match status {
                        EntryStatus::Conflict { .. } => set(&mut map, &p, Some('U'), Some('U')),
                        EntryStatus::Change(WtChange::Removed) => set(&mut map, &p, None, Some('D')),
                        EntryStatus::Change(WtChange::Type { .. }) => set(&mut map, &p, None, Some('T')),
                        EntryStatus::Change(WtChange::Modification { executable_bit_changed, content_change, .. }) => {
                            if executable_bit_changed || content_change.is_some() {
                                set(&mut map, &p, None, Some('M'))
                            } else {
                                stat_only += 1
                            }
                        }
                        EntryStatus::Change(WtChange::SubmoduleModification(_)) => set(&mut map, &p, None, Some('M')),
                        EntryStatus::NeedsUpdate(_) => stat_only += 1,
                        EntryStatus::IntentToAdd => set(&mut map, &p, Some('.'), Some('A')),
                    }
                }
                Iw::DirectoryContents { entry, .. } => {
                    if matches!(entry.status, gix::dir::entry::Status::Untracked) {
                        map.insert(entry.rela_path.to_str_lossy().into_owned(), "??".into());
                    }
                }
                Iw::Rewrite { dirwalk_entry, .. } => {
                    map.insert(dirwalk_entry.rela_path.to_str_lossy().into_owned(), "??".into());
                }
            },
        }
    }
    Ok((map, stat_only))
}

fn git_status(repo: &str) -> Result<Status> {
    let out = Command::new("git")
        .args(["-C", repo, "status", "--porcelain=v2", "-z", "--untracked-files=all", "--ignore-submodules=none"])
        .output()?;
    if !out.status.success() {
        bail!("git status failed: {}", String::from_utf8_lossy(&out.stderr));
    }
    let mut map = Status::new();
    let mut fields = out.stdout.split(|b| *b == 0).filter(|f| !f.is_empty());
    while let Some(rec) = fields.next() {
        let rec = rec.to_str_lossy();
        let kind = rec.split(' ').next().unwrap_or("");
        match kind {
            "1" => {
                let parts: Vec<&str> = rec.splitn(9, ' ').collect();
                map.insert(parts[8].to_string(), parts[1].to_string());
            }
            "2" => {
                let parts: Vec<&str> = rec.splitn(10, ' ').collect();
                map.insert(parts[9].to_string(), parts[1].to_string());
                fields.next(); // original path
            }
            "u" => {
                let parts: Vec<&str> = rec.splitn(11, ' ').collect();
                map.insert(parts[10].to_string(), "UU".into());
            }
            "?" => {
                map.insert(rec[2..].to_string(), "??".into());
            }
            _ => {}
        }
    }
    Ok(map)
}

fn median(mut v: Vec<f64>) -> f64 {
    v.sort_by(|a, b| a.partial_cmp(b).unwrap());
    v[v.len() / 2]
}

fn main() -> Result<()> {
    let a: Vec<String> = std::env::args().collect();
    let repo = a.get(1).expect("repo path");
    let runs: usize = a.get(2).and_then(|r| r.parse().ok()).unwrap_or(5);

    if std::env::var_os("GIX_ONLY").is_some() {
        let t = Instant::now();
        let (gx, stat_only) = gix_status(repo)?;
        println!("GIX_ONLY entries={} stat_only={stat_only} ms={:.0}", gx.len(), t.elapsed().as_secs_f64() * 1000.0);
        return Ok(());
    }
    let git = git_status(repo)?;
    let (gx, stat_only) = gix_status(repo)?;
    let mut diffs = 0;
    for path in git.keys().chain(gx.keys()).collect::<std::collections::BTreeSet<_>>() {
        let (g, x) = (git.get(path), gx.get(path));
        if g != x {
            diffs += 1;
            if diffs <= 20 {
                println!("DIFF {path}: git={:?} gix={:?}", g, x);
            }
        }
    }

    let mut tg = vec![];
    let mut tx = vec![];
    for _ in 0..runs {
        let t = Instant::now();
        git_status(repo)?;
        tg.push(t.elapsed().as_secs_f64() * 1000.0);
        let t = Instant::now();
        gix_status(repo)?;
        tx.push(t.elapsed().as_secs_f64() * 1000.0);
    }
    let files = Command::new("git").args(["-C", repo, "ls-files"]).output()?.stdout.lines().count();
    println!(
        "RESULT {repo} {} entries={} tracked_files={files} diffs={diffs} gix_stat_only={stat_only} git_ms={:.0} gix_ms={:.0}",
        if diffs == 0 { "MATCH" } else { "MISMATCH" },
        git.len(),
        median(tg),
        median(tx)
    );
    Ok(())
}
