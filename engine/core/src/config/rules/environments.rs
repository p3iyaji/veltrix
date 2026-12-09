//! Environment rules (Config Spec §6.4): E001 to E014, on `environments/<name>.json`.

use std::collections::{BTreeMap, BTreeSet};

use serde_json::{Value, json};

use super::{Cx, environment_file, items, tok};

pub(super) fn check(cx: &mut Cx<'_>) {
    let envs: Vec<(&str, &Value)> = cx.envs.iter().map(|(n, v)| (*n, *v)).collect();
    for (name, env) in envs {
        one(cx, name, env);
    }
}

fn one(cx: &mut Cx<'_>, name: &str, env: &Value) {
    let file = environment_file(name);
    let file = file.as_str();

    // E001: the name matches the file.
    if let Some(n) = env["name"].as_str()
        && n != name
    {
        cx.hit(
            file,
            "/name",
            "E001",
            format!(
                "The environment is named '{n}', but its file is `{name}.json`. They must match."
            ),
        )
        .fix = Some(json!({ "kind": "replace", "pointer": "/name", "value": name }));
    }

    // E002: secret names unique.
    let mut secrets: BTreeSet<&str> = BTreeSet::new();
    for (i, s) in items(env, "secrets").iter().enumerate() {
        if let Some(n) = s["name"].as_str()
            && !secrets.insert(n)
        {
            cx.hit(
                file,
                format!("/secrets/{i}/name"),
                "E002",
                format!("Secret {n} is declared twice."),
            );
        }
    }

    // E003: a name is a variable or a secret, not both. E014: variables that look secret.
    if let Some(vars) = env["variables"].as_object() {
        for (key, value) in vars {
            let at = format!("/variables/{}", tok(key));
            if secrets.contains(key.as_str()) {
                cx.hit(
                    file,
                    at.clone(),
                    "E003",
                    format!("{key} is both a variable and a secret. Keep it in one place."),
                );
            } else if looks_secret(key, value) {
                // The value is never shown (§7).
                cx.hit(
                    file,
                    at.clone(),
                    "E014",
                    format!("Variable {key} looks like a secret. Secrets belong in the vault: move it to `secrets`."),
                )
                .fix = Some(json!({ "kind": "move_to_secrets", "pointer": at, "name": key }));
            }
        }
    }

    // E004: promote_from names another environment, without a cycle.
    if let Some(from) = env["deploy"]["promote_from"].as_str() {
        if from == name {
            cx.hit(
                file,
                "/deploy/promote_from",
                "E004",
                "An environment can't promote from itself.",
            );
        } else if !cx.env_names.contains(from) {
            cx.hit(
                file,
                "/deploy/promote_from",
                "E004",
                format!("`promote_from` names environment '{from}', which has no file in `.veltrix/environments/`."),
            );
        } else if let Some(cycle) = promotion_cycle(&cx.envs, name) {
            cx.hit(
                file,
                "/deploy/promote_from",
                "E004",
                format!("Promotion goes round in a circle: {}.", cycle.join(" → ")),
            );
        }
    }

    // E005: worker overrides name workers of the project.
    if let (Some(p), Some(overrides)) = (cx.project, env["processes"]["workers"].as_object()) {
        let workers: BTreeSet<&str> = items(&p["processes"], "workers")
            .iter()
            .filter_map(|w| w["name"].as_str())
            .collect();
        for w in overrides.keys() {
            if !workers.contains(w.as_str()) {
                cx.hit(
                    file,
                    format!("/processes/workers/{}", tok(w)),
                    "E005",
                    format!("There is no worker named '{w}' in `project.json`."),
                );
            }
        }
    }

    // E006, E007: services name services of dependencies.json; managed ones have no
    // connection secret.
    if let (Some(d), Some(services)) = (cx.deps, env["services"].as_object()) {
        let known: BTreeMap<&str, &Value> = items(d, "services")
            .iter()
            .filter_map(|s| Some((s["name"].as_str()?, s)))
            .collect();
        for (key, settings) in services {
            let at = format!("/services/{}", tok(key));
            match known.get(key.as_str()) {
                None => {
                    cx.hit(
                        file,
                        at,
                        "E006",
                        format!("There is no service named '{key}' in `dependencies.json`."),
                    );
                }
                Some(s) if s["managed"] != false && !settings["connection_secret"].is_null() => {
                    cx.hit(
                        file,
                        format!("{at}/connection_secret"),
                        "E007",
                        format!("Service '{key}' is managed by VELTRIX, which sets up its connection: it takes no `connection_secret`."),
                    );
                }
                Some(_) => {}
            }
        }
    }

    // E008: the deploy method fits the app.
    if let Some(method) = env["deploy"]["method"].as_str() {
        let static_app = cx.app("type").map(|t| t == "static");
        let laravel = cx.app("framework").map(|f| f == "laravel");
        let message = match (method, static_app, laravel) {
            ("static", Some(false), _) => {
                Some("The `static` deploy method is only for static apps.")
            }
            ("compose" | "release_directory", Some(true), _) => {
                Some("A static app deploys with the `static` method.")
            }
            ("release_directory", _, Some(false)) => {
                Some("The `release_directory` method is only for Laravel apps.")
            }
            _ => None,
        };
        if let Some(m) = message {
            cx.hit(file, "/deploy/method", "E008", m);
        }
    }

    // E009: exactly one primary domain. E010: TLS on public staging and production.
    let domains = items(env, "domains");
    if !domains.is_empty() {
        let primaries = domains.iter().filter(|d| d["primary"] == true).count();
        if primaries != 1 {
            cx.hit(
                file,
                "/domains",
                "E009",
                format!("Exactly one domain must be primary; {primaries} are."),
            );
        }
        let kind = env["kind"].as_str().unwrap_or_default();
        if env["proxy"]["tls"] == "none" && matches!(kind, "staging" | "production") {
            cx.hit(
                file,
                "/proxy/tls",
                "E010",
                format!("A {kind} environment with domains must use TLS: `tls: none` would serve them unencrypted."),
            );
        }
    }

    // E011: referenced secrets are declared.
    let mut refs: Vec<(String, &str)> = Vec::new();
    if let Some(s) = env["proxy"]["acme_email_secret"].as_str() {
        refs.push(("/proxy/acme_email_secret".into(), s));
    }
    if let Some(services) = env["services"].as_object() {
        for (key, settings) in services {
            let at = format!("/services/{}", tok(key));
            if let Some(s) = settings["connection_secret"].as_str() {
                refs.push((format!("{at}/connection_secret"), s));
            }
            for field in ["credentials_secret", "endpoint_secret"] {
                if let Some(s) = settings["backup"]["offsite"][field].as_str() {
                    refs.push((format!("{at}/backup/offsite/{field}"), s));
                }
            }
        }
    }
    for (pointer, secret) in refs {
        if !secrets.contains(secret) {
            let declared = env.get("secrets").is_some();
            cx.hit(
                file,
                pointer,
                "E011",
                format!("Secret {secret} is used here but isn't declared in this environment's `secrets`."),
            )
            .fix = Some(if declared {
                json!({ "kind": "add", "pointer": "/secrets/-", "value": { "name": secret } })
            } else {
                json!({ "kind": "add", "pointer": "/secrets", "value": [{ "name": secret }] })
            });
        }
    }

    // E012: key_drift_against names an environment.
    if let Some(other) = env["policies"]["key_drift_against"].as_str()
        && !cx.env_names.contains(other)
    {
        cx.hit(
            file,
            "/policies/key_drift_against",
            "E012",
            format!("`key_drift_against` names environment '{other}', which has no file in `.veltrix/environments/`."),
        );
    }

    // E013: production defaults relaxed.
    if env["kind"] == "production" {
        for (pointer, what) in relaxed(env) {
            cx.hit(
                file,
                pointer,
                "E013",
                format!("This relaxes a production default: {what}."),
            );
        }
    }
}

/// The cycle `name`'s promotion chain runs into, if it comes back to `name`.
fn promotion_cycle(envs: &BTreeMap<&str, &Value>, name: &str) -> Option<Vec<String>> {
    let mut chain = vec![name.to_owned()];
    let mut at = name;
    while let Some(next) = envs
        .get(at)
        .and_then(|e| e["deploy"]["promote_from"].as_str())
    {
        chain.push(next.to_owned());
        if next == name {
            return Some(chain);
        }
        if chain[..chain.len() - 1].iter().any(|c| c == next) {
            // A cycle further on, not through `name`: reported on its own members.
            return None;
        }
        at = next;
    }
    None
}

/// The production defaults an environment relaxes (§5.3.1): (pointer, what).
pub(crate) fn relaxed(env: &Value) -> Vec<(String, String)> {
    let p = &env["policies"];
    let mut out = Vec::new();
    let mut check = |key: &str, weaker: &[&str], what: &str| {
        if let Some(v) = p[key].as_str()
            && weaker.contains(&v)
        {
            out.push((format!("/policies/{key}"), format!("{what} is `{v}`")));
        }
    };
    check("tests_not_run", &["warn", "ignore"], "`tests_not_run`");
    check("tests_failed", &["warn", "ignore"], "`tests_failed`");
    check("audit_not_run", &["ignore"], "`audit_not_run`");
    check("missing_secrets", &["warn", "ignore"], "`missing_secrets`");
    check("key_drift", &["ignore"], "`key_drift`");
    check(
        "destructive_migrations",
        &["warn"],
        "`destructive_migrations`",
    );
    check(
        "unknown_risk_migrations",
        &["warn"],
        "`unknown_risk_migrations`",
    );
    check("unpinned_images", &["warn", "ignore"], "`unpinned_images`");
    check(
        "downtime_restart",
        &["warn", "ignore"],
        "`downtime_restart`",
    );
    if p["require_approval"] == false {
        out.push((
            "/policies/require_approval".into(),
            "deployments don't need approval".into(),
        ));
    }
    if p["vulnerabilities"]["block_at"] == "never" {
        out.push((
            "/policies/vulnerabilities/block_at".into(),
            "critical vulnerabilities don't block".into(),
        ));
    }
    if let Some(d) = p["approval_expires"].as_str()
        && seconds(d).is_some_and(|s| s > 24 * 3600)
    {
        out.push((
            "/policies/approval_expires".into(),
            format!("approvals last {d}, longer than 24h"),
        ));
    }
    if let Some(services) = env["services"].as_object() {
        for (key, s) in services {
            if s["backup"]["before_migrations"] == false {
                out.push((
                    format!("/services/{}/backup/before_migrations", tok(key)),
                    format!("service '{key}' isn't backed up before migrations"),
                ));
            }
        }
    }
    out
}

/// A duration (`1h30m`, §3.5) in seconds.
fn seconds(d: &str) -> Option<u64> {
    let mut total = 0;
    let mut n = String::new();
    for c in d.chars() {
        if c.is_ascii_digit() {
            n.push(c);
        } else {
            let v: u64 = n.parse().ok()?;
            n.clear();
            total += v * match c {
                'h' => 3600,
                'm' => 60,
                's' => 1,
                _ => return None,
            };
        }
    }
    n.is_empty().then_some(total)
}

/// Words in a variable name that mean a secret (E014).
const SECRET_WORDS: &[&str] = &["PASSWORD", "SECRET", "TOKEN", "PRIVATE_KEY", "API_KEY"];

/// Whether a variable looks like a secret (E014): by its name, or a high-entropy value by the
/// limits detect-secrets uses (owner decision 2026-12-09): 20 or more characters, all hex with
/// at least 3.0 bits of entropy per character, or all base64 with at least 4.5.
pub(super) fn looks_secret(name: &str, value: &Value) -> bool {
    let upper = name.to_ascii_uppercase();
    if SECRET_WORDS.iter().any(|w| upper.contains(w)) {
        return true;
    }
    let Some(v) = value.as_str() else {
        return false;
    };
    if v.chars().count() < 20 {
        return false;
    }
    if v.chars().all(|c| c.is_ascii_hexdigit()) {
        let mut e = entropy(v);
        if v.chars().all(|c| c.is_ascii_digit()) {
            // detect-secrets discounts digit-only strings, which are rarely keys.
            e -= 1.2 / (v.len() as f64).log2();
        }
        return e >= 3.0;
    }
    if v.chars()
        .all(|c| c.is_ascii_alphanumeric() || "+/=_-".contains(c))
    {
        return entropy(v) >= 4.5;
    }
    false
}

/// Shannon entropy of `s`, in bits per character.
pub(super) fn entropy(s: &str) -> f64 {
    let mut counts: BTreeMap<char, usize> = BTreeMap::new();
    for c in s.chars() {
        *counts.entry(c).or_default() += 1;
    }
    let n = s.chars().count() as f64;
    counts
        .values()
        .map(|c| {
            let p = *c as f64 / n;
            -p * p.log2()
        })
        .sum()
}
