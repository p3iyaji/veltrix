use std::sync::Mutex;

use secrecy::ExposeSecret;
use zeroize::Zeroizing;

use super::*;
use crate::test_support::TempDir;
use crate::vault::KeyStore;

const PROJECT: [u8; 16] = [3; 16];
const OTHER: [u8; 16] = [4; 16];
const OP: [u8; 16] = [9; 16];

#[derive(Debug, Default)]
struct MemoryKeys(Mutex<Option<Vec<u8>>>);

impl KeyStore for MemoryKeys {
    fn load(&self) -> Result<Option<Zeroizing<Vec<u8>>>, String> {
        Ok(self.0.lock().unwrap().clone().map(Zeroizing::new))
    }
    fn store(&self, key: &[u8]) -> Result<(), String> {
        *self.0.lock().unwrap() = Some(key.to_vec());
        Ok(())
    }
}

async fn setup(t: &TempDir) -> (Database, Vault) {
    let db = Database::open(t.path()).unwrap();
    db.write(|tx| {
        tx.execute_batch(
            "INSERT INTO workspaces VALUES (X'01010101010101010101010101010101', 'W', 't', NULL);
             INSERT INTO repositories (id, path, created_at)
               VALUES (X'02020202020202020202020202020202', '/r', 't');
             INSERT INTO repositories (id, path, created_at)
               VALUES (X'05050505050505050505050505050505', '/o', 't');
             INSERT INTO projects (id, workspace_id, repository_id, name, slug, created_at)
               VALUES (X'03030303030303030303030303030303', X'01010101010101010101010101010101',
                       X'02020202020202020202020202020202', 'App', 'app', 't');
             INSERT INTO projects (id, workspace_id, repository_id, name, slug, created_at)
               VALUES (X'04040404040404040404040404040404', X'01010101010101010101010101010101',
                       X'05050505050505050505050505050505', 'Other', 'other', 't');",
        )
    })
    .await
    .unwrap();
    let vault = Vault::open(t.path(), &MemoryKeys::default()).unwrap();
    (db, vault)
}

/// Sets `name` in `scope` the way the editor (E27) will: the vault row, then `secret_refs`.
async fn set(
    db: &Database,
    vault: &Vault,
    project: [u8; 16],
    scope: &Scope,
    id: [u8; 16],
    name: &str,
    value: &str,
) -> u32 {
    let version = vault
        .put(
            id,
            &vault_scope(&project, scope),
            &SecretString::from(value.to_owned()),
            OP,
        )
        .unwrap();
    let (kind, scope_name, name) = (scope.kind(), scope.name().to_owned(), name.to_owned());
    db.write(move |tx| {
        tx.execute(
            "INSERT INTO secret_refs (id, project_id, scope_kind, scope_name, name,
               current_version, created_at, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, 't', 't')
             ON CONFLICT (id) DO UPDATE SET current_version = excluded.current_version",
            rusqlite::params![
                id.as_slice(),
                project.as_slice(),
                kind,
                scope_name,
                name,
                version
            ],
        )
    })
    .await
    .unwrap();
    version
}

fn names(r: &[Released]) -> Vec<(&str, &str, bool)> {
    r.iter()
        .map(|s| (s.name.as_str(), s.value.expose_secret(), s.as_file))
        .collect()
}

#[test]
fn scopes_bind_the_project_and_environment() {
    let p = uuid_string(&PROJECT);
    assert_eq!(
        vault_scope(&PROJECT, &Scope::Pipeline),
        format!("project:{p}/pipeline")
    );
    assert_eq!(
        vault_scope(&PROJECT, &Scope::Environment("production".into())),
        format!("project:{p}/environment:production")
    );
    assert_ne!(
        vault_scope(&PROJECT, &Scope::Pipeline),
        vault_scope(&OTHER, &Scope::Pipeline)
    );
}

#[test]
fn a_stage_declares_names_or_objects() {
    let d = declared(&json!([
        "TEST_API_KEY",
        { "name": "KEY_FILE", "as": "file" },
        { "name": "TOKEN", "as": "env" },
        "TEST_API_KEY",
        "lower",
        { "as": "file" },
        7
    ]));
    assert_eq!(
        d,
        [
            Declared {
                name: "TEST_API_KEY".into(),
                as_file: false
            },
            Declared {
                name: "KEY_FILE".into(),
                as_file: true
            },
            Declared {
                name: "TOKEN".into(),
                as_file: false
            },
        ]
    );
    assert!(declared(&Value::Null).is_empty());
    for ok in ["A", "_X", "APP_KEY_2"] {
        assert!(valid_name(ok), "{ok}");
    }
    for bad in ["", "a", "2A", "A-B", "A B", "A\n"] {
        assert!(!valid_name(bad), "{bad:?}");
    }
}

#[tokio::test]
async fn only_declared_secrets_are_released_after_masking() {
    let t = TempDir::new("secrets-release");
    let (db, vault) = setup(&t).await;
    set(
        &db,
        &vault,
        PROJECT,
        &Scope::Pipeline,
        [0x11; 16],
        "TEST_API_KEY",
        "test-value-one",
    )
    .await;
    set(
        &db,
        &vault,
        PROJECT,
        &Scope::Pipeline,
        [0x12; 16],
        "OTHER_KEY",
        "not-declared-value",
    )
    .await;
    set(
        &db,
        &vault,
        PROJECT,
        &Scope::Pipeline,
        [0x13; 16],
        "CERT",
        "file-value-three",
    )
    .await;
    // Rotated: the current version is released.
    set(
        &db,
        &vault,
        PROJECT,
        &Scope::Pipeline,
        [0x11; 16],
        "TEST_API_KEY",
        "test-value-two",
    )
    .await;

    let protected = Mutex::new(Vec::<String>::new());
    let protect = |n: &str, _: &SecretString| {
        protected.lock().unwrap().push(n.to_owned());
        true
    };
    let d = declared(&json!(["TEST_API_KEY", { "name": "CERT", "as": "file" }]));
    let r = release(&db, &vault, &PROJECT, &Scope::Pipeline, &d, &protect)
        .await
        .unwrap();
    assert_eq!(
        names(&r),
        [
            ("TEST_API_KEY", "test-value-two", false),
            ("CERT", "file-value-three", true)
        ]
    );
    assert_eq!(r[0].version, 2);
    assert_eq!(*protected.lock().unwrap(), ["TEST_API_KEY", "CERT"]);

    // secret.list (E21-05): names, versions and times, never a value; none in other scopes.
    let listed = list(&db, PROJECT, &Scope::Pipeline).await.unwrap();
    let summary: Vec<(String, i64)> = listed
        .iter()
        .map(|s| {
            (
                s["name"].as_str().unwrap().to_owned(),
                s["version"].as_i64().unwrap(),
            )
        })
        .collect();
    assert_eq!(
        summary,
        [
            ("CERT".to_owned(), 1),
            ("OTHER_KEY".into(), 1),
            ("TEST_API_KEY".into(), 2)
        ]
    );
    let text = serde_json::to_string(&listed).unwrap();
    for value in ["test-value", "not-declared-value", "file-value-three"] {
        assert!(!text.contains(value), "{value} listed");
    }
    assert!(
        list(&db, PROJECT, &Scope::Environment("staging".into()))
            .await
            .unwrap()
            .is_empty()
    );
}

#[tokio::test]
async fn a_missing_secret_fails_before_anything_is_released() {
    let t = TempDir::new("secrets-missing");
    let (db, vault) = setup(&t).await;
    set(
        &db,
        &vault,
        PROJECT,
        &Scope::Pipeline,
        [0x21; 16],
        "PRESENT",
        "present-value",
    )
    .await;
    // In another project's pipeline, and in this project's production: neither counts.
    set(
        &db,
        &vault,
        OTHER,
        &Scope::Pipeline,
        [0x22; 16],
        "ELSEWHERE",
        "elsewhere-value",
    )
    .await;
    set(
        &db,
        &vault,
        PROJECT,
        &Scope::Environment("production".into()),
        [0x23; 16],
        "PROD_ONLY",
        "prod-value",
    )
    .await;
    // Metadata ahead of the vault (reconciliation's "missing value").
    set(
        &db,
        &vault,
        PROJECT,
        &Scope::Pipeline,
        [0x24; 16],
        "AHEAD",
        "ahead-value",
    )
    .await;
    db.write(|tx| {
        tx.execute(
            "UPDATE secret_refs SET current_version = 5 WHERE name = 'AHEAD'",
            [],
        )
    })
    .await
    .unwrap();

    let protected = Mutex::new(0usize);
    let protect = |_: &str, _: &SecretString| {
        *protected.lock().unwrap() += 1;
        true
    };
    let d = declared(&json!([
        "PRESENT",
        "NEVER_SET",
        "ELSEWHERE",
        "PROD_ONLY",
        "AHEAD"
    ]));
    let e = release(&db, &vault, &PROJECT, &Scope::Pipeline, &d, &protect)
        .await
        .unwrap_err();
    assert_eq!(e.data["code"], "VAULT_SECRET_MISSING");
    assert_eq!(
        e.data["details"]["secrets"],
        json!(["NEVER_SET", "ELSEWHERE", "PROD_ONLY", "AHEAD"])
    );
    for v in [
        "present-value",
        "elsewhere-value",
        "prod-value",
        "ahead-value",
    ] {
        assert!(!e.message.contains(v) && !e.data.to_string().contains(v));
    }
    assert_eq!(
        *protected.lock().unwrap(),
        0,
        "nothing released, nothing registered"
    );

    // The environment scope reads the environment's own.
    let d = declared(&json!(["PROD_ONLY"]));
    let r = release(
        &db,
        &vault,
        &PROJECT,
        &Scope::Environment("production".into()),
        &d,
        &protect,
    )
    .await
    .unwrap();
    assert_eq!(names(&r), [("PROD_ONLY", "prod-value", false)]);

    // A deleted secret is missing.
    db.write(|tx| {
        tx.execute(
            "UPDATE secret_refs SET deleted_at = 't' WHERE name = 'PRESENT'",
            [],
        )
    })
    .await
    .unwrap();
    let d = declared(&json!(["PRESENT"]));
    let e = release(&db, &vault, &PROJECT, &Scope::Pipeline, &d, &protect)
        .await
        .unwrap_err();
    assert_eq!(e.data["code"], "VAULT_SECRET_MISSING");
}

#[test]
fn build_secrets_carry_names_and_versions() {
    let b = build_secrets(vec![Released {
        name: "NPM_TOKEN".into(),
        version: 4,
        value: SecretString::from("npm-build-value".to_owned()),
        as_file: false,
    }]);
    assert_eq!(
        (b[0].name.as_str(), b[0].version.as_str()),
        ("NPM_TOKEN", "4")
    );
    assert_eq!(b[0].value.expose_secret(), "npm-build-value");
    assert_eq!(crate::runtime::build::secret_versions(&b), "NPM_TOKEN:4");
}

// ---- With a real runtime ---------------------------------------------------------------------

/// Env and file secrets reach the command through the tmpfs; neither appears in the container's
/// configuration; the staging files are gone; the file secret is 0400 and the job user's.
#[tokio::test(flavor = "multi_thread")]
async fn real_secrets_reach_the_job_and_nowhere_else() {
    use crate::runtime::container::{Exit, Host, Labels, Network, Spec, run_with_secrets};
    let detected = crate::test_support::test_runtime().await;
    let Some((i, docker)) = detected.selected.clone() else {
        eprintln!("no container runtime: skipped");
        return;
    };
    let Some(info) = detected.reports[i].info.clone() else {
        return;
    };
    if info.os != "linux" {
        eprintln!("{} runs {} containers: skipped", info.product, info.os);
        return;
    }
    let host = Host::of(&docker, &info.product).await.unwrap();
    let dir = TempDir::new("secrets-real");
    // The job image, present whatever order the tests run in.
    crate::runtime::image::ensure(
        &docker,
        &crate::runtime::check::probe_image(),
        &crate::runtime::image::platform(&info.os, &info.arch),
        &crate::cancel::CancelToken::new(),
        &|_| {},
    )
    .await
    .unwrap();
    let worktrees = dir.path().join("worktrees");
    std::fs::create_dir_all(&worktrees).unwrap();
    let secrets = vec![
        Released {
            name: "TEST_API_KEY".into(),
            version: 1,
            value: SecretString::from("env-canary-5e1f9a".to_owned()),
            as_file: false,
        },
        Released {
            name: "SITE_CERT".into(),
            version: 3,
            value: SecretString::from("file-canary-77b0c2\nsecond line".to_owned()),
            as_file: true,
        },
    ];
    let job = crate::ipc::secret::uuid_v7_bytes().unwrap();
    let name = format!("veltrix-test-secrets-{}", uuid_string(&job));
    let spec = Spec {
        image: crate::runtime::check::PROBE_IMAGE.into(),
        cmd: vec![
            "sh".into(),
            "-c".into(),
            "echo \"env=$(printf %s \"$TEST_API_KEY\" | sha256sum | cut -c1-64)\"; \
             echo \"file=$(sha256sum < /run/secrets/SITE_CERT | cut -c1-64)\"; \
             stat -c '%a %u' /run/secrets/SITE_CERT; id -u; \
             ls -A /run/secrets; \
             touch /run/secrets/x.sh && chmod +x /run/secrets/x.sh && /run/secrets/x.sh 2>/dev/null || echo noexec"
                .into(),
        ],
        env: vec!["PLAIN=1".into()],
        workdir: None,
        mounts: vec![],
        network: Network::None,
        extra_caps: vec![],
        memory: None,
        nano_cpus: None,
        labels: Labels {
            install: "test-install-secrets".into(),
            job,
            run: None,
            project: None,
        },
        dns: None,
    };
    // While it runs, look at the container's configuration from outside.
    let watcher = {
        let (docker, name) = (docker.clone(), name.clone());
        tokio::spawn(async move {
            for _ in 0..100 {
                if let Ok(c) = docker
                    .inspect_container(
                        &name,
                        None::<bollard::query_parameters::InspectContainerOptions>,
                    )
                    .await
                {
                    return serde_json::to_string(&c).unwrap_or_default();
                }
                tokio::time::sleep(std::time::Duration::from_millis(20)).await;
            }
            String::new()
        })
    };
    let lines = Mutex::new(Vec::<String>::new());
    let exit = run_with_secrets(
        &docker,
        &spec,
        &host,
        &worktrees,
        &name,
        &secrets,
        &crate::cancel::CancelToken::new(),
        &|_, l| lines.lock().unwrap().push(l.to_owned()),
    )
    .await
    .unwrap();
    let text = lines.into_inner().unwrap().join("\n");
    assert_eq!(exit, Exit::Code(0), "{text}");
    let sha = |v: &str| -> String {
        use sha2::{Digest, Sha256};
        Sha256::digest(v.as_bytes())
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect()
    };
    // Digests prove the values arrived intact without printing them.
    assert!(
        text.contains(&format!("env={}", sha("env-canary-5e1f9a"))),
        "{text}"
    );
    assert!(
        text.contains(&format!("file={}", sha("file-canary-77b0c2\nsecond line"))),
        "{text}"
    );
    let lines: Vec<&str> = text.lines().collect();
    let uid = lines
        .iter()
        .position(|l| l.starts_with("400 "))
        .map(|i| (lines[i], lines[i + 1]))
        .expect("stat line");
    assert_eq!(
        uid.0,
        format!("400 {}", uid.1),
        "0400 and the job user's: {text}"
    );
    assert!(lines.contains(&"SITE_CERT"), "{text}");
    assert!(!lines.contains(&".veltrix"), "staging removed: {text}");
    assert!(text.contains("noexec"), "{text}");
    for canary in ["env-canary-5e1f9a", "file-canary-77b0c2"] {
        assert!(!text.contains(canary), "the job didn't print it");
    }
    let config = watcher.await.unwrap();
    assert!(!config.is_empty(), "inspected while it ran");
    for canary in ["env-canary-5e1f9a", "file-canary-77b0c2"] {
        assert!(
            !config.contains(canary),
            "{canary} is in the container's configuration"
        );
    }
    assert!(config.contains("PLAIN=1"));
}

#[test]
fn generated_values_are_strong_and_in_the_right_form() {
    use secrecy::ExposeSecret;
    let v = generate("DB_PASSWORD").unwrap();
    let v = v.expose_secret();
    assert_eq!(v.len(), 43, "32 bytes, URL-safe base64 without padding");
    assert!(
        v.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
    );
    assert_ne!(v, generate("DB_PASSWORD").unwrap().expose_secret());
    let key = generate("APP_KEY").unwrap();
    let key = key.expose_secret();
    let raw = key.strip_prefix("base64:").expect("Laravel's form");
    assert_eq!(crate::runtime::build::base64_decode(raw).unwrap().len(), 32);
}
