//! General rules (Config Spec §6.1): G001 and G005. G002 to G004 come from the structural
//! checks ([`super::schema`], [`crate::config::strict_json`]).

use std::collections::BTreeMap;

use serde_json::Value;

use super::{Cx, DEPENDENCIES, PIPELINE, PROJECT, items, normalise, tok};

pub(super) fn check(cx: &mut Cx<'_>, files: &BTreeMap<String, Vec<u8>>) {
    // G005: required files.
    let mut required = vec![PROJECT, DEPENDENCIES];
    if cx.ctx.for_run {
        required.push(PIPELINE);
    }
    for file in required {
        if !files.contains_key(file) {
            let name = file.trim_start_matches(".veltrix/");
            cx.hit(
                file,
                "",
                "G005",
                format!("`{name}` is missing from `.veltrix/`."),
            );
        }
    }

    // G001: paths that leave the repository.
    let root_text = cx
        .project
        .and_then(|p| p["root"].as_str())
        .map(str::to_owned);
    if let Some(r) = &root_text
        && normalise("", r).is_none()
    {
        cx.hit(
            PROJECT,
            "/root",
            "G001",
            format!("The project root `{r}` is outside the repository."),
        );
        return;
    }
    let root = cx.root();
    for (file, pointer, path) in paths(cx) {
        let joined = normalise(&root, &path);
        let escapes = match &joined {
            None => true,
            Some(j) => cx.ctx.repo.is_some_and(|r| r.outside(j)),
        };
        if escapes {
            let how = if joined.is_none() {
                "is outside the repository"
            } else {
                "leads outside the repository through a symbolic link"
            };
            cx.hit(&file, pointer, "G001", format!("The path `{path}` {how}."));
        }
    }
    if let Some(r) = root_text
        && !root.is_empty()
        && cx.ctx.repo.is_some_and(|repo| repo.outside(&root))
    {
        cx.hit(
            PROJECT,
            "/root",
            "G001",
            format!("The project root `{r}` leads outside the repository through a symbolic link."),
        );
    }
}

/// Every path in the files, relative to the project root: (file, pointer, path).
fn paths(cx: &Cx<'_>) -> Vec<(String, String, String)> {
    let mut out = Vec::new();
    let mut add = |file: &str, pointer: String, v: &Value| {
        if let Some(p) = v.as_str() {
            out.push((file.to_owned(), pointer, p.to_owned()));
        }
    };
    if let Some(p) = cx.project {
        if p["build"]["dockerfile"] != "generated" {
            add(
                PROJECT,
                "/build/dockerfile".into(),
                &p["build"]["dockerfile"],
            );
        }
        add(
            PROJECT,
            "/build/static_output".into(),
            &p["build"]["static_output"],
        );
        for (i, m) in items(&p["migrations"], "paths").iter().enumerate() {
            add(PROJECT, format!("/migrations/paths/{i}"), m);
        }
    }
    if let Some(d) = cx.deps
        && let Some(rs) = d["runtimes"].as_object()
    {
        for (id, r) in rs {
            add(
                DEPENDENCIES,
                format!("/runtimes/{}/constraint_source", tok(id)),
                &r["constraint_source"],
            );
        }
    }
    if let Some(pl) = cx.pipeline {
        for (i, s) in items(pl, "stages").iter().enumerate() {
            let at = format!("/stages/{i}");
            add(PIPELINE, format!("{at}/workdir"), &s["workdir"]);
            add(PIPELINE, format!("{at}/output"), &s["output"]);
            add(PIPELINE, format!("{at}/context"), &s["context"]);
            if s["dockerfile"] != "generated" {
                add(PIPELINE, format!("{at}/dockerfile"), &s["dockerfile"]);
            }
            for (j, c) in items(s, "cache").iter().enumerate() {
                add(PIPELINE, format!("{at}/cache/{j}"), c);
            }
            for (j, a) in items(&s["artifacts"], "produces").iter().enumerate() {
                add(
                    PIPELINE,
                    format!("{at}/artifacts/produces/{j}/path"),
                    &a["path"],
                );
            }
        }
    }
    out
}
