use std::collections::BTreeMap;
use std::path::Path;
use std::time::Instant;

use serde_json::{Value, json};

use super::*;
use crate::discovery::{detectors, run};
use crate::test_support::TempDir;

const SKELETON: &str = "<?php

use Illuminate\\Foundation\\Application;
use Illuminate\\Foundation\\Configuration\\Exceptions;
use Illuminate\\Foundation\\Configuration\\Middleware;

return Application::configure(basePath: dirname(__DIR__))
    ->withRouting(
        web: __DIR__.'/../routes/web.php',
        commands: __DIR__.'/../routes/console.php',
        health: '/up',
    )
    ->withMiddleware(function (Middleware $middleware): void {
        //
    })
    ->withExceptions(function (Exceptions $exceptions): void {
        //
    })->create();
";

const TRUST_PROXIES_10: &str = "<?php

namespace App\\Http\\Middleware;

use Illuminate\\Http\\Middleware\\TrustProxies as Middleware;
use Illuminate\\Http\\Request;

class TrustProxies extends Middleware
{
    /**
     * The trusted proxies for this application.
     *
     * @var array<int, string>|string|null
     */
    protected $proxies;

    protected $headers =
        Request::HEADER_X_FORWARDED_FOR |
        Request::HEADER_X_FORWARDED_HOST |
        Request::HEADER_X_FORWARDED_PORT |
        Request::HEADER_X_FORWARDED_PROTO |
        Request::HEADER_X_FORWARDED_AWS_ELB;
}
";

#[test]
fn the_skeletons_placeholder_becomes_the_trust() {
    let new = trust_in_bootstrap(SKELETON).unwrap();
    assert!(new.contains(
        "    ->withMiddleware(function (Middleware $middleware): void {\n        $middleware->trustProxies(at: '*');\n    })\n"
    ));
    assert_eq!(
        new.matches("//").count(),
        1,
        "only withExceptions' placeholder is left"
    );
    let diff = unified_diff("bootstrap/app.php", SKELETON, &new).unwrap();
    assert_eq!(
        diff,
        "--- a/bootstrap/app.php
+++ b/bootstrap/app.php
@@ -11,7 +11,7 @@
         health: '/up',
     )
     ->withMiddleware(function (Middleware $middleware): void {
-        //
+        $middleware->trustProxies(at: '*');
     })
     ->withExceptions(function (Exceptions $exceptions): void {
         //
"
    );
}

#[test]
fn existing_middleware_keeps_its_lines_and_variable() {
    let text = SKELETON.replace(
        "function (Middleware $middleware): void {\n        //\n",
        "static function (Middleware $m) {\n        $m->statefulApi();\n",
    );
    let new = trust_in_bootstrap(&text).unwrap();
    assert!(new.contains(
        "static function (Middleware $m) {\n        $m->trustProxies(at: '*');\n        $m->statefulApi();\n"
    ));
}

#[test]
fn a_bootstrap_without_middleware_gets_one_and_its_import() {
    let text = SKELETON
        .replace(
            "    ->withMiddleware(function (Middleware $middleware): void {\n        //\n    })\n",
            "",
        )
        .replace(
            "use Illuminate\\Foundation\\Configuration\\Middleware;\n",
            "",
        );
    let new = trust_in_bootstrap(&text).unwrap();
    assert!(new.contains(
        "    )\n    ->withMiddleware(function (Middleware $middleware): void {\n        $middleware->trustProxies(at: '*');\n    })\n    ->withExceptions("
    ));
    assert!(new.contains(
        "use Illuminate\\Foundation\\Configuration\\Exceptions;\nuse Illuminate\\Foundation\\Configuration\\Middleware;\n"
    ));
}

#[test]
fn shapes_discovery_doesnt_know_are_left_to_the_user() {
    let arrow = SKELETON.replace(
        "function (Middleware $middleware): void {\n        //\n    })",
        "fn (Middleware $middleware) => $middleware->statefulApi())",
    );
    assert_eq!(trust_in_bootstrap(&arrow), None);
    assert_eq!(trust_in_bootstrap("<?php\nreturn $app;\n"), None);
}

#[test]
fn old_laravel_sets_its_proxies() {
    let new = trust_in_middleware(TRUST_PROXIES_10).unwrap();
    assert!(new.contains("    protected $proxies = '*';\n"));
    assert_eq!(new.len(), TRUST_PROXIES_10.len() + 6);
    assert_eq!(
        trust_in_middleware(&new),
        None,
        "already set: nothing to change"
    );
}

#[test]
fn the_diff_handles_ends_and_limits() {
    assert_eq!(
        unified_diff("f", "a\nb", "a\nc").unwrap(),
        "--- a/f\n+++ b/f\n@@ -1,2 +1,2 @@\n a\n-b\n\\ No newline at end of file\n+c\n\\ No newline at end of file\n"
    );
    assert_eq!(
        unified_diff("f", "", "x\n").unwrap(),
        "--- a/f\n+++ b/f\n@@ -0,0 +1,1 @@\n+x\n"
    );
    let long = "x\n".repeat(MAX_DIFF_LINES + 1);
    assert_eq!(unified_diff("f", &long, "x\n"), None);
    // Two changes far apart are two hunks.
    let old: String = (0..30).map(|i| format!("{i}\n")).collect();
    let new: String = (0..30)
        .map(|i| match i {
            2 => "two\n".to_owned(),
            25 => "twenty-five\n".to_owned(),
            _ => format!("{i}\n"),
        })
        .collect();
    assert_eq!(
        unified_diff("f", &old, &new)
            .unwrap()
            .matches("@@ -")
            .count(),
        2
    );
}

fn write(root: &Path, path: &str, text: &str) {
    let p = root.join(path);
    std::fs::create_dir_all(p.parent().unwrap()).unwrap();
    std::fs::write(p, text).unwrap();
}

fn app(t: &TempDir, framework: &str) -> std::path::PathBuf {
    let r = t.path().join("app");
    write(&r, "artisan", "<?php\n");
    write(
        &r,
        "composer.json",
        &format!(r#"{{ "require": {{ "laravel/framework": "{framework}" }} }}"#),
    );
    r
}

fn discover(dir: &Path) -> Value {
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

fn codes(r: &Value) -> Vec<&str> {
    r["warnings"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|w| w["code"].as_str())
        .filter(|c| *c != "DISCOVERY_NOTE")
        .collect()
}

#[test]
fn a_new_app_gets_the_change_proposed_until_it_trusts_the_proxy() {
    let t = TempDir::new("proxies-new");
    let r = app(&t, "^12.0");
    write(&r, "bootstrap/app.php", SKELETON);
    let v = discover(&r);
    assert_eq!(codes(&v), ["DISCOVERY_TRUST_PROXIES_MISSING"]);
    let change = &v["code_changes"][0];
    assert_eq!(change["id"], "laravel.trust_proxies");
    assert_eq!(change["file"], "bootstrap/app.php");
    assert_eq!(change["base_sha256"], sha256(SKELETON.as_bytes()));
    assert!(
        change["diff"]
            .as_str()
            .unwrap()
            .contains("+        $middleware->trustProxies(at: '*');\n")
    );
    assert_eq!(v["code_changes"].as_array().unwrap().len(), 1);

    // Once applied, it's trusted: no change, no warning, and the fact says so.
    write(&r, "bootstrap/app.php", change["content"].as_str().unwrap());
    let v = discover(&r);
    assert_eq!(v["code_changes"], json!([]));
    assert!(codes(&v).is_empty());
    assert_eq!(v["fields"]["http.trust_proxies"]["value"], true);
}

#[test]
fn an_old_app_gets_its_middleware_changed() {
    let t = TempDir::new("proxies-old");
    let r = app(&t, "^10.10");
    write(
        &r,
        "bootstrap/app.php",
        "<?php\n$app = new Illuminate\\Foundation\\Application(dirname(__DIR__));\nreturn $app;\n",
    );
    write(&r, "app/Http/Middleware/TrustProxies.php", TRUST_PROXIES_10);
    let v = discover(&r);
    assert_eq!(
        v["code_changes"][0]["file"],
        "app/Http/Middleware/TrustProxies.php"
    );
    assert!(
        v["code_changes"][0]["content"]
            .as_str()
            .unwrap()
            .contains("protected $proxies = '*';")
    );

    // Without the middleware file, only the warning, with the manual fix.
    std::fs::remove_file(r.join("app/Http/Middleware/TrustProxies.php")).unwrap();
    let v = discover(&r);
    assert_eq!(v["code_changes"], json!([]));
    let w = &v["warnings"]
        .as_array()
        .unwrap()
        .iter()
        .find(|w| w["code"] == "DISCOVERY_TRUST_PROXIES_MISSING")
        .unwrap()["message"];
    assert!(w.as_str().unwrap().contains("protected $proxies = '*';"));
}

#[test]
fn laravel_13_warns_when_the_old_csrf_name_is_still_used() {
    let t = TempDir::new("proxies-csrf");
    let r = app(&t, "^13.0");
    let trusted = SKELETON.replace(
        "        //\n    })\n    ->withExceptions",
        "        $middleware->trustProxies(at: '*');\n    })\n    ->withExceptions",
    );
    write(&r, "bootstrap/app.php", &trusted);
    write(
        &r,
        "routes/web.php",
        "<?php\n\nuse Illuminate\\Foundation\\Http\\Middleware\\ValidateCsrfToken;\n\nRoute::post('/webhooks/stripe', StripeWebhook::class)->withoutMiddleware([ValidateCsrfToken::class]);\n",
    );
    let v = discover(&r);
    assert_eq!(codes(&v), ["DISCOVERY_CSRF_RENAMED"]);
    assert_eq!(v["fields"]["http.csrf.validate_csrf_token"]["value"], true);

    // Laravel 12 still has that name: no warning.
    write(
        &r,
        "composer.json",
        r#"{ "require": { "laravel/framework": "^12.0" } }"#,
    );
    assert!(codes(&discover(&r)).is_empty());

    // The new name is recognised too.
    write(
        &r,
        "composer.json",
        r#"{ "require": { "laravel/framework": "^13.0" } }"#,
    );
    write(
        &r,
        "routes/web.php",
        "<?php\n\nuse Illuminate\\Foundation\\Http\\Middleware\\PreventRequestForgery;\n\nRoute::post('/hook', Hook::class)->withoutMiddleware([PreventRequestForgery::class]);\n",
    );
    let v = discover(&r);
    assert!(codes(&v).is_empty());
    assert_eq!(
        v["fields"]["http.csrf.prevent_request_forgery"]["value"],
        true
    );
}
