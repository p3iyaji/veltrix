//! Pipeline rules (Config Spec §6.5): P001 to P023, on `pipeline.json`.

use std::collections::{BTreeMap, BTreeSet};

use serde_json::{Value, json};

use super::{Cx, PIPELINE, items, tok};

/// Stage types that run commands in a container.
const CONTAINER: &[&str] = &[
    "dependency_install",
    "static_analysis",
    "test",
    "vulnerability_audit",
    "custom",
    "static_build",
];
/// Stage types that build the release.
const BUILD: &[&str] = &["image_build", "static_build"];

/// The stages and their graph.
struct Graph<'a> {
    stages: &'a [Value],
    /// Stage id → its first index.
    index: BTreeMap<&'a str, usize>,
    /// The stages each depends on directly, by index.
    parents: Vec<Vec<usize>>,
}

impl<'a> Graph<'a> {
    fn new(stages: &'a [Value]) -> Self {
        let mut index = BTreeMap::new();
        for (i, s) in stages.iter().enumerate() {
            if let Some(id) = s["id"].as_str() {
                index.entry(id).or_insert(i);
            }
        }
        let parents = stages
            .iter()
            .map(|s| {
                items(s, "depends_on")
                    .iter()
                    .filter_map(|d| index.get(d.as_str()?).copied())
                    .collect()
            })
            .collect();
        Self {
            stages,
            index,
            parents,
        }
    }

    fn id(&self, i: usize) -> &'a str {
        self.stages[i]["id"].as_str().unwrap_or_default()
    }

    fn kind(&self, i: usize) -> &'a str {
        self.stages[i]["type"].as_str().unwrap_or_default()
    }

    /// The stages `i` depends on directly, by index.
    fn parents(&self, i: usize) -> Vec<usize> {
        self.parents[i].clone()
    }

    /// Every stage `i` depends on, directly or not (not `i` itself, even in a cycle).
    fn ancestors(&self, i: usize) -> BTreeSet<usize> {
        let mut seen = BTreeSet::new();
        let mut todo = self.parents(i);
        while let Some(j) = todo.pop() {
            if j != i && seen.insert(j) {
                todo.extend(self.parents(j));
            }
        }
        seen
    }

    /// Dependency cycles, at most one through each stage, as stage indexes from a stage back to
    /// it. A shortest path back is searched from each stage in turn (breadth-first, so the work
    /// stays bounded however tangled the graph).
    fn cycles(&self) -> Vec<Vec<usize>> {
        let mut found: Vec<Vec<usize>> = Vec::new();
        let mut in_cycle: BTreeSet<usize> = BTreeSet::new();
        for start in 0..self.stages.len() {
            if in_cycle.contains(&start) {
                continue;
            }
            // Breadth-first over dependencies; `via[j]` is the stage that reached `j`.
            let mut via: BTreeMap<usize, usize> = BTreeMap::new();
            let mut queue = std::collections::VecDeque::from([start]);
            let mut closed = false;
            while let Some(j) = queue.pop_front() {
                for k in self.parents(j) {
                    if k == start {
                        via.insert(start, j);
                        closed = true;
                        break;
                    }
                    if let std::collections::btree_map::Entry::Vacant(e) = via.entry(k) {
                        e.insert(j);
                        queue.push_back(k);
                    }
                }
                if closed {
                    break;
                }
            }
            if !closed {
                continue;
            }
            // Walk back from `start` to itself: start → … (each depends on the next).
            let mut back = vec![start];
            let mut at = via.get(&start).copied().unwrap_or(start);
            while at != start {
                back.push(at);
                at = via.get(&at).copied().unwrap_or(start);
            }
            back.push(start);
            // `back` lists dependents first; turn it so each stage depends on the next.
            back.reverse();
            in_cycle.extend(back.iter().copied());
            found.push(back);
        }
        found
    }
}

/// A stage secret's name: `"NAME"` or `{ "name": "NAME" }`.
fn secret_name(v: &Value) -> Option<&str> {
    v.as_str().or_else(|| v["name"].as_str())
}

/// A path for overlap checks: no `./`, no trailing `/`.
fn clean(p: &str) -> String {
    p.split('/')
        .filter(|s| !s.is_empty() && *s != ".")
        .collect::<Vec<_>>()
        .join("/")
}

pub(super) fn check(cx: &mut Cx<'_>) {
    let Some(pl) = cx.pipeline else { return };
    let stages = items(pl, "stages");
    let g = Graph::new(stages);
    let declared: BTreeSet<&str> = items(pl, "secrets")
        .iter()
        .filter_map(|s| s["name"].as_str())
        .collect();
    let has_secrets = pl.get("secrets").is_some();
    let static_app = cx.app("type").map(|t| t == "static");
    let inferable = match (cx.app("language"), cx.deps) {
        (Some(lang), Some(d)) => !d["runtimes"][lang].is_null(),
        _ => true,
    };
    let mut deployed: BTreeMap<&str, usize> = BTreeMap::new();

    for (i, s) in stages.iter().enumerate() {
        let at = format!("/stages/{i}");
        let id = g.id(i);
        let kind = g.kind(i);

        // P001: stage ids unique.
        if g.index.get(id) != Some(&i) {
            cx.hit(
                PIPELINE,
                format!("{at}/id"),
                "P001",
                format!("There is already a stage with id '{id}'."),
            );
        }

        // P002: dependencies exist.
        for (j, d) in items(s, "depends_on").iter().enumerate() {
            if let Some(d) = d.as_str()
                && !g.index.contains_key(d)
            {
                cx.hit(
                    PIPELINE,
                    format!("{at}/depends_on/{j}"),
                    "P002",
                    format!("Stage '{id}' depends on '{d}', but there is no stage with that id."),
                );
            }
        }

        let ancestors = g.ancestors(i);
        let builds: Vec<usize> = ancestors
            .iter()
            .copied()
            .filter(|a| BUILD.contains(&g.kind(*a)))
            .collect();

        if CONTAINER.contains(&kind) {
            // P004: an image to run in.
            if s["image"].is_null() && pl["defaults"]["image"].is_null() && !inferable {
                cx.hit(
                    PIPELINE,
                    at.clone(),
                    "P004",
                    format!("Stage '{id}' has no image: set `image`, or `defaults.image` for the pipeline."),
                );
            }

            // P005: service names unique within the stage.
            let mut names = BTreeSet::new();
            for (j, svc) in items(s, "services").iter().enumerate() {
                if let Some(n) = svc["name"].as_str()
                    && !names.insert(n)
                {
                    cx.hit(
                        PIPELINE,
                        format!("{at}/services/{j}/name"),
                        "P005",
                        format!("Stage '{id}' already has a service named '{n}'."),
                    );
                }
            }

            // P006: cache paths don't overlap.
            let caches: Vec<String> = items(s, "cache")
                .iter()
                .filter_map(|c| c.as_str().map(clean))
                .collect();
            for (j, c) in caches.iter().enumerate() {
                if let Some(other) = caches[..j].iter().find(|o| {
                    *o == c
                        || c.starts_with(&format!("{o}/"))
                        || o.starts_with(&format!("{c}/"))
                        || o.is_empty()
                        || c.is_empty()
                }) {
                    cx.hit(
                        PIPELINE,
                        format!("{at}/cache/{j}"),
                        "P006",
                        format!("Cache path `{c}` overlaps `{other}`: one is inside the other."),
                    );
                }
            }

            // P007: a name is env or secret, not both.
            let stage_secrets: BTreeSet<&str> =
                items(s, "secrets").iter().filter_map(secret_name).collect();
            if let Some(env) = s["env"].as_object() {
                for key in env.keys() {
                    if stage_secrets.contains(key.as_str()) {
                        cx.hit(
                            PIPELINE,
                            format!("{at}/env/{}", tok(key)),
                            "P007",
                            format!("{key} is both an `env` value and a secret of stage '{id}'. Keep it in one place."),
                        );
                    }
                }
            }

            // P008: consumed artefacts come from an ancestor.
            let produced: BTreeSet<String> = ancestors
                .iter()
                .flat_map(|a| items(&stages[*a]["artifacts"], "produces"))
                .filter_map(|p| p.as_str().or_else(|| p["name"].as_str()).map(str::to_owned))
                .collect();
            for (j, c) in items(&s["artifacts"], "consumes").iter().enumerate() {
                if let Some(c) = c.as_str()
                    && !produced.contains(c)
                {
                    cx.hit(
                        PIPELINE,
                        format!("{at}/artifacts/consumes/{j}"),
                        "P008",
                        format!("Stage '{id}' uses artefact '{c}', but no stage it depends on produces it."),
                    );
                }
            }
        }

        // P010: stage secrets are declared at the top.
        let mut used: Vec<(String, &str)> = items(s, "secrets")
            .iter()
            .enumerate()
            .filter_map(|(j, v)| Some((format!("{at}/secrets/{j}"), secret_name(v)?)))
            .collect();
        used.extend(
            items(s, "build_secrets")
                .iter()
                .enumerate()
                .filter_map(|(j, v)| Some((format!("{at}/build_secrets/{j}"), v.as_str()?))),
        );
        for (pointer, name) in used {
            if !declared.contains(name) {
                cx.hit(
                    PIPELINE,
                    pointer,
                    "P010",
                    format!("Stage '{id}' uses secret {name}, which isn't declared in the pipeline's secrets."),
                )
                .fix = Some(if has_secrets {
                    json!({ "kind": "add", "pointer": "/secrets/-", "value": { "name": name } })
                } else {
                    json!({ "kind": "add", "pointer": "/secrets", "value": [{ "name": name }] })
                });
            }
        }

        // P016: the build fits the app.
        match (kind, static_app) {
            ("static_build", Some(false)) => {
                cx.hit(
                    PIPELINE,
                    format!("{at}/type"),
                    "P016",
                    "A `static_build` stage is only for static apps; this app builds an image (`image_build`).",
                );
            }
            ("image_build", Some(true)) => {
                cx.hit(
                    PIPELINE,
                    format!("{at}/type"),
                    "P016",
                    "A static app has no image: build it with a `static_build` stage.",
                );
            }
            _ => {}
        }

        // P017: one approval in the MVP.
        if let Some(n) = s["approval"]["required"].as_u64()
            && n > 1
        {
            cx.hit(
                PIPELINE,
                format!("{at}/approval/required"),
                "P017",
                format!("Stage '{id}' asks for {n} approvals; this version of VELTRIX has one user, so it can be 1 at most."),
            );
        }

        // P019: a stage that widens its default network (Engine Spec §11.2; E18-01, owner
        // decision 2026-12-14: any stage may, with a warning).
        if let Some(job) = crate::runtime::profile::JobType::of_stage(kind)
            && let Some(asked) = s["network"]
                .as_str()
                .and_then(crate::runtime::profile::NetworkKind::parse)
            && asked > job.default_network()
        {
            let reach = match asked {
                crate::runtime::profile::NetworkKind::Egress => "can reach the internet",
                _ => "can reach the run's service containers",
            };
            cx.hit(
                PIPELINE,
                format!("{at}/network"),
                "P019",
                format!(
                    "Stage '{id}' {reach} (`network: {}`; the default for {kind} stages is {}).",
                    asked.as_str(),
                    job.default_network().as_str()
                ),
            );
        }

        if kind == "deployment" {
            deploy(cx, &g, i, &builds, &mut deployed);
        }

        // P022: level 2 targets are in the catalogue.
        if kind == "compatibility_check"
            && s["level"] == 2
            && let Some(bundle) = cx.ctx.catalogue.and_then(|c| c.named.as_ref())
            && let Some(targets) = s["targets"].as_object()
        {
            for (rt, v) in targets {
                if let Some(v) = v.as_str()
                    && bundle
                        .line_of(rt, v)
                        .and_then(|l| bundle.line(rt, &l))
                        .is_none()
                {
                    cx.hit(
                        PIPELINE,
                        format!("{at}/targets/{}", tok(rt)),
                        "P022",
                        format!("Target {rt} {v} isn't in catalogue {}.", bundle.version),
                    );
                }
            }
        }
    }

    // P003: dependency cycles.
    for cycle in g.cycles() {
        let names: Vec<&str> = cycle.iter().map(|i| g.id(*i)).collect();
        cx.hit(
            PIPELINE,
            format!("/stages/{}/depends_on", cycle[0]),
            "P003",
            format!(
                "Stages depend on each other in a circle: {}.",
                names.join(" → ")
            ),
        );
    }

    // P020: images from the catalogue or pinned by digest.
    let mut images: Vec<(String, &str)> = Vec::new();
    if let Some(img) = pl["defaults"]["image"].as_str() {
        images.push(("/defaults/image".into(), img));
    }
    for (i, s) in stages.iter().enumerate() {
        if let Some(img) = s["image"].as_str() {
            images.push((format!("/stages/{i}/image"), img));
        }
        for (j, svc) in items(s, "services").iter().enumerate() {
            if let Some(img) = svc["image"].as_str() {
                images.push((format!("/stages/{i}/services/{j}/image"), img));
            }
        }
    }
    for (pointer, img) in images {
        if !img.starts_with("catalogue:") && !img.contains("@sha256:") {
            cx.hit(
                PIPELINE,
                pointer,
                "P020",
                format!("Image `{img}` isn't from the catalogue and isn't pinned by digest, so it can change under you. Production deployments block on this by default."),
            );
        }
    }

    // P023: schedules' cron expressions are valid (E23-04).
    for (i, t) in items(pl, "triggers").iter().enumerate() {
        if t["type"] == "schedule"
            && let Some(cron) = t["cron"].as_str()
            && let Err(why) = crate::pipeline::cron::Cron::parse(cron)
        {
            cx.hit(
                PIPELINE,
                format!("/triggers/{i}/cron"),
                "P023",
                format!("The schedule `{cron}` isn't valid: {why}."),
            );
        }
    }

    // P021: branch filters match a branch.
    if let Some(branches) = cx.ctx.branches {
        for (i, t) in items(pl, "triggers").iter().enumerate() {
            if !matches!(t["type"].as_str(), Some("git_poll" | "git_hook")) {
                continue;
            }
            for (j, b) in items(t, "branches").iter().enumerate() {
                if let Some(pattern) = b.as_str()
                    && !branches.iter().any(|name| glob(pattern, name))
                {
                    cx.hit(
                        PIPELINE,
                        format!("/triggers/{i}/branches/{j}"),
                        "P021",
                        format!("The branch filter `{pattern}` matches no branch in the repository, so this trigger never fires."),
                    );
                }
            }
        }
    }
}

/// Rules for deployment stage `i`: P009, P011 to P015, P018.
fn deploy<'a>(
    cx: &mut Cx<'_>,
    g: &Graph<'a>,
    i: usize,
    builds: &[usize],
    deployed: &mut BTreeMap<&'a str, usize>,
) {
    let s = &g.stages[i];
    let at = format!("/stages/{i}");
    let id = g.id(i);
    let ancestors = g.ancestors(i);

    // P009, P011, P013: which build it releases.
    if let Some(from) = s["release_from"].as_str() {
        let ok = g
            .index
            .get(from)
            .is_some_and(|j| ancestors.contains(j) && BUILD.contains(&g.kind(*j)));
        if !ok {
            cx.hit(
                PIPELINE,
                format!("{at}/release_from"),
                "P009",
                format!("`release_from` must name an `image_build` or `static_build` stage that '{id}' depends on; '{from}' isn't one."),
            );
        }
    } else if builds.len() > 1 {
        let names: Vec<&str> = builds.iter().map(|b| g.id(*b)).collect();
        cx.hit(
            PIPELINE,
            at.clone(),
            "P013",
            format!("Stage '{id}' comes after several builds ({}): say which one it deploys with `release_from`.", names.join(", ")),
        );
    }
    if builds.is_empty() {
        cx.hit(
            PIPELINE,
            at.clone(),
            "P011",
            format!("Deployment '{id}' has nothing to deploy: it must come after an `image_build` or `static_build` stage."),
        );
    }

    if let Some(env) = s["environment"].as_str() {
        // P012: the environment has a file.
        if !cx.env_names.contains(env) {
            cx.hit(
                PIPELINE,
                format!("{at}/environment"),
                "P012",
                format!("Deployment '{id}' targets environment '{env}', which has no file in `.veltrix/environments/`."),
            );
        }
        // P015: one deployment per environment.
        if let Some(first) = deployed.get(env) {
            cx.hit(
                PIPELINE,
                format!("{at}/environment"),
                "P015",
                format!("Stage '{}' already deploys to '{env}'.", g.id(*first)),
            );
        } else {
            deployed.insert(env, i);
        }
        // P014: the promotion source is deployed earlier in the run.
        if let Some(from) = cx
            .envs
            .get(env)
            .and_then(|e| e["deploy"]["promote_from"].as_str())
        {
            let earlier = ancestors
                .iter()
                .any(|a| g.kind(*a) == "deployment" && g.stages[*a]["environment"] == from);
            if !earlier {
                cx.hit(
                    PIPELINE,
                    format!("{at}/environment"),
                    "P014",
                    format!("'{env}' only accepts releases already deployed to '{from}', and this pipeline doesn't deploy to '{from}' first. It will fail readiness unless an earlier run did."),
                );
            }
        }
    }

    // P018: deployments run only after success.
    if let Some(status @ ("on_failure" | "always")) = s["when"]["status"].as_str() {
        cx.hit(
            PIPELINE,
            format!("{at}/when/status"),
            "P018",
            format!("Deployment '{id}' runs `{status}`: a deployment may only run when everything before it succeeded."),
        );
    }
}

/// Whether branch `name` matches `pattern`: `*` matches within one `/`-separated part, `**` any
/// number of parts, `?` one character.
pub(super) fn glob(pattern: &str, name: &str) -> bool {
    fn go(p: &[char], n: &[char]) -> bool {
        match p.first() {
            None => n.is_empty(),
            Some('*') if p.get(1) == Some(&'*') => (0..=n.len()).any(|k| go(&p[2..], &n[k..])),
            Some('*') => {
                let mut k = 0;
                loop {
                    if go(&p[1..], &n[k..]) {
                        return true;
                    }
                    if k == n.len() || n[k] == '/' {
                        return false;
                    }
                    k += 1;
                }
            }
            Some('?') => n.first().is_some_and(|c| *c != '/') && go(&p[1..], &n[1..]),
            Some(c) => n.first() == Some(c) && go(&p[1..], &n[1..]),
        }
    }
    let p: Vec<char> = pattern.chars().collect();
    let n: Vec<char> = name.chars().collect();
    go(&p, &n)
}
