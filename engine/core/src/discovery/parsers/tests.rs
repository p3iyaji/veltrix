use std::path::Path;

use serde_json::json;

use super::*;
use crate::discovery::detectors::{DETECTOR_TIME, Detector, run};
use crate::discovery::index::{Limits, index};
use crate::test_support::TempDir;

fn versions(l: &Lock) -> Vec<(&str, &str)> {
    l.direct
        .iter()
        .map(|(k, r)| (k.as_str(), r.version.as_str()))
        .collect()
}

const COMPOSER_LOCK: &str = r#"{
    "_readme": ["This file locks the dependencies"],
    "content-hash": "abc",
    "packages": [
        {
            "name": "laravel/framework",
            "version": "v12.3.0",
            "require": { "php": "^8.2", "ext-mbstring": "*", "symfony/console": "^7.2" },
            "autoload": { "psr-4": { "Illuminate\\": "src/Illuminate/" } }
        },
        { "name": "symfony/console", "version": "v7.2.1", "require": { "ext-ctype": "*" } }
    ],
    "packages-dev": [
        { "name": "phpunit/phpunit", "version": "11.5.0" }
    ],
    "platform": { "php": "^8.2", "ext-intl": "*" },
    "platform-overrides": { "php": "8.2.0" }
}"#;

const COMPOSER_JSON: &str = r#"{
    "require": { "php": "^8.2", "ext-intl": "*", "Laravel/Framework": "^12.0" },
    "require-dev": { "phpunit/phpunit": "^11.0" }
}"#;

#[test]
fn composer_lock_gives_direct_dependencies_platform_and_extensions() {
    let c = composer::parse(COMPOSER_LOCK.as_bytes(), Some(COMPOSER_JSON.as_bytes())).unwrap();
    assert_eq!(
        versions(&c.lock),
        [
            ("laravel/framework", "12.3.0"),
            ("phpunit/phpunit", "11.5.0")
        ]
    );
    assert_eq!(
        c.lock.direct["phpunit/phpunit"].pointer.as_deref(),
        Some("/packages-dev/0/version")
    );
    assert_eq!(c.platform["php"], "^8.2");
    assert_eq!(c.platform_overrides["php"], "8.2.0");
    assert_eq!(
        c.extensions.iter().map(String::as_str).collect::<Vec<_>>(),
        ["ctype", "intl", "mbstring"]
    );
    // An empty platform is written as []; no manifest means no direct dependencies.
    let bare = composer::parse(br#"{"packages":[],"platform":[]}"#, None).unwrap();
    assert!(bare.lock.direct.is_empty() && bare.platform.is_empty());
    assert!(composer::parse(b"{", None).is_err());
}

#[test]
fn npm_lock_reads_the_root_and_top_level_installs_only() {
    let lock = br#"{
      "name": "shop", "lockfileVersion": 3, "requires": true,
      "packages": {
        "": { "name": "shop", "dependencies": { "next": "^15.0.0", "react": "^19.0.0" }, "devDependencies": { "typescript": "^5.6.0" } },
        "node_modules/next": { "version": "15.0.3", "resolved": "https://registry.example.com/next.tgz", "dependencies": { "scheduler": "^0.25" } },
        "node_modules/react": { "version": "19.0.0" },
        "node_modules/typescript": { "version": "5.6.3", "dev": true },
        "node_modules/scheduler": { "version": "0.25.0" },
        "node_modules/legacy/node_modules/react": { "version": "16.14.0" },
        "node_modules/@scope/ui": { "version": "1.0.0" }
      }
    }"#;
    let l = npm::parse(lock, None).unwrap();
    assert_eq!(
        versions(&l),
        [
            ("next", "15.0.3"),
            ("react", "19.0.0"),
            ("typescript", "5.6.3")
        ]
    );
    assert_eq!(
        l.direct["next"].pointer.as_deref(),
        Some("/packages/node_modules~1next/version")
    );
    let v1 = npm::parse(br#"{"lockfileVersion": 1, "dependencies": {}}"#, None).unwrap_err();
    assert!(v1.contains("lockfile version 1 isn't supported"), "{v1}");
}

#[test]
fn pnpm_lock_reads_the_root_importer_for_v9_and_single_projects_for_v6() {
    let v9 = "lockfileVersion: '9.0'\n\nimporters:\n\n  .:\n    dependencies:\n      next:\n        specifier: ^15.0.0\n        version: 15.0.3(react@19.0.0)\n      ui:\n        specifier: workspace:*\n        version: link:packages/ui\n    devDependencies:\n      typescript:\n        specifier: ^5.6.0\n        version: 5.6.3\n\n  packages/ui:\n    dependencies:\n      react:\n        specifier: ^18.0.0\n        version: 18.3.1\n\npackages:\n\n  next@15.0.3:\n    resolution: {integrity: sha512-x}\n";
    let l = pnpm::parse(v9.as_bytes(), None).unwrap();
    assert_eq!(versions(&l), [("next", "15.0.3"), ("typescript", "5.6.3")]);
    assert_eq!(l.direct["next"].line, Some(9));
    let v6 = "lockfileVersion: '6.0'\n\ndependencies:\n  vite:\n    specifier: ^6.0.0\n    version: 6.0.1\n";
    assert_eq!(
        versions(&pnpm::parse(v6.as_bytes(), None).unwrap()),
        [("vite", "6.0.1")]
    );
    assert!(
        pnpm::parse(b"lockfileVersion: 5.4\n", None)
            .unwrap_err()
            .contains("5.4 isn't supported")
    );
    assert!(pnpm::parse(b"dependencies: {}\n", None).is_err());
}

#[test]
fn a_large_pnpm_lock_keeps_only_the_root_project() {
    let mut text = String::from(
        "lockfileVersion: '9.0'\nimporters:\n  .:\n    dependencies:\n      vite:\n        specifier: ^6.0.0\n        version: 6.0.1\npackages:\n",
    );
    for i in 0..20_000 {
        text.push_str(&format!("  pkg-{i}@1.0.{i}:\n    resolution: {{integrity: sha512-{i}}}\n    engines: {{node: '>=18'}}\n"));
    }
    let doc =
        crate::discovery::yaml::parse_kept(&text, &|p| p.starts_with("/importers/./")).unwrap();
    assert!(
        doc.value.get("packages").is_none(),
        "the packages section isn't kept"
    );
    assert_eq!(
        doc.lines.len(),
        4,
        "lines only for what's kept: {:?}",
        doc.lines
    );
    assert_eq!(
        versions(&pnpm::parse(text.as_bytes(), None).unwrap()),
        [("vite", "6.0.1")]
    );
}

const PACKAGE_JSON: &str = r#"{ "dependencies": { "react": "^18.2.0", "@scope/ui": "workspace:*" }, "devDependencies": { "vite": "^6.0.0" } }"#;

#[test]
fn yarn_v1_matches_descriptors_line_by_line() {
    let lock = "# THIS IS AN AUTOGENERATED FILE.\n# yarn lockfile v1\n\n\n\"@babel/core@^7.0.0\":\n  version \"7.26.0\"\n\nreact@^18.0.0, react@^18.2.0:\n  version \"18.3.1\"\n  resolved \"https://registry.example.com/react.tgz\"\n  dependencies:\n    loose-envify \"^1.1.0\"\n\nvite@^6.0.0:\n  version \"6.0.1\"\n";
    let l = yarn::parse(lock.as_bytes(), Some(PACKAGE_JSON.as_bytes())).unwrap();
    assert_eq!(versions(&l), [("react", "18.3.1"), ("vite", "6.0.1")]);
    assert_eq!(l.direct["react"].line, Some(9));
}

#[test]
fn yarn_berry_is_read_as_yaml_with_protocols() {
    let lock = "# This file is generated by running \"yarn install\".\n\n__metadata:\n  version: 8\n  cacheKey: 10c0\n\n\"react@npm:^18.0.0, react@npm:^18.2.0\":\n  version: 18.3.1\n  resolution: \"react@npm:18.3.1\"\n  dependencies:\n    loose-envify: \"npm:^1.1.0\"\n  checksum: 10c0/abc\n  languageName: node\n  linkType: hard\n\n\"@scope/ui@workspace:*, @scope/ui@workspace:packages/ui\":\n  version: 0.0.0-use.local\n  resolution: \"@scope/ui@workspace:packages/ui\"\n\n\"vite@npm:^6.0.0\":\n  version: 6.0.1\n";
    let l = yarn::parse(lock.as_bytes(), Some(PACKAGE_JSON.as_bytes())).unwrap();
    assert_eq!(
        versions(&l),
        [
            ("@scope/ui", "0.0.0-use.local"),
            ("react", "18.3.1"),
            ("vite", "6.0.1")
        ]
    );
    assert_eq!(l.direct["react"].line, Some(8));
}

#[test]
fn compose_services_with_builds_ports_and_merge_keys() {
    let text = "x-app: &app\n  build:\n    context: .\n    dockerfile: docker/php.Dockerfile\n  depends_on:\n    db:\n      condition: service_healthy\nservices:\n  web:\n    <<: *app\n    ports:\n      - \"8080:80\"\n      - target: 443\n        published: 8443\n  worker:\n    <<: *app\n  db:\n    image: mysql:8.4\n    ports: [3306]\n";
    let s = compose::parse(text.as_bytes()).unwrap();
    let web = s.iter().find(|s| s.name == "web").unwrap();
    assert_eq!(web.build_context.as_deref(), Some("."));
    assert_eq!(web.dockerfile.as_deref(), Some("docker/php.Dockerfile"));
    assert_eq!(web.ports, ["8080:80", "8443:443"]);
    assert_eq!(web.depends_on, ["db"]);
    assert_eq!(web.line, Some(9));
    let db = s.iter().find(|s| s.name == "db").unwrap();
    assert_eq!(
        (db.image.as_deref(), db.ports.clone()),
        (Some("mysql:8.4"), vec!["3306".to_owned()])
    );
    assert!(compose::parse(b"version: '3'\n").unwrap().is_empty());
    assert!(compose::parse(b"services: [").is_err());
}

#[test]
fn dockerfiles_give_stages_ports_and_commands() {
    let text = "# syntax=docker/dockerfile:1\n# a comment\nFROM --platform=$BUILDPLATFORM node:22 AS assets\nRUN npm ci && \\\n    npm run build\n\nFROM php:8.4-fpm\nRUN <<EOF\napt-get update\nFROM not-a-stage\nEOF\nEXPOSE 8080 9000/tcp\nENTRYPOINT docker-php-entrypoint\nCMD [\"php\", \"artisan\", \"serve\", \"--host=0.0.0.0\"]\n";
    let stages = dockerfile::parse(text.as_bytes());
    assert_eq!(stages.len(), 2);
    assert_eq!(
        (
            stages[0].image.as_str(),
            stages[0].name.as_deref(),
            stages[0].platform.as_deref()
        ),
        ("node:22", Some("assets"), Some("$BUILDPLATFORM"))
    );
    let last = &stages[1];
    assert_eq!((last.image.as_str(), last.line), ("php:8.4-fpm", 7));
    assert_eq!(
        last.expose,
        [("8080".to_owned(), 12), ("9000/tcp".to_owned(), 12)]
    );
    let cmd = last.cmd.as_ref().unwrap();
    assert!(cmd.exec);
    assert_eq!(cmd.args, ["php", "artisan", "serve", "--host=0.0.0.0"]);
    let ep = last.entrypoint.as_ref().unwrap();
    assert_eq!(
        (ep.exec, ep.args.clone()),
        (false, vec!["docker-php-entrypoint".to_owned()])
    );
    // A different escape character.
    let win = "# escape=`\nFROM mcr.microsoft.com/windows `\n  AS base\n";
    assert_eq!(
        dockerfile::parse(win.as_bytes())[0].name.as_deref(),
        Some("base")
    );
    assert!(dockerfile::parse(b"").is_empty());
}

fn write(root: &Path, path: &str, text: &str) {
    let p = root.join(path);
    std::fs::create_dir_all(p.parent().unwrap()).unwrap();
    std::fs::write(p, text).unwrap();
}

#[test]
fn lock_matchers_get_versions_and_lines_from_the_parsers() {
    let t = TempDir::new("parsers-detect");
    let r = t.path().join("p");
    write(&r, "composer.lock", COMPOSER_LOCK);
    write(&r, "composer.json", COMPOSER_JSON);
    write(&r, "package-lock.json", "{\"lockfileVersion\": 1}");
    let i = index(&r, &r, &Limits::default()).unwrap();
    let d = Detector::parse(
        &json!({
            "id": "test.locks", "version": "1.0.0", "pack": "test",
            "facts": [
                { "fact": "framework.version_locked", "confidence": "high",
                  "from": { "lock": { "parser": "composer_lock", "package": "laravel/framework" } } },
                { "fact": "console.version_locked", "confidence": "high",
                  "from": { "lock": { "parser": "composer_lock", "package": "symfony/console" } } },
                { "fact": "vite.version_locked", "confidence": "high",
                  "from": { "lock": { "parser": "npm_lock", "package": "vite" } } },
                { "fact": "next.version_locked", "confidence": "high",
                  "from": { "lock": { "parser": "pnpm_lock", "package": "next" } } }
            ]
        })
        .to_string(),
    )
    .unwrap();
    let found = run(&i, &[d], &Parsers::default(), DETECTOR_TIME);
    assert_eq!(
        found.facts.iter().map(|f| f.json()).collect::<Vec<_>>(),
        [json!({
            "fact": "framework.version_locked", "value": "12.3.0",
            "source": { "file": "composer.lock", "line": 7 },
            "detector": "test.locks@1.0.0", "confidence": "high"
        })]
    );
    // A transitive package isn't reported; a lock file that can't be read is noted; a project
    // without that lock file has nothing to say.
    assert_eq!(found.notes.len(), 1, "{:?}", found.notes);
    assert!(
        found.notes[0]
            .message
            .contains("`package-lock.json` couldn't be read: lockfile version 1")
    );
}
