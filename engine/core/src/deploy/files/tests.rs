use super::*;
use crate::ssh::testing::docker;
use crate::test_support::TempDir;

const RID: &str = "20261230-101500-3f2a91c0";

fn dep() -> Deployment {
    Deployment {
        id: [7; 16],
        project: [9; 16],
        slug: "shop".into(),
        environment: "staging".into(),
        environment_id: [5; 16],
        env_kind: "staging".into(),
        server: Some([1; 16]),
        release: [30; 16],
        rid: RID.into(),
        digest: format!("sha256:{}", "d".repeat(64)),
        platform: "linux/amd64".into(),
        method: "compose".into(),
        app_root: "/srv/veltrix/shop/staging".into(),
    }
}

fn images() -> Value {
    serde_json::from_str(include_str!(
        "../../../../../catalogue/bundles/2026.12.1/images.json"
    ))
    .unwrap()
}

fn example(path: &str) -> Value {
    let root = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../schemas/veltrix/v1/examples/"
    );
    serde_json::from_slice(&std::fs::read(format!("{root}{path}")).unwrap()).unwrap()
}

fn laravel() -> Settings {
    Settings {
        project: example("laravel/project.json"),
        dependencies: json!({ "services": [
            { "name": "mysql", "engine": "mysql", "version": "8.4", "role": "primary_database" },
            { "name": "redis", "engine": "redis", "version": "7.4", "role": "queue" },
        ]}),
        environment: json!({
            "schema_version": 1, "name": "staging", "kind": "staging", "target": "web-1",
            "deploy": { "method": "compose" },
            "domains": [{ "host": "staging.example.com", "primary": true }],
            "proxy": { "acme_email_secret": "ACME_EMAIL" },
            "variables": { "APP_ENV": "staging", "APP_DEBUG": false, "DB_DATABASE": "shop", "DB_USERNAME": "shop", "MOTD": "it's $HOME" },
            "secrets": [
                { "name": "APP_KEY" }, { "name": "DB_PASSWORD" }, { "name": "DB_ROOT_PASSWORD" },
                { "name": "ACME_EMAIL" }, { "name": "S3_KEYS" },
                { "name": "CERT", "as": "file" }, { "name": "EXTRA", "required": false },
            ],
            "processes": { "workers": { "queue": { "count": 2 } }, "health_check": { "path": "/ready" }, "resources": { "memory_mb": 512 } },
            "services": { "mysql": { "backup": { "offsite": { "bucket": "b-1", "credentials_secret": "S3_KEYS" } } } },
        }),
        images: images(),
        release: json!({ "commit_sha": "abc", "config_hash": "cfg", "catalogue_version": "2026.12.1", "created_at": "t" }),
    }
}

fn node() -> Settings {
    Settings {
        project: example("nextjs/project.json"),
        dependencies: json!({ "services": [
            { "name": "postgres", "engine": "postgresql", "version": "17", "role": "primary_database" },
        ]}),
        environment: json!({
            "kind": "staging", "deploy": { "method": "compose" },
            "secrets": [{ "name": "DATABASE_URL" }],
        }),
        ..laravel()
    }
}

fn released(list: &[(&str, &str, bool)]) -> Vec<Released> {
    list.iter()
        .map(|(n, v, f)| Released {
            name: (*n).into(),
            version: 1,
            value: SecretString::from((*v).to_owned()),
            as_file: *f,
        })
        .collect()
}

fn laravel_secrets() -> Vec<Released> {
    released(&[
        ("APP_KEY", "base64:k3y=", false),
        ("DB_PASSWORD", "p'w$1", false),
        ("DB_ROOT_PASSWORD", "r00t", false),
        ("ACME_EMAIL", "ops@example.com", false),
        ("S3_KEYS", "s3:keys", false),
        ("CERT", "-----CERT-----\n", true),
    ])
}

fn find<'a>(r: &'a Rendered, path: &str) -> &'a RemoteFile {
    r.files
        .iter()
        .find(|f| f.path == path)
        .unwrap_or_else(|| panic!("{path} in {:?}", r.files))
}

fn setting(e: &RpcError) -> &str {
    assert_eq!(e.data["code"], "DEPLOY_FILES_INVALID", "{e:?}");
    e.data["details"]["setting"].as_str().unwrap()
}

#[test]
fn a_laravel_deployments_files() {
    let p = plan(&dep(), &laravel()).unwrap();
    assert_eq!(p.network, "shop-staging");
    assert_eq!(
        p.volumes,
        [
            "shop-staging-mysql-data",
            "shop-staging-redis-data",
            "shop-staging-storage"
        ]
    );
    assert_eq!(p.background, ["worker-queue", "scheduler"]);
    assert_eq!(p.health["path"], "/ready", "the environment's");
    assert_eq!(p.health["expected_status"], json!([200]), "the project's");
    assert!(p.zero_downtime);
    assert_eq!(p.tasks.len(), 1);
    assert!(p.tasks[0].touches_database && !p.tasks[0].after_activate);
    assert_eq!(p.optional.len(), 1);

    let r = p.render(&laravel_secrets()).unwrap();
    let modes: Vec<(&str, u32, bool)> = r
        .files
        .iter()
        .map(|f| (f.path.as_str(), f.mode, f.secret))
        .collect();
    assert_eq!(
        modes,
        [
            ("services/compose.yaml", 0o640, false),
            (
                "releases/20261230-101500-3f2a91c0/compose.yaml",
                0o640,
                false
            ),
            (
                "releases/20261230-101500-3f2a91c0/release.json",
                0o640,
                false
            ),
            ("env/services.env", 0o600, true),
            ("secrets/20261230-101500-3f2a91c0/CERT", 0o444, true),
            ("env/20261230-101500-3f2a91c0.env", 0o600, true),
        ]
    );
    assert_eq!(
        *find(&r, &format!("env/{RID}.env")).contents,
        "APP_DEBUG='false'\nAPP_ENV='staging'\nAPP_KEY='base64:k3y='\nDB_CONNECTION='mysql'\n\
         DB_DATABASE='shop'\nDB_PASSWORD=\"p'w\\$1\"\nDB_USERNAME='shop'\nMOTD=\"it's \\$HOME\"\n"
    );
    assert_eq!(
        *find(&r, "env/services.env").contents,
        "MYSQL_DATABASE='shop'\nMYSQL_PASSWORD=\"p'w\\$1\"\nMYSQL_ROOT_PASSWORD='r00t'\nMYSQL_USER='shop'\n"
    );
    let site = r.site.as_ref().unwrap();
    assert_eq!(site.path, "_edge/sites/shop-staging.caddy");
    assert!(site.contents.contains("tls ops@example.com"));
    assert!(site.contents.contains("shop-staging-3f2a91c0-web:8080"));
    // No value in a file that isn't secret, nor in anything printed.
    let shown = format!("{p:?} {r:?}");
    for v in ["k3y", "p'w", "r00t", "s3:keys", "-----CERT"] {
        assert!(!shown.contains(v), "{v}");
        assert!(
            r.files
                .iter()
                .filter(|f| !f.secret)
                .all(|f| !f.contents.contains(v)),
            "{v}"
        );
    }
    let compose = &find(&r, &format!("releases/{RID}/compose.yaml")).contents;
    assert!(compose.contains(&format!("../../secrets/{RID}/CERT:/run/secrets/CERT:ro")));
    // Database images come pinned from the catalogue.
    assert!(
        find(&r, "services/compose.yaml")
            .contents
            .contains("@sha256:")
    );
}

#[test]
fn a_node_database_gets_its_credentials_from_the_url() {
    let p = plan(&dep(), &node()).unwrap();
    assert_eq!(p.port, 3000);
    assert!(p.site.is_none(), "no domains");
    assert_eq!(p.volumes, ["shop-staging-postgres-data"]);
    let env = |url: &str| {
        p.render(&released(&[("DATABASE_URL", url, false)]))
            .map(|r| find(&r, "env/services.env").contents.to_string())
    };
    assert_eq!(
        env("postgresql://shop:p%40ss%2Fw%3A@postgres:5432/shop_db?schema=public").unwrap(),
        "POSTGRES_DB='shop_db'\nPOSTGRES_PASSWORD='p@ss/w:'\nPOSTGRES_USER='shop'\n"
    );
    // Another host, or nothing usable: what's missing is named, the URL isn't.
    for url in [
        "postgresql://shop:hunter2@db.example.com/shop",
        "postgresql://shop@postgres/shop",
        "postgresql://shop:%zz@postgres/shop",
        "hunter2",
    ] {
        let e = env(url).unwrap_err();
        assert_eq!(setting(&e), "DB_DATABASE");
        assert!(!format!("{e:?}").contains("hunter2"));
    }
}

#[test]
fn database_credentials_are_complete_or_refused() {
    let without = |name: &str| {
        plan(&dep(), &laravel()).unwrap().render(
            &laravel_secrets()
                .into_iter()
                .filter(|r| r.name != name)
                .collect::<Vec<_>>(),
        )
    };
    assert_eq!(setting(&without("DB_PASSWORD").unwrap_err()), "DB_PASSWORD");
    // No root password: MySQL makes a random one.
    let r = without("DB_ROOT_PASSWORD").unwrap();
    assert!(
        find(&r, "env/services.env")
            .contents
            .contains("MYSQL_RANDOM_ROOT_PASSWORD='yes'")
    );
    let mut s = laravel();
    s.environment["variables"]["DB_USERNAME"] = json!("root");
    let e = plan(&dep(), &s)
        .unwrap()
        .render(&laravel_secrets())
        .unwrap_err();
    assert_eq!(setting(&e), "DB_USERNAME");
}

#[test]
fn the_database_connection_is_set_only_when_the_environment_doesnt() {
    let connection = |s: &Settings| {
        plan(&dep(), s)
            .unwrap()
            .variables
            .get("DB_CONNECTION")
            .cloned()
    };
    assert_eq!(connection(&laravel()).as_deref(), Some("mysql"));
    let mut own = laravel();
    own.environment["variables"]["DB_CONNECTION"] = json!("reporting");
    assert_eq!(connection(&own).as_deref(), Some("reporting"));
    let mut url = laravel();
    url.environment["variables"]["DB_URL"] = json!("mysql://x");
    assert_eq!(connection(&url), None);
    // The primary database decides, whatever the order.
    let mut two = laravel();
    two.dependencies = json!({ "services": [
        { "name": "old", "engine": "mysql", "version": "8.4", "role": "database", "managed": false },
        { "name": "main", "engine": "postgresql", "version": "17", "role": "primary_database", "managed": false },
    ]});
    assert_eq!(connection(&two).as_deref(), Some("pgsql"));
    assert_eq!(connection(&node()), None);
}

#[test]
fn overrides_apply_and_unsupported_settings_are_refused() {
    let mut s = laravel();
    s.environment["processes"]["workers"]["queue"]["count"] = json!(0);
    s.environment["processes"]["scheduler"] = json!({ "enabled": false });
    s.project["processes"]["web"]["zero_downtime"] = json!(false);
    let p = plan(&dep(), &s).unwrap();
    assert!(p.background.is_empty());
    assert!(!p.zero_downtime);

    let refused = |change: &dyn Fn(&mut Settings)| {
        let mut s = laravel();
        change(&mut s);
        setting(&plan(&dep(), &s).unwrap_err()).to_owned()
    };
    assert_eq!(
        refused(&|s| s.environment["proxy"]["engine"] = json!("nginx")),
        "proxy.engine"
    );
    assert_eq!(
        refused(&|s| s.environment["kind"] = json!("local")),
        "target"
    );
    assert_eq!(
        refused(&|s| s.project["app"]["framework"] = json!("php-generic")),
        "app"
    );
    assert_eq!(refused(&|s| s.project = Value::Null), "app");
    assert_eq!(
        refused(&|s| s.dependencies["services"][0]["version"] = json!("1.0")),
        "services"
    );
    assert_eq!(
        refused(&|s| s.environment["domains"][0]["host"] = json!("a.com {")),
        "domains.host"
    );
    assert_eq!(
        refused(&|s| s.environment["processes"]["health_check"]["path"] = json!("/a'b")),
        "health.path"
    );
    assert_eq!(
        refused(&|s| s.environment["variables"]["APP_KEY"] = json!("x")),
        "variables"
    );
}

#[test]
fn a_policy_that_doesnt_block_makes_secrets_optional() {
    let mut s = laravel();
    s.environment["policies"] = json!({ "missing_secrets": "warn" });
    let p = plan(&dep(), &s).unwrap();
    assert!(p.required.is_empty());
    assert_eq!(p.optional.len(), 7);
}

#[test]
fn the_fingerprint_follows_everything_but_the_deployment() {
    let v = |_: &str| Some(1);
    let base = plan(&dep(), &laravel()).unwrap().fingerprint(&v);
    let other = Deployment {
        id: [8; 16],
        ..dep()
    };
    assert_eq!(plan(&other, &laravel()).unwrap().fingerprint(&v), base);
    let changed = |change: &dyn Fn(&mut Settings)| {
        let mut s = laravel();
        change(&mut s);
        plan(&dep(), &s).unwrap().fingerprint(&v)
    };
    for f in [
        changed(&|s| s.environment["variables"]["MOTD"] = json!("x")),
        changed(&|s| s.environment["domains"][0]["host"] = json!("other.example.com")),
        changed(&|s| s.project["processes"]["release_tasks"] = json!([])),
        changed(&|s| s.dependencies["services"] = json!([])),
        changed(&|s| s.environment["secrets"] = json!([])),
        plan(&dep(), &laravel())
            .unwrap()
            .fingerprint(&|n| Some(if n == "APP_KEY" { 2 } else { 1 })),
    ] {
        assert_ne!(f, base);
    }
}

/// Settings read from the database: the release's snapshot and its own catalogue version;
/// then the secrets, from the vault.
#[tokio::test]
async fn settings_and_secrets_come_from_the_database_and_the_vault() {
    let t = TempDir::new("deploy-files");
    let db = Database::open(t.path()).unwrap();
    crate::releases::tests::seed(&db, None).await;
    let d = Deployment {
        rid: "20261229-100000-cccccccc".into(),
        ..dep()
    };
    let env = laravel().environment;
    let bytes = env.to_string().into_bytes();
    // The release's catalogue isn't installed, or its settings are gone: both are named.
    let e = settings(&db, &d, &bytes).await.unwrap_err();
    assert_eq!(setting(&e), "release");
    assert!(e.message.contains("2026.12.1"), "{e:?}");
    assert_eq!(
        setting(&settings(&db, &d, b"{oops").await.unwrap_err()),
        "environment"
    );
    let snapshot = json!({ PROJECT: laravel().project, DEPENDENCIES: laravel().dependencies });
    db.write(move |tx| {
        tx.execute("DELETE FROM config_snapshots", [])?;
        tx.execute(
            "INSERT INTO config_snapshots (config_hash, schema_versions, parsed, created_at) VALUES ('cfg1', '{}', ?1, 't')",
            [snapshot.to_string()],
        )?;
        tx.execute(
            "INSERT INTO catalogue_versions (version, sequence, published_at, expires_at, key_id, manifest_sha256, local_path, is_head, source, fetched_at)
             VALUES ('2026.12.1', 1, 't', 't', 'k', 'm', ?1, 1, 'baseline', 't')",
            [concat!(env!("CARGO_MANIFEST_DIR"), "/../../catalogue/bundles/2026.12.1")],
        )
        .map(drop)
    })
    .await
    .unwrap();
    let s = settings(&db, &d, &bytes).await.unwrap();
    assert_eq!(s.release["commit_sha"], "c".repeat(40));
    let p = plan(&d, &s).unwrap();
    let meta: Value = serde_json::from_str(&p.metadata).unwrap();
    assert_eq!(meta["commit"], "c".repeat(40));
    assert_eq!(meta["config_hash"], "cfg1");

    // Secrets: a required one without a value stops it; an optional one is left out.
    let keys = crate::vault::FileKeyStore::new(t.path().join("test-vault.key"));
    let vault = crate::vault::Vault::open(t.path(), &keys).unwrap();
    let scope = Scope::Environment("staging".into());
    let put = |name: &'static str| {
        let (db, vault, scope) = (&db, &vault, &scope);
        async move {
            let v = SecretString::from(format!("value-of-{name}"));
            crate::secrets::set(db, vault, d_project(), scope, name, &v, [3; 16])
                .await
                .unwrap();
        }
    };
    for n in [
        "APP_KEY",
        "DB_PASSWORD",
        "DB_ROOT_PASSWORD",
        "S3_KEYS",
        "CERT",
    ] {
        put(n).await;
    }
    let masked = std::sync::Mutex::new(Vec::new());
    let protect = |n: &str, _: &SecretString| {
        masked.lock().unwrap().push(n.to_owned());
        true
    };
    let e = release_secrets(&db, &vault, &d, &p, &protect)
        .await
        .unwrap_err();
    assert_eq!(e.data["code"], "VAULT_SECRET_MISSING");
    assert!(e.message.contains("ACME_EMAIL"), "{e:?}");
    assert!(masked.lock().unwrap().is_empty(), "nothing was released");
    put("ACME_EMAIL").await;
    let r = release_secrets(&db, &vault, &d, &p, &protect)
        .await
        .unwrap();
    assert_eq!(r.len(), 6);
    assert!(!r.iter().any(|x| x.name == "EXTRA"));
    assert_eq!(masked.lock().unwrap().len(), 6, "each is masked");
    put("EXTRA").await;
    let r = release_secrets(&db, &vault, &d, &p, &protect)
        .await
        .unwrap();
    assert!(r.iter().any(|x| x.name == "EXTRA"));
}

fn d_project() -> [u8; 16] {
    dep().project
}

/// The modes let the app's container read a file secret, and keep other server users out.
#[test]
fn a_real_container_reads_its_file_secret_and_others_cant() {
    if docker(&["info", "--format", "{{.OSType}}"], None).as_deref() != Some("linux") {
        eprintln!("skipped: no Docker running Linux containers");
        return;
    }
    // One container stands for the server: 1001 is the deploy user, 10001 the app's user with
    // the file mounted on its own (a bind mount skips the folder's mode), 65532 Caddy's.
    let script = format!(
        "set -e; mkdir -p /srv/run; install -d -m {PRIVATE_DIR_MODE:o} -o 1001 /srv/secrets; \
         printf s3cret > /srv/secrets/CERT; chown 1001 /srv/secrets/CERT; chmod {SECRET_MODE:o} /srv/secrets/CERT; \
         touch /srv/run/CERT; mount --bind /srv/secrets/CERT /srv/run/CERT; \
         setpriv --reuid 10001 --clear-groups cat /srv/run/CERT; echo; \
         if setpriv --reuid 65532 --clear-groups cat /srv/secrets/CERT 2>/dev/null; then echo open; else echo closed; fi"
    );
    let out = docker(
        &[
            "run",
            "--rm",
            "--privileged",
            "--network",
            "none",
            "debian:trixie-slim",
            "sh",
            "-c",
            &script,
        ],
        None,
    )
    .expect("the container runs");
    assert_eq!(out, "s3cret\nclosed");
}

/// Docker Compose accepts the release and services files with their env files, and Caddy the
/// site file.
#[test]
fn the_real_tools_accept_the_files() {
    if docker(&["info", "--format", "{{.OSType}}"], None).as_deref() != Some("linux")
        || docker(&["compose", "version"], None).is_none()
    {
        eprintln!("skipped: no Docker running Linux containers");
        return;
    }
    let caddy_image = Image::from_catalogue(&images(), "catalogue:caddy-2")
        .unwrap()
        .reference;
    for (s, secrets) in [
        (laravel(), laravel_secrets()),
        (
            node(),
            released(&[("DATABASE_URL", "postgresql://u:p'$x@postgres:5432/d", false)]),
        ),
    ] {
        let r = plan(&dep(), &s).unwrap().render(&secrets).unwrap();
        let t = TempDir::new("deploy-files-real");
        for f in &r.files {
            let path = t.path().join(&f.path);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, f.contents.as_bytes()).unwrap();
        }
        let config = |file: &str| -> Value {
            let path = t.path().join(file);
            let out = docker(
                &[
                    "compose",
                    "-f",
                    path.to_str().unwrap(),
                    "--profile",
                    "*",
                    "config",
                    "--format",
                    "json",
                ],
                None,
            )
            .unwrap_or_else(|| panic!("compose refuses {file}"));
            serde_json::from_str(&out).unwrap()
        };
        let release = config(&format!("releases/{RID}/compose.yaml"));
        assert!(release["services"]["web"].is_object());
        let services = config("services/compose.yaml");
        assert!(!services["services"].as_object().unwrap().is_empty());
        if let Some(site) = &r.site {
            docker(
                &[
                    "run",
                    "--rm",
                    "-i",
                    "--network",
                    "none",
                    &caddy_image,
                    "sh",
                    "-c",
                    "cat > /tmp/site && caddy validate --adapter caddyfile --config /tmp/site",
                ],
                Some(&site.contents),
            )
            .expect("Caddy accepts the site file");
        }
    }
}
