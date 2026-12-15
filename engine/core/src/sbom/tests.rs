use super::*;
use crate::test_support::TempDir;

const COMPOSER: &str = r#"{
  "packages": [
    { "name": "laravel/framework", "version": "v12.30.1" },
    { "name": "monolog/monolog", "version": "3.9.0" }
  ],
  "packages-dev": [ { "name": "phpunit/phpunit", "version": "11.5.27" } ]
}"#;

const NPM: &str = r#"{
  "lockfileVersion": 3,
  "packages": {
    "": { "name": "app", "version": "1.0.0" },
    "node_modules/axios": { "version": "1.8.4" },
    "node_modules/@vue/shared": { "version": "3.5.13" },
    "node_modules/axios/node_modules/form-data": { "version": "4.0.2" },
    "node_modules/vite": { "version": "7.0.4", "dev": true },
    "node_modules/local-lib": { "resolved": "packages/lib", "link": true }
  }
}"#;

const PNPM: &str = "lockfileVersion: '9.0'\n\nimporters:\n  .:\n    dependencies:\n      vue:\n        specifier: ^3.5.0\n        version: 3.5.13\n\npackages:\n\n  vue@3.5.13:\n    resolution: {integrity: sha512-x}\n\n  '@vue/shared@3.5.13':\n    resolution: {integrity: sha512-y}\n\n  postcss@8.5.3(supports-color@9.4.0):\n    resolution: {integrity: sha512-z}\n";

const PNPM_V6: &str = "lockfileVersion: '6.0'\n\npackages:\n\n  /left-pad@1.3.0:\n    resolution: {integrity: sha512-x}\n    dev: false\n";

const YARN: &str = "# yarn lockfile v1\n\n\nleft-pad@^1.3.0:\n  version \"1.3.0\"\n  resolved \"https://example.com/left-pad-1.3.0.tgz\"\n\n\"@babel/core@^7.0.0\", \"@babel/core@^7.1.0\":\n  version \"7.26.0\"\n  dependencies:\n    debug \"^4.1.0\"\n";

const YARN_BERRY: &str = "__metadata:\n  version: 8\n  cacheKey: 10c0\n\n\"app@workspace:.\":\n  version: 0.0.0-use.local\n  resolution: \"app@workspace:.\"\n\n\"fastify@npm:^5.2.0\":\n  version: 5.2.1\n  resolution: \"fastify@npm:5.2.1\"\n\n\"@fastify/cors@npm:^10.0.0, @fastify/cors@npm:^10.0.1\":\n  version: 10.0.2\n  resolution: \"@fastify/cors@npm:10.0.2\"\n";

fn names(p: &[Package]) -> Vec<(String, String)> {
    let mut v: Vec<_> = p
        .iter()
        .map(|p| (p.name.clone(), p.version.clone()))
        .collect();
    v.sort();
    v
}

fn pairs(list: &[(&str, &str)]) -> Vec<(String, String)> {
    list.iter()
        .map(|(n, v)| ((*n).to_owned(), (*v).to_owned()))
        .collect()
}

#[test]
fn every_lock_file_is_listed_without_development_packages_where_it_says() {
    assert_eq!(
        names(&packages("composer.lock", COMPOSER.as_bytes()).unwrap()),
        pairs(&[
            ("laravel/framework", "12.30.1"),
            ("monolog/monolog", "3.9.0")
        ])
    );
    assert_eq!(
        names(&packages("package-lock.json", NPM.as_bytes()).unwrap()),
        pairs(&[
            ("@vue/shared", "3.5.13"),
            ("axios", "1.8.4"),
            ("form-data", "4.0.2")
        ])
    );
    assert_eq!(
        names(&packages("pnpm-lock.yaml", PNPM.as_bytes()).unwrap()),
        pairs(&[
            ("@vue/shared", "3.5.13"),
            ("postcss", "8.5.3"),
            ("vue", "3.5.13")
        ])
    );
    assert_eq!(
        names(&packages("pnpm-lock.yaml", PNPM_V6.as_bytes()).unwrap()),
        pairs(&[("left-pad", "1.3.0")])
    );
    assert_eq!(
        names(&packages("yarn.lock", YARN.as_bytes()).unwrap()),
        pairs(&[("@babel/core", "7.26.0"), ("left-pad", "1.3.0")])
    );
    assert_eq!(
        names(&packages("yarn.lock", YARN_BERRY.as_bytes()).unwrap()),
        pairs(&[("@fastify/cors", "10.0.2"), ("fastify", "5.2.1")]),
        "the workspace itself isn't a dependency"
    );
    assert!(packages("composer.lock", b"not json").is_err());
    assert!(
        packages(
            "package-lock.json",
            br#"{"lockfileVersion": 1, "dependencies": {}}"#
        )
        .is_err()
    );
    assert!(packages("Gemfile.lock", b"").is_err());
}

#[test]
fn package_urls() {
    let p = |e, n: &str, v: &str| Package {
        ecosystem: e,
        name: n.into(),
        version: v.into(),
    };
    assert_eq!(
        p("composer", "laravel/framework", "12.30.1").purl(),
        "pkg:composer/laravel/framework@12.30.1"
    );
    assert_eq!(p("npm", "axios", "1.8.4").purl(), "pkg:npm/axios@1.8.4");
    assert_eq!(
        p("npm", "@vue/shared", "3.5.13").purl(),
        "pkg:npm/%40vue/shared@3.5.13"
    );
    let d = "sha256:1111111111111111111111111111111111111111111111111111111111111111";
    assert_eq!(
        image_purl(&format!("docker.io/library/php:8.4-cli@{d}")),
        Some((
            "docker.io/library/php".to_owned(),
            format!(
                "pkg:oci/php@{}?repository_url=docker.io/library/php",
                d.replace(':', "%3A")
            )
        ))
    );
    assert_eq!(image_purl("php:8.4"), None, "unpinned images aren't listed");
}

fn inputs<'a>(locks: &'a [(String, Vec<u8>)], images: &'a [Image]) -> Inputs<'a> {
    Inputs {
        app: "shop",
        version: "20261215-120000-ab12cd3",
        image_id: "sha256:2222222222222222222222222222222222222222222222222222222222222222",
        platform: "linux/amd64",
        lock_files: locks,
        images,
        timestamp: "2026-12-15T12:00:00.000Z",
    }
}

#[test]
fn the_document_is_cyclonedx_with_its_coverage_stated() {
    let locks = vec![
        ("composer.lock".to_owned(), COMPOSER.as_bytes().to_vec()),
        ("package-lock.json".to_owned(), NPM.as_bytes().to_vec()),
        ("yarn.lock".to_owned(), b"\xff\xfe".to_vec()),
    ];
    let images = vec![Image {
        id: "catalogue:frankenphp-1-php8.4".into(),
        reference: "docker.io/dunglas/frankenphp:1-php8.4-bookworm@sha256:3333333333333333333333333333333333333333333333333333333333333333".into(),
    }];
    let (doc, problems) = generate(&inputs(&locks, &images));
    assert_eq!(problems.len(), 1, "{problems:?}");
    assert!(problems[0].starts_with("yarn.lock"));
    assert_eq!(
        (doc["bomFormat"].as_str(), doc["specVersion"].as_str()),
        (Some("CycloneDX"), Some("1.5"))
    );
    assert!(
        doc["serialNumber"]
            .as_str()
            .unwrap()
            .starts_with("urn:uuid:")
    );
    let m = &doc["metadata"];
    assert_eq!(m["component"]["name"], "shop");
    assert_eq!(m["component"]["version"], "20261215-120000-ab12cd3");
    assert_eq!(
        m["component"]["hashes"][0]["content"]
            .as_str()
            .unwrap()
            .len(),
        64
    );
    assert_eq!(m["properties"][0]["value"], COVERAGE);
    let comps = doc["components"].as_array().unwrap();
    assert_eq!(comps[0]["type"], "container");
    assert_eq!(
        comps[0]["properties"][0]["value"],
        "catalogue:frankenphp-1-php8.4"
    );
    let libs: Vec<&str> = comps[1..]
        .iter()
        .map(|c| c["purl"].as_str().unwrap())
        .collect();
    assert_eq!(libs.len(), 5);
    assert!(libs.contains(&"pkg:composer/laravel/framework@12.30.1"));
    assert!(
        !libs
            .iter()
            .any(|p| p.contains("phpunit") || p.contains("vite")),
        "{libs:?}"
    );

    // The same build gives the same serial number.
    let (again, _) = generate(&inputs(&locks, &images));
    assert_eq!(again["serialNumber"], doc["serialNumber"]);
}

#[tokio::test]
async fn it_is_stored_once_as_an_sbom_artefact() {
    let t = TempDir::new("sbom-store");
    let db = crate::db::Database::open(t.path()).unwrap();
    let store = crate::artefacts::Store::open(t.path()).unwrap();
    let locks = vec![("composer.lock".to_owned(), COMPOSER.as_bytes().to_vec())];
    let (doc, _) = generate(&inputs(&locks, &[]));
    let a = super::store(&store, &db, &doc).await.unwrap();
    let b = super::store(&store, &db, &doc).await.unwrap();
    assert_eq!(a, b, "the same document is one artefact");
    let (kind, digest): (String, String) = db
        .read(move |c| {
            c.query_row(
                "SELECT kind, digest FROM artifacts WHERE id = ?1",
                [a.as_slice()],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
        })
        .await
        .unwrap();
    assert_eq!(kind, "sbom");
    let path = store.path(&digest).unwrap();
    let back: Value = serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();
    assert_eq!(back, doc);
}

/// The golden fixtures' lock files all read.
#[test]
fn the_golden_fixtures_lock_files_read() {
    let fixtures = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../fixtures");
    let mut composer = 0;
    for e in std::fs::read_dir(&fixtures).unwrap() {
        let p = e.unwrap().path();
        for (file, bytes) in lock_files(&p) {
            if bytes.iter().all(u8::is_ascii_whitespace) {
                continue;
            }
            let got = packages(&file, &bytes).unwrap_or_else(|e| panic!("{}: {e}", p.display()));
            if file == "composer.lock" {
                assert!(!got.is_empty(), "{}", p.display());
                composer += 1;
            }
        }
    }
    assert!(composer >= 4, "{composer} composer.lock files");
}
