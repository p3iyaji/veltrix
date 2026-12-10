use std::path::Path;

use super::*;
use crate::test_support::TempDir;

fn write(root: &Path, path: &str, text: &str) {
    let p = root.join(path);
    std::fs::create_dir_all(p.parent().unwrap()).unwrap();
    std::fs::write(p, text).unwrap();
}

fn paths(i: &Index) -> Vec<&str> {
    i.entries.iter().map(|e| e.path.as_str()).collect()
}

/// A Laravel-like repository with things discovery must and mustn't see.
fn repo(t: &TempDir) -> std::path::PathBuf {
    let r = t.path().join("repo");
    for (p, text) in [
        ("composer.json", "{}"),
        ("composer.lock", "{}"),
        ("package.json", "{}"),
        ("artisan", "#!/usr/bin/env php"),
        ("app/Models/User.php", "<?php"),
        ("config/app.php", "<?php"),
        ("bootstrap/app.php", "<?php"),
        ("resources/js/app.ts", ""),
        (".env.example", "APP_KEY="),
        (".env", "APP_KEY=base64:secret"),
        (".env.local", "X=1"),
        ("storage/logs/laravel.log", "log"),
        ("storage/framework/cache/x", "cache"),
        ("bootstrap/cache/services.php", "<?php"),
        ("vendor/laravel/framework/composer.json", "{}"),
        ("node_modules/vite/package.json", "{}"),
        ("packages/ui/node_modules/x/package.json", "{}"),
        (".yarn/cache/x.zip", "z"),
        (".git/HEAD", "ref: refs/heads/main"),
        ("Dockerfile", "FROM php"),
        (".github/workflows/ci.yml", "on: push"),
        ("deploy.php", "<?php"),
        ("README.md", "# App"),
        (
            ".gitignore",
            "/storage/logs/\n*.log\n!keep.log\n.env\n.env.local\n/secret/\n",
        ),
        ("keep.log", "kept"),
        ("debug.log", "ignored"),
        ("secret/notes.txt", "x"),
        ("docs/.gitignore", "draft-*.md\n"),
        ("docs/draft-1.md", "x"),
        ("docs/final.md", "x"),
    ] {
        write(&r, p, text);
    }
    r
}

#[test]
fn skipped_folders_and_ignored_files_are_left_out() {
    let t = TempDir::new("index-skip");
    let r = repo(&t);
    let i = index(&r, &r, &Limits::default()).unwrap();
    assert_eq!(
        paths(&i),
        [
            ".env",
            ".env.example",
            ".github/workflows/ci.yml",
            ".gitignore",
            "Dockerfile",
            "README.md",
            "app/Models/User.php",
            "artisan",
            "bootstrap/app.php",
            "composer.json",
            "composer.lock",
            "config/app.php",
            "deploy.php",
            "docs/.gitignore",
            "docs/final.md",
            "keep.log",
            "package.json",
            "resources/js/app.ts",
        ]
    );
    // `.env` is ignored but allow-listed (§5.2); `.env.local` is ignored and not.
    assert!(i.get(".env").unwrap().allow_listed);
    assert!(!i.get(".env.example").unwrap().allow_listed);
    assert!(i.partial.is_none());
}

#[test]
fn the_repository_exclude_file_and_parent_rules_apply_to_a_subfolder_project() {
    let t = TempDir::new("index-mono");
    let r = t.path().join("mono");
    write(&r, ".gitignore", "apps/web/generated/\n");
    write(&r, ".git/info/exclude", "*.local.json\n");
    write(&r, "apps/web/package.json", "{}");
    write(&r, "apps/web/generated/types.ts", "");
    write(&r, "apps/web/settings.local.json", "{}");
    write(&r, "apps/web/src/main.ts", "");
    write(&r, "apps/api/package.json", "{}");
    let i = index(&r, &r.join("apps/web"), &Limits::default()).unwrap();
    // Paths are from the project folder; the other app isn't in it.
    assert_eq!(paths(&i), ["package.json", "src/main.ts"]);
}

#[test]
fn files_are_classified_by_name_and_place() {
    for (path, c) in [
        ("composer.json", Category::Manifest),
        ("package.json", Category::Manifest),
        (".nvmrc", Category::Manifest),
        ("pnpm-lock.yaml", Category::Lock),
        ("yarn.lock", Category::Lock),
        ("composer.lock", Category::Lock),
        ("next.config.mjs", Category::FrameworkConfig),
        ("vite.config.ts", Category::FrameworkConfig),
        ("config/database.php", Category::FrameworkConfig),
        ("bootstrap/app.php", Category::FrameworkConfig),
        ("artisan", Category::FrameworkConfig),
        ("phpunit.xml", Category::FrameworkConfig),
        (".env.example", Category::EnvExample),
        (".env.production.example", Category::EnvExample),
        (".env", Category::EnvLocal),
        (".env.production", Category::EnvLocal),
        ("Dockerfile", Category::Docker),
        ("docker/php.Dockerfile", Category::Docker),
        ("Dockerfile.prod", Category::Docker),
        ("compose.override.yaml", Category::Docker),
        ("docker-compose.yml", Category::Docker),
        (".github/workflows/deploy.yaml", Category::Ci),
        (".gitlab-ci.yml", Category::Ci),
        (".circleci/config.yml", Category::Ci),
        ("Envoy.blade.php", Category::DeployScript),
        ("Procfile", Category::DeployScript),
        ("app/Http/Kernel.php", Category::Source),
        ("src/App.vue", Category::Source),
        ("src/index.tsx", Category::Source),
        ("README.md", Category::Other),
        ("config/app.yaml", Category::Other),
    ] {
        assert_eq!(classify(path), c, "{path}");
    }
}

#[test]
fn large_files_are_indexed_but_not_read() {
    let t = TempDir::new("index-large");
    let r = t.path().join("r");
    write(&r, "big.json", &"x".repeat(2000));
    write(&r, "small.json", "{}");
    write(&r, "package-lock.json", &"x".repeat(3000));
    let limits = Limits {
        max_file: 1000,
        max_lock: 5000,
        ..Limits::default()
    };
    let i = index(&r, &r, &limits).unwrap();
    assert!(i.get("big.json").unwrap().too_large);
    assert_eq!(i.read("big.json"), None);
    assert_eq!(i.read("small.json").as_deref(), Some(&b"{}"[..]));
    // Lock files have their own, larger limit.
    assert!(!i.get("package-lock.json").unwrap().too_large);
    assert_eq!(i.read("package-lock.json").unwrap().len(), 3000);
    // Grown past the limit after indexing: refused.
    write(&r, "small.json", &"y".repeat(1001));
    assert_eq!(i.read("small.json"), None);
    // Only indexed files can be read.
    assert_eq!(i.read("../outside"), None);
    assert_eq!(i.read("missing.json"), None);
}

#[test]
fn too_many_files_or_too_long_gives_a_partial_index() {
    let t = TempDir::new("index-limits");
    let r = t.path().join("r");
    for n in 0..10 {
        write(&r, &format!("f{n}.txt"), "x");
    }
    let i = index(
        &r,
        &r,
        &Limits {
            max_files: 4,
            ..Limits::default()
        },
    )
    .unwrap();
    assert_eq!(i.entries.len(), 4);
    assert_eq!(i.partial, Some(Partial::TooManyFiles));
    let i = index(
        &r,
        &r,
        &Limits {
            deadline: Some(Instant::now()),
            ..Limits::default()
        },
    )
    .unwrap();
    assert_eq!(i.partial, Some(Partial::TimedOut));
    assert_eq!(i.summary()["partial"], "timed_out");
}

#[cfg(unix)]
#[test]
fn links_outside_are_not_followed_and_links_inside_are_followed_once() {
    use std::os::unix::fs::symlink;
    let t = TempDir::new("index-links");
    let r = t.path().join("r");
    let outside = t.path().join("outside");
    write(&outside, "secrets.json", "{}");
    write(&r, "src/main.ts", "");
    write(&r, "shared/lib.ts", "");
    symlink(&outside, r.join("out-dir")).unwrap();
    symlink(outside.join("secrets.json"), r.join("out-file.json")).unwrap();
    symlink(r.join("nowhere"), r.join("dangling")).unwrap();
    // Inside: a file and a directory, and a loop back to the top.
    symlink(r.join("src/main.ts"), r.join("main-link.ts")).unwrap();
    symlink(r.join("shared"), r.join("src/shared-link")).unwrap();
    symlink(&r, r.join("src/loop")).unwrap();
    let i = index(&r, &r, &Limits::default()).unwrap();
    assert_eq!(i.links_outside, ["dangling", "out-dir", "out-file.json"]);
    // `shared` is walked once (as `shared/`), so not again through `src/shared-link`; the
    // loop leads to a folder already walked.
    assert_eq!(paths(&i), ["main-link.ts", "shared/lib.ts", "src/main.ts"]);
    assert_eq!(i.read("main-link.ts").as_deref(), Some(&b""[..]));
}

#[test]
fn the_summary_lists_what_was_found() {
    let t = TempDir::new("index-summary");
    let r = repo(&t);
    let i = index(&r, &r, &Limits::default()).unwrap();
    let s = i.summary();
    assert_eq!(s["files"], 18);
    assert_eq!(s["manifests"], json!(["composer.json", "package.json"]));
    assert_eq!(s["lock_files"], json!(["composer.lock"]));
    assert_eq!(s["categories"]["env_example"], 1);
    assert_eq!(s["categories"]["env_local"], 1);
    assert_eq!(s["languages"], json!({ "php": 4, "typescript": 1 }));
    assert_eq!(s["partial"], Value::Null);
    // The same files give the same index.
    let again = index(&r, &r, &Limits::default()).unwrap();
    assert_eq!(paths(&again), paths(&i));
    assert_eq!(again.summary(), s);
}
