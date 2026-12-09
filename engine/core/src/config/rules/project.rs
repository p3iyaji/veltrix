//! Project rules (Config Spec §6.2): R001 to R007, on `project.json`.

use std::collections::BTreeSet;

use serde_json::json;

use super::{Cx, PROJECT, items, normalise};

pub(super) fn check(cx: &mut Cx<'_>) {
    let Some(p) = cx.project else { return };
    let procs = &p["processes"];

    // R001: worker and release-task names are unique.
    for (list, what) in [("workers", "worker"), ("release_tasks", "release task")] {
        let mut seen = BTreeSet::new();
        for (i, w) in items(procs, list).iter().enumerate() {
            if let Some(n) = w["name"].as_str()
                && !seen.insert(n)
            {
                cx.hit(
                    PROJECT,
                    format!("/processes/{list}/{i}/name"),
                    "R001",
                    format!("There is already a {what} named '{n}'."),
                );
            }
        }
    }

    // R002: the migration task exists and touches the database. R007: one is named.
    let tool = p["migrations"]["tool"].as_str();
    if let Some(task) = p["migrations"]["release_task"].as_str() {
        let tasks = items(procs, "release_tasks");
        match tasks.iter().position(|t| t["name"] == task) {
            None => {
                cx.hit(
                    PROJECT,
                    "/migrations/release_task",
                    "R002",
                    format!("Migrations run in release task '{task}', but there is no release task with that name."),
                );
            }
            Some(i) if tasks[i]["touches_database"] != true => {
                let pointer = format!("/processes/release_tasks/{i}/touches_database");
                cx.hit(
                    PROJECT,
                    "/migrations/release_task",
                    "R002",
                    format!("Release task '{task}' runs migrations, so it must have `touches_database: true` (that's what makes VELTRIX back up first)."),
                )
                .fix = Some(json!({ "kind": "add", "pointer": pointer, "value": true }));
            }
            Some(_) => {}
        }
    } else if tool.is_some_and(|t| t != "none") {
        cx.hit(
            PROJECT,
            "/migrations",
            "R007",
            "A migration tool is set, but no release task runs it, so migrations would never run. Name the task in `migrations.release_task`.",
        );
    }

    // R003: the language's package manager.
    let language = cx.app("language");
    for (lang, key, name) in [("php", "php", "PHP"), ("node", "node", "Node.js")] {
        if language == Some(lang) && p["package_managers"][key].is_null() {
            let f = cx.hit(
                PROJECT,
                "/package_managers",
                "R003",
                format!("A {name} app needs `package_managers.{key}`."),
            );
            if key == "php" {
                // Composer is the only PHP package manager.
                f.fix = Some(
                    json!({ "kind": "add", "pointer": "/package_managers/php", "value": "composer" }),
                );
            }
        }
    }

    // R004: a frontend build needs Node.
    if !p["build"]["frontend"].is_null() && p["package_managers"]["node"].is_null() {
        cx.hit(
            PROJECT,
            "/build/frontend",
            "R004",
            "The frontend build needs a Node.js package manager in `package_managers.node`.",
        );
    }

    // R005: ssr and static apps have a build script.
    if let Some(t @ ("ssr" | "static")) = cx.app("type")
        && p["build"]["script"].is_null()
    {
        let pointer = if p["build"].is_null() { "" } else { "/build" };
        cx.hit(
            PROJECT,
            pointer,
            "R005",
            format!("An app of type `{t}` needs `build.script`, the script that builds it."),
        );
    }

    // R006: the user's own Dockerfile exists.
    if let (Some(repo), Some(path)) = (cx.ctx.repo, p["build"]["dockerfile"].as_str())
        && path != "generated"
        && let Some(full) = normalise(&cx.root(), path)
        && !repo.exists(&full)
    {
        cx.hit(
            PROJECT,
            "/build/dockerfile",
            "R006",
            format!("The Dockerfile `{path}` doesn't exist in this commit."),
        );
    }
}
