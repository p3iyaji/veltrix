//! The Laravel pack's resolver (Discovery Spec §9.2, §9.3; E15-02, owner decision 2026-12-10).
//!
//! Turns the Laravel detectors' facts (E15-01) into proposed process and service fields, in
//! the shapes `project.json` and `dependencies.json` take, each with its evidence and whether
//! it needs confirming (§9.2's table). The files themselves are assembled from these fields
//! once the Node package manager and the catalogue are known (E17-03).
//!
//! - `processes.web`: the template's port 8080; health `/up` (Laravel ≥ 11), else `/`, which
//!   needs confirming.
//! - `processes.workers`: `horizon`, or `queue` (`queue:work` on the `*_QUEUE` queue or
//!   `default`, 3 tries, an hour at most); confirmed.
//! - `processes.scheduler`: `schedule:work` as a process; confirmed.
//! - `processes.release_tasks`: `migrate --force`, touching the database; confirmed when a
//!   database is configured.
//! - `migrations`: Laravel's, run by `migrate`, from `database/migrations`.
//! - `services`: the database (managed MySQL, MariaDB or PostgreSQL; SQLite unmanaged, on a
//!   volume) and Redis (its role from the queue connection); always confirmed. Versions come
//!   from the catalogue.
//! - `php_extensions`: every extension required, locked or implied (the database's driver, and
//!   `redis` for phpredis).
//! - **Octane** gives a warning: the MVP templates serve Laravel with PHP-FPM.
//! - **`php artisan optimize`** isn't a release task: the generated image runs it at each
//!   process's start (spike S10; Catalogue Spec §17.1, E15-04), because a one-off container
//!   can't share its caches.

use std::collections::BTreeSet;

use serde_json::{Value, json};

use super::detectors::Confidence;
use super::resolve::{Field, Profile, Provenance, Source};

/// The port the generated image serves on (template).
pub const WEB_PORT: u16 = 8080;

fn value<'a>(p: &'a Profile, key: &str) -> Option<&'a Value> {
    p.fields.get(key).and_then(|f| f.value.as_ref())
}

fn sources(p: &Profile, keys: &[&str]) -> Vec<Source> {
    keys.iter()
        .filter_map(|k| p.fields.get(*k))
        .flat_map(|f| f.sources.iter().cloned())
        .collect()
}

fn proposed(value: Value, sources: Vec<Source>, confirm: Option<&str>) -> Field {
    Field {
        value: Some(value),
        provenance: Provenance::Inferred,
        confidence: if confirm.is_some() {
            Confidence::Medium
        } else {
            Confidence::High
        },
        sources,
        candidates: Vec::new(),
        requires_confirmation: confirm.is_some(),
        reasons: confirm.map(|r| vec![r.to_owned()]).unwrap_or_default(),
    }
}

/// Laravel's database driver as a VELTRIX service.
fn database(driver: &str) -> Option<Value> {
    Some(match driver {
        "mysql" => {
            json!({ "name": "mysql", "engine": "mysql", "role": "primary_database", "managed": true })
        }
        "mariadb" => {
            json!({ "name": "mariadb", "engine": "mariadb", "role": "primary_database", "managed": true })
        }
        "pgsql" => {
            json!({ "name": "postgres", "engine": "postgresql", "role": "primary_database", "managed": true })
        }
        "sqlite" => {
            json!({ "name": "sqlite", "engine": "sqlite", "role": "primary_database", "managed": false })
        }
        _ => return None,
    })
}

/// Adds the Laravel proposals to `p`, a resolved profile whose framework is Laravel.
pub fn propose(p: &mut Profile) {
    // Web.
    let health = value(p, "web.health_path")
        .and_then(Value::as_str)
        .map(str::to_owned);
    let web =
        json!({ "port": WEB_PORT, "health_check": { "path": health.as_deref().unwrap_or("/") } });
    let confirm_web = health.is_none().then_some(
        "no health route was found (Laravel before 11 has no /up), so the health check uses /",
    );
    let mut f = proposed(web, sources(p, &["web.health_path"]), confirm_web);
    f.provenance = if health.is_some() {
        Provenance::Inferred
    } else {
        Provenance::Default
    };
    p.fields.insert("processes.web".into(), f);

    // Workers.
    let horizon = value(p, "processes.workers.horizon") == Some(&Value::Bool(true));
    let queue = value(p, "processes.workers.queue") == Some(&Value::Bool(true));
    let names: Vec<String> = value(p, "queue.names")
        .and_then(Value::as_str)
        .map(|s| {
            s.split(',')
                .map(str::trim)
                .filter(|q| !q.is_empty())
                .map(str::to_owned)
                .collect()
        })
        .filter(|v: &Vec<String>| !v.is_empty())
        .unwrap_or_else(|| vec!["default".to_owned()]);
    let worker = if horizon {
        Some((
            json!([{ "name": "horizon", "command": ["php", "artisan", "horizon"], "count": 1 }]),
            sources(p, &["processes.workers.horizon"]),
        ))
    } else if queue {
        Some((
            json!([{
                "name": "queue",
                "command": ["php", "artisan", "queue:work", format!("--queue={}", names.join(",")), "--tries=3", "--max-time=3600"],
                "count": 1,
                "queues": names,
            }]),
            sources(
                p,
                &["processes.workers.queue", "queue.connection", "queue.names"],
            ),
        ))
    } else {
        None
    };
    p.fields.remove("processes.workers.horizon");
    p.fields.remove("processes.workers.queue");
    if let Some((w, s)) = worker {
        p.fields.insert(
            "processes.workers".into(),
            proposed(
                w,
                s,
                Some("a background worker runs in production: confirm it's wanted"),
            ),
        );
    }

    // Scheduler.
    if let Some(sched) = p.fields.remove("processes.scheduler")
        && sched.value == Some(Value::Bool(true))
    {
        p.fields.insert(
            "processes.scheduler".into(),
            proposed(
                json!({ "mode": "process", "command": ["php", "artisan", "schedule:work"] }),
                sched.sources,
                Some("the scheduler runs in production: confirm it's wanted"),
            ),
        );
    }

    // Migrations and the release task that runs them.
    let has_db = value(p, "services.primary_database").is_some()
        || p.fields
            .get("services.primary_database")
            .is_some_and(|f| !f.candidates.is_empty());
    if value(p, "migrations.tool").and_then(Value::as_str) == Some("laravel") {
        let src = sources(p, &["migrations.tool"]);
        p.fields.insert(
            "processes.release_tasks".into(),
            proposed(
                json!([{ "name": "migrate", "command": ["php", "artisan", "migrate", "--force"], "touches_database": true }]),
                src.clone(),
                has_db.then_some("migrations change the production database on every release: confirm"),
            ),
        );
        p.fields.insert(
            "migrations".into(),
            proposed(
                json!({ "tool": "laravel", "release_task": "migrate", "paths": ["database/migrations"] }),
                src,
                None,
            ),
        );
    }

    // Services: the database and Redis. Versions come from the catalogue.
    let mut services = Vec::new();
    if let Some(db) = value(p, "services.primary_database")
        .and_then(Value::as_str)
        .and_then(database)
    {
        services.push(db);
    }
    if value(p, "services.redis") == Some(&Value::Bool(true)) {
        let role = if value(p, "queue.connection").and_then(Value::as_str) == Some("redis") {
            "queue"
        } else {
            "cache"
        };
        services.push(json!({ "name": "redis", "engine": "redis", "role": role, "managed": true }));
    }
    if !services.is_empty() {
        p.fields.insert(
            "services".into(),
            proposed(
                Value::Array(services),
                sources(p, &["services.primary_database", "services.redis", "queue.connection"]),
                Some("services run next to the app in production, and their data lives there: confirm"),
            ),
        );
    }

    // Every PHP extension the app needs.
    let mut exts = BTreeSet::new();
    for k in [
        "php.extensions.required",
        "php.extensions.locked",
        "php.extensions.implied",
        "php.extensions.redis",
    ] {
        for e in value(p, k).and_then(Value::as_array).into_iter().flatten() {
            if let Some(e) = e.as_str() {
                exts.insert(e.to_owned());
            }
        }
    }
    if !exts.is_empty() {
        let src = sources(
            p,
            &[
                "php.extensions.required",
                "php.extensions.locked",
                "php.extensions.implied",
                "php.extensions.redis",
            ],
        );
        p.fields
            .insert("php_extensions".into(), proposed(json!(exts), src, None));
    }

    // Octane: installed, but not what the templates run.
    if value(p, "runtime.octane") == Some(&Value::Bool(true)) {
        p.warnings.push((
            "DISCOVERY_OCTANE_UNSUPPORTED".into(),
            "Laravel Octane is installed, but VELTRIX's templates serve Laravel with PHP-FPM: the app runs without Octane.".into(),
        ));
    }
}
