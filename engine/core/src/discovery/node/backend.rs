//! Workers, scheduling, migrations and services for Node.js apps (Discovery Spec §10.5–§10.6;
//! E16-04, owner decision 2026-12-10), from the `nodejs.backend` detector's `signal.node.*`
//! facts.
//!
//! - **Workers:** a queue library (`bullmq`, `bull`, `bee-queue`, `agenda`, `graphile-worker`,
//!   `pg-boss`) proposes one worker, `worker`, running the first script named `worker`, `queue`,
//!   `jobs` or `*:worker` through the package manager, else with no command (required). Always
//!   confirmed.
//! - **Scheduling:** `node-cron`, `cron` and `@nestjs/schedule` run inside the app process: a
//!   note, and no scheduler.
//! - **Migrations:** the first of Prisma, Drizzle, Knex, Sequelize and TypeORM found proposes
//!   `migrations` and a `migrate` release task (`<pm-exec> prisma migrate deploy`, …; TypeORM
//!   runs its `migration:run` script, or has no command and is required). Node migrations are
//!   always "risk unknown, review required" (FR-27), so both are asked.
//! - **Services** (§10.6, owner decision): the database from Prisma's `provider`, else
//!   `DATABASE_URL`'s scheme in `.env.example` (only the scheme is read), else a driver
//!   (`pg`, `mysql2`, `better-sqlite3`, …); Redis from `ioredis`/`redis` or a Redis-backed queue
//!   (`bullmq`, `bull`, `bee-queue`). The same shape as Laravel's (E15-02); always confirmed.

use serde_json::{Value, json};

use super::super::detectors::{Confidence, Fact};
use super::super::resolve::{Field, Profile, Provenance, Source};

fn signal<'a>(facts: &'a [Fact], key: &str) -> Vec<&'a Fact> {
    let k = format!("signal.node.{key}");
    facts.iter().filter(|f| f.fact == k).collect()
}

fn source(f: &Fact) -> Source {
    Source {
        file: f.file.clone(),
        pointer: f.pointer.clone(),
        line: f.line,
        detector: f.detector.clone(),
    }
}

fn asked(value: Value, sources: Vec<Source>, reason: &str) -> Field {
    Field {
        value: Some(value),
        provenance: Provenance::Inferred,
        confidence: Confidence::Medium,
        sources,
        candidates: Vec::new(),
        requires_confirmation: true,
        reasons: vec![reason.to_owned()],
    }
}

/// How the package manager runs a dependency's binary.
fn exec(pm: &str) -> Vec<&'static str> {
    match pm {
        "pnpm" => vec!["pnpm", "exec"],
        "yarn" => vec!["yarn"],
        _ => vec!["npx", "--no-install"],
    }
}

fn argv(parts: &[&str]) -> Value {
    json!(parts)
}

/// Adds workers, migrations, release tasks, services and scheduling notes for a Node.js app.
pub fn propose(facts: &[Fact], p: &mut Profile) {
    let language = p
        .fields
        .get("app.language")
        .and_then(|f| f.value.as_ref())
        .and_then(Value::as_str);
    if language != Some("node") {
        return;
    }
    let pm = p
        .fields
        .get("package_managers.node")
        .and_then(|f| f.value.as_ref())
        .and_then(Value::as_str)
        .unwrap_or("npm")
        .to_owned();

    // Workers.
    let queues = signal(facts, "queue");
    if !queues.is_empty() && !p.fields.contains_key("processes.workers") {
        let scripts = signal(facts, "worker_scripts");
        let script = scripts.first().and_then(|f| {
            let list: Vec<&str> = f
                .value
                .as_array()?
                .iter()
                .filter_map(Value::as_str)
                .collect();
            // `worker`, `queue`, `jobs`, then the first `*:worker`.
            ["worker", "queue", "jobs"]
                .iter()
                .find(|n| list.contains(n))
                .copied()
                .or_else(|| list.iter().find(|s| s.ends_with(":worker")).copied())
                .map(str::to_owned)
        });
        let mut sources: Vec<Source> = queues.iter().map(|f| source(f)).collect();
        sources.extend(scripts.iter().map(|f| source(f)));
        let (worker, reason) = match &script {
            Some(s) => (
                json!({ "name": "worker", "command": [pm, "run", s], "count": 1 }),
                "a queue library is used: confirm the worker's command",
            ),
            None => (
                json!({ "name": "worker", "count": 1 }),
                "a queue library is used, but no worker script was found: enter the worker's command",
            ),
        };
        p.fields.insert(
            "processes.workers".into(),
            asked(json!([worker]), sources, reason),
        );
    }

    // Scheduling inside the app.
    for f in signal(facts, "cron") {
        if let Some(lib) = f.value.as_str() {
            p.notes.push(format!(
                "Scheduling with {lib} runs inside the app process, so no separate scheduler is proposed."
            ));
        }
    }

    // Migrations: the first tool found.
    let tools = ["prisma", "drizzle", "knex", "sequelize", "typeorm"];
    let found: Vec<&str> = tools
        .iter()
        .copied()
        .filter(|t| !signal(facts, &format!("migrate.{t}")).is_empty())
        .collect();
    if let Some(tool) = found.first().copied()
        && !p.fields.contains_key("migrations")
    {
        let e = exec(&pm);
        let with = |rest: &[&str]| -> Value {
            let mut v: Vec<&str> = e.clone();
            v.extend_from_slice(rest);
            argv(&v)
        };
        let (command, paths): (Option<Value>, Value) = match tool {
            "prisma" => (
                Some(with(&["prisma", "migrate", "deploy"])),
                json!(["prisma/migrations"]),
            ),
            "drizzle" => (Some(with(&["drizzle-kit", "migrate"])), json!(["drizzle"])),
            "knex" => (
                Some(with(&["knex", "migrate:latest"])),
                json!(["migrations"]),
            ),
            "sequelize" => (
                Some(with(&["sequelize-cli", "db:migrate"])),
                json!(["migrations"]),
            ),
            _ => {
                let script = signal(facts, "typeorm.scripts")
                    .first()
                    .and_then(|f| f.value.as_array()?.first()?.as_str().map(str::to_owned));
                (script.map(|s| json!([pm, "run", s])), json!([]))
            }
        };
        let mut sources: Vec<Source> = signal(facts, &format!("migrate.{tool}"))
            .iter()
            .map(|f| source(f))
            .collect();
        if tool == "typeorm" {
            sources.extend(signal(facts, "typeorm.scripts").iter().map(|f| source(f)));
        }
        let mut reason = "Node.js migrations can't be checked for destructive changes: review them before each release".to_owned();
        if found.len() > 1 {
            reason.push_str(&format!(" (also found: {})", found[1..].join(", ")));
        }
        let mut migrations = json!({ "tool": tool, "release_task": "migrate" });
        if paths.as_array().is_some_and(|a| !a.is_empty()) {
            migrations["paths"] = paths;
        }
        p.fields.insert(
            "migrations".into(),
            asked(migrations, sources.clone(), &reason),
        );
        let mut task = json!({ "name": "migrate", "touches_database": true });
        let task_reason = match command {
            Some(c) => {
                task["command"] = c;
                reason.clone()
            }
            None => "TypeORM has no migration:run script, so its data source is unknown: enter the migration command".to_owned(),
        };
        if !p.fields.contains_key("processes.release_tasks") {
            p.fields.insert(
                "processes.release_tasks".into(),
                asked(json!([task]), sources, &task_reason),
            );
        }
    }

    // Services (§10.6).
    if p.fields.contains_key("services") {
        return;
    }
    let mut services = Vec::new();
    let mut sources = Vec::new();
    let provider = signal(facts, "prisma.provider");
    let url = signal(facts, "database_url");
    let drivers = signal(facts, "driver");
    let engine = |s: &str| -> Option<&'static str> {
        Some(match s {
            "postgresql" | "postgres" | "cockroachdb" => "postgresql",
            "mysql" => "mysql",
            "mariadb" => "mariadb",
            "sqlite" | "file" => "sqlite",
            _ => return None,
        })
    };
    let database = provider
        .iter()
        .chain(url.iter())
        .chain(drivers.iter())
        .find_map(|f| engine(f.value.as_str()?).map(|e| (e, *f)));
    if let Some((e, f)) = database {
        sources.push(source(f));
        let (name, managed) = match e {
            "postgresql" => ("postgres", true),
            "sqlite" => ("sqlite", false),
            other => (other, true),
        };
        services.push(
            json!({ "name": name, "engine": e, "role": "primary_database", "managed": managed }),
        );
    }
    let redis_queue: Vec<&Fact> = signal(facts, "queue")
        .into_iter()
        .filter(|f| matches!(f.value.as_str(), Some("bullmq" | "bull" | "bee-queue")))
        .collect();
    let redis = signal(facts, "redis");
    if !redis_queue.is_empty() || !redis.is_empty() {
        sources.extend(redis_queue.iter().chain(redis.iter()).map(|f| source(f)));
        let role = if redis_queue.is_empty() {
            "cache"
        } else {
            "queue"
        };
        services.push(json!({ "name": "redis", "engine": "redis", "role": role, "managed": true }));
    }
    if !services.is_empty() {
        p.fields.insert(
            "services".into(),
            asked(
                json!(services),
                sources,
                "services are inferred from the code's dependencies and settings: confirm them",
            ),
        );
    }
}

#[cfg(test)]
mod tests;
