use std::collections::BTreeMap;
use std::path::Path;
use std::time::Instant;

use serde_json::json;

use super::*;
use crate::discovery::{detectors, run};
use crate::test_support::TempDir;

fn write(root: &Path, path: &str, text: &str) {
    let p = root.join(path);
    std::fs::create_dir_all(p.parent().unwrap()).unwrap();
    std::fs::write(p, text).unwrap();
}

#[test]
fn names_are_classified_as_secrets_or_variables() {
    for s in [
        "APP_KEY",
        "DB_PASSWORD",
        "STRIPE_SECRET",
        "GITHUB_TOKEN",
        "AWS_SECRET_ACCESS_KEY",
        "PUSHER_APP_KEY",
        "SENTRY_DSN",
        "GOOGLE_CREDENTIALS",
        "SSH_PRIVATE_KEY",
        "MAIL_PASS",
        "API_KEY",
    ] {
        assert!(is_secret(s, None), "{s}");
    }
    for v in [
        "APP_NAME",
        "APP_URL",
        "DB_HOST",
        "MAIL_FROM_ADDRESS",
        "KEYCLOAK_REALM",
        "PASSPORT_GUARD",
        "LOG_LEVEL",
    ] {
        assert!(!is_secret(v, None), "{v}");
    }
    assert!(is_secret(
        "DATABASE_URL",
        Some("postgres://user:pa55@db:5432/app")
    ));
    assert!(!is_secret("DATABASE_URL", Some("postgres://db:5432/app")));
    assert!(!is_secret("APP_URL", Some("http://localhost")));
}

fn discover(dir: &Path) -> serde_json::Value {
    let o = run::discover(
        dir,
        dir,
        &detectors::built_in().unwrap(),
        None,
        &BTreeMap::new(),
        Instant::now() + run::RUN_TIME,
    )
    .unwrap();
    run::result(
        "run",
        &run::Repository::default(),
        "0.1.0",
        &BTreeMap::new(),
        None,
        &o,
    )
}

#[test]
fn a_laravel_app_gets_safe_defaults_secrets_and_managed_names() {
    let t = TempDir::new("envvars-laravel");
    let r = t.path().join("app");
    write(&r, "artisan", "<?php\n");
    write(
        &r,
        "composer.json",
        r#"{ "require": { "laravel/framework": "^12.0" } }"#,
    );
    write(
        &r,
        ".env.example",
        "APP_NAME=Laravel\nAPP_ENV=local\nAPP_KEY=\nAPP_DEBUG=true\nAPP_URL=http://localhost\nLOG_CHANNEL=stack\nDB_CONNECTION=mysql\nDB_HOST=127.0.0.1\nDB_PORT=3306\nDB_DATABASE=laravel\nDB_USERNAME=root\nDB_PASSWORD=\nQUEUE_CONNECTION=redis\nREDIS_HOST=127.0.0.1\nREDIS_PASSWORD=null\nMAIL_MAILER=smtp\n",
    );
    write(
        &r,
        "config/database.php",
        "<?php\nreturn ['default' => env('DB_CONNECTION', 'mysql')];\n",
    );
    // A real .env with a value, and a name the example file lacks.
    write(
        &r,
        ".env",
        "APP_KEY=base64:realvalue-never-read\nSTRIPE_SECRET=sk-real-never-read\n",
    );
    write(
        &r,
        "app/Services/Billing.php",
        "<?php\n$k = env('BILLING_WEBHOOK_URL');\n$x = env('APP_NAME');\n",
    );
    let v = discover(&r);
    let f = &v["fields"];
    let vars = &f["env.variables"]["value"];
    // Safe production defaults, never the example's local values.
    assert_eq!(vars["APP_ENV"], "production");
    assert_eq!(vars["APP_DEBUG"], "false");
    assert_eq!(vars["LOG_CHANNEL"], "stderr");
    assert_eq!(vars["APP_URL"], "", "to fill in, not http://localhost");
    assert_eq!(vars["DB_DATABASE"], "");
    assert!(vars.get("DB_HOST").is_none(), "managed");
    assert_eq!(
        f["env.secrets"]["value"],
        json!(["APP_KEY", "DB_PASSWORD", "REDIS_PASSWORD", "STRIPE_SECRET"])
    );
    assert_eq!(
        f["env.managed"]["value"],
        json!(["DB_HOST", "DB_PORT", "REDIS_HOST"])
    );
    assert_eq!(
        f["env.from_source"]["value"],
        json!(["BILLING_WEBHOOK_URL"])
    );
    assert_eq!(
        f["env.from_source"]["because"][0]["source"],
        json!({ "file": "app/Services/Billing.php", "pointer": null, "line": 2 })
    );
    assert_eq!(f["env.variables"]["requires_confirmation"], true);
    // No value from any env file is anywhere in the result.
    let text = v.to_string();
    for leaked in [
        "realvalue-never-read",
        "sk-real-never-read",
        "127.0.0.1",
        "http://localhost",
        "3306",
    ] {
        assert!(!text.contains(leaked), "{leaked} leaked");
    }
}

#[test]
fn a_node_app_gets_node_env_and_its_source_names() {
    let t = TempDir::new("envvars-node");
    let r = t.path().join("app");
    write(
        &r,
        "package.json",
        r#"{ "scripts": { "start": "node index.js" } }"#,
    );
    write(
        &r,
        ".env.example",
        "PORT=3000\nDATABASE_URL=postgres://app:devpass@localhost:5432/app\nSESSION_SECRET=change-me\n",
    );
    write(
        &r,
        "src/index.ts",
        "const port = process.env.PORT;\nconst k = process.env['STRIPE_KEY'];\nconst m = import.meta.env.MODE;\nconst a = import.meta.env.VITE_API_URL;\n",
    );
    let v = discover(&r);
    let f = &v["fields"];
    // The image sets PORT for a Node.js server (E16-05/E16-07): it's managed, not a setting.
    assert_eq!(
        f["env.variables"]["value"],
        json!({ "NODE_ENV": "production" })
    );
    // DATABASE_URL's scheme proposes a managed PostgreSQL (E16-04), whose URL the deployment
    // fills in; without one, a URL with credentials is a secret (`is_secret`'s test).
    assert_eq!(f["env.secrets"]["value"], json!(["SESSION_SECRET"]));
    assert_eq!(f["env.managed"]["value"], json!(["DATABASE_URL", "PORT"]));
    assert_eq!(
        f["services"]["value"],
        json!([{ "name": "postgres", "engine": "postgresql", "role": "primary_database", "managed": true }])
    );
    assert_eq!(
        f["env.from_source"]["value"],
        json!(["STRIPE_KEY", "VITE_API_URL"]),
        "Vite's MODE isn't an app variable"
    );
    assert!(!v.to_string().contains("devpass") && !v.to_string().contains("change-me"));
}
