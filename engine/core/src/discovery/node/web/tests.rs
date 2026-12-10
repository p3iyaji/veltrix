use std::collections::BTreeMap;
use std::path::Path;
use std::time::Instant;

use serde_json::{Value, json};

use super::add_standalone;
use crate::discovery::{detectors, run};
use crate::test_support::TempDir;

fn write(root: &Path, path: &str, text: &str) {
    let p = root.join(path);
    std::fs::create_dir_all(p.parent().unwrap()).unwrap();
    std::fs::write(p, text).unwrap();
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

fn app(
    t: &TempDir,
    name: &str,
    deps: &[&str],
    scripts: &[(&str, &str)],
    lock: &str,
) -> std::path::PathBuf {
    let r = t.path().join(name);
    let deps: serde_json::Map<String, Value> =
        deps.iter().map(|d| ((*d).to_owned(), json!("*"))).collect();
    let scripts: serde_json::Map<String, Value> = scripts
        .iter()
        .map(|(k, v)| ((*k).to_owned(), json!(v)))
        .collect();
    write(
        &r,
        "package.json",
        &json!({ "name": name, "dependencies": deps, "scripts": scripts }).to_string(),
    );
    write(&r, lock, "{}");
    r
}

fn web(v: &Value) -> &Value {
    &v["fields"]["processes.web"]
}

#[test]
fn a_plain_node_server_starts_its_file_on_its_port() {
    let t = TempDir::new("web-express");
    let r = app(
        &t,
        "api",
        &["express"],
        &[("start", "node server.js")],
        "package-lock.json",
    );
    write(
        &r,
        "server.js",
        "const app = require('express')();\napp.get('/healthz', (req, res) => res.send('ok'));\napp.listen(process.env.PORT || 8080);\n",
    );
    let v = discover(&r);
    let w = web(&v);
    assert_eq!(
        w["value"],
        json!({ "command": ["node", "server.js"], "port": 8080, "health_check": { "path": "/healthz" } })
    );
    assert_eq!(w["requires_confirmation"], false);
    assert_eq!(w["confidence"], "low", "the port is read from code");
    let files: Vec<&Value> = w["because"]
        .as_array()
        .unwrap()
        .iter()
        .map(|b| &b["source"]["file"])
        .collect();
    assert_eq!(
        files,
        [
            &json!("package.json"),
            &json!("server.js"),
            &json!("server.js")
        ]
    );
    assert!(
        v["fields"].get("build.script").is_none(),
        "no build script, none needed"
    );
}

#[test]
fn nestjs_runs_its_build_and_asks_about_the_port() {
    let t = TempDir::new("web-nest");
    let r = app(
        &t,
        "nest",
        &["@nestjs/core"],
        &[("build", "nest build"), ("start", "nest start")],
        "package-lock.json",
    );
    write(
        &r,
        "src/main.ts",
        "async function bootstrap() {\n  const app = await NestFactory.create(AppModule);\n  await app.listen(process.env.PORT ?? 3001);\n}\n",
    );
    let v = discover(&r);
    assert_eq!(web(&v)["value"]["command"], json!(["node", "dist/main.js"]));
    assert_eq!(web(&v)["value"]["port"], 3001);
    assert_eq!(v["fields"]["build.script"]["value"], "build");

    // Without a port in the code: 3000, asked.
    write(&r, "src/main.ts", "await app.listen(config.port);\n");
    let v = discover(&r);
    assert_eq!(web(&v)["value"]["port"], 3000);
    assert_eq!(web(&v)["requires_confirmation"], true);
    assert!(web(&v)["reasons"][0].as_str().unwrap().contains("3000"));
}

#[test]
fn other_start_scripts_run_through_the_package_manager() {
    let t = TempDir::new("web-pm");
    let r = app(
        &t,
        "fastify",
        &["fastify"],
        &[("start", "tsx src/index.ts")],
        "pnpm-lock.yaml",
    );
    write(
        &r,
        "src/index.ts",
        "fastify.listen({ port: 3000 });\nfastify.get('/health', async () => ({ ok: true }));\n",
    );
    let v = discover(&r);
    assert_eq!(web(&v)["value"]["command"], json!(["pnpm", "run", "start"]));
    assert_eq!(web(&v)["value"]["health_check"]["path"], "/health");
    assert_eq!(web(&v)["confidence"], "medium");
    assert_eq!(web(&v)["requires_confirmation"], true);

    // No start script at all: no command, asked.
    let r = app(&t, "koa", &["koa"], &[], "package-lock.json");
    let v = discover(&r);
    assert!(web(&v)["value"].get("command").is_none());
    assert_eq!(web(&v)["requires_confirmation"], true);
    assert_eq!(web(&v)["value"]["health_check"]["path"], "/");
}

#[test]
fn nextjs_runs_standalone_and_proposes_it() {
    let t = TempDir::new("web-next");
    let r = app(
        &t,
        "next",
        &["next", "react"],
        &[("build", "next build"), ("start", "next start")],
        "package-lock.json",
    );
    let config = "import type { NextConfig } from \"next\";\n\nconst nextConfig: NextConfig = {\n  /* config options here */\n};\n\nexport default nextConfig;\n";
    write(&r, "next.config.ts", config);
    write(
        &r,
        "app/api/health/route.ts",
        "export function GET() { return Response.json({ ok: true }); }\n",
    );
    let v = discover(&r);
    assert_eq!(
        web(&v)["value"],
        json!({ "command": ["node", "server.js"], "port": 3000, "health_check": { "path": "/api/health" } })
    );
    assert_eq!(v["fields"]["build.script"]["value"], "build");
    let c = &v["code_changes"][0];
    assert_eq!(c["id"], "nextjs.standalone");
    assert_eq!(c["file"], "next.config.ts");
    assert!(c["content"].as_str().unwrap().contains(
        "const nextConfig: NextConfig = {\n  output: 'standalone',\n  /* config options here */\n};"
    ));
    assert!(
        v["warnings"]
            .as_array()
            .unwrap()
            .iter()
            .any(|w| w["code"] == "DISCOVERY_NEXT_STANDALONE_MISSING")
    );

    // Once set: nothing proposed.
    write(&r, "next.config.ts", c["content"].as_str().unwrap());
    let v = discover(&r);
    assert_eq!(v["code_changes"], json!([]));
    assert!(
        !v["warnings"]
            .as_array()
            .unwrap()
            .iter()
            .any(|w| w["code"] == "DISCOVERY_NEXT_STANDALONE_MISSING")
    );

    // No next.config: only the warning, with the manual fix.
    std::fs::remove_file(r.join("next.config.ts")).unwrap();
    let v = discover(&r);
    assert_eq!(v["code_changes"], json!([]));
    let w = v["warnings"]
        .as_array()
        .unwrap()
        .iter()
        .find(|w| w["code"] == "DISCOVERY_NEXT_STANDALONE_MISSING")
        .unwrap();
    assert!(
        w["message"]
            .as_str()
            .unwrap()
            .contains("Add output: 'standalone'")
    );
}

#[test]
fn next_config_shapes() {
    assert_eq!(
        add_standalone("module.exports = {\n  reactStrictMode: true,\n}\n").unwrap(),
        "module.exports = {\n  output: 'standalone',\n  reactStrictMode: true,\n}\n"
    );
    assert_eq!(
        add_standalone("/** @type {import('next').NextConfig} */\nconst nextConfig = {};\n\nexport default nextConfig;\n").unwrap(),
        "/** @type {import('next').NextConfig} */\nconst nextConfig = {\n  output: 'standalone',\n};\n\nexport default nextConfig;\n"
    );
    assert_eq!(
        add_standalone("export default {\n  images: { unoptimized: true },\n};\n").unwrap(),
        "export default {\n  output: 'standalone',\n  images: { unoptimized: true },\n};\n"
    );
    // Shapes it doesn't know: a function, an object on one line.
    assert_eq!(
        add_standalone("module.exports = (phase) => ({ reactStrictMode: true });\n"),
        None
    );
    assert_eq!(
        add_standalone("module.exports = { reactStrictMode: true };\n"),
        None
    );
}

#[test]
fn nuxt_runs_its_nitro_server() {
    let t = TempDir::new("web-nuxt");
    let r = app(
        &t,
        "nuxt",
        &["nuxt"],
        &[("build", "nuxt build")],
        "yarn.lock",
    );
    write(
        &r,
        "server/api/health.ts",
        "export default defineEventHandler(() => 'ok');\n",
    );
    let v = discover(&r);
    assert_eq!(
        web(&v)["value"],
        json!({ "command": ["node", ".output/server/index.mjs"], "port": 3000, "health_check": { "path": "/api/health" } })
    );
    assert_eq!(v["code_changes"], json!([]));
}

#[test]
fn static_sites_get_their_output_folder() {
    let t = TempDir::new("web-static");
    for (name, deps, scripts, files, out, asked) in [
        (
            "vite",
            vec!["vite", "react"],
            vec![("build", "vite build")],
            vec![],
            "dist",
            false,
        ),
        (
            "vite-custom",
            vec!["vite", "vue"],
            vec![("build", "vite build")],
            vec![(
                "vite.config.ts",
                "export default defineConfig({\n  build: { outDir: './public-build/' },\n});\n",
            )],
            "public-build",
            true,
        ),
        (
            "astro",
            vec!["astro"],
            vec![("build", "astro build")],
            vec![],
            "dist",
            false,
        ),
        (
            "next-export",
            vec!["next"],
            vec![("build", "next build")],
            vec![(
                "next.config.mjs",
                "const nextConfig = {\n  output: 'export',\n};\nexport default nextConfig;\n",
            )],
            "out",
            false,
        ),
        (
            "nuxt-generate",
            vec!["nuxt"],
            vec![("build", "nuxt generate")],
            vec![],
            ".output/public",
            false,
        ),
        (
            "plain",
            vec![],
            vec![("build", "webpack")],
            vec![("index.html", "<!doctype html>")],
            "dist",
            true,
        ),
    ] {
        let r = app(&t, name, &deps, &scripts, "package-lock.json");
        for (f, text) in files {
            write(&r, f, text);
        }
        let v = discover(&r);
        let o = &v["fields"]["build.static_output"];
        assert_eq!(o["value"], out, "{name}");
        assert_eq!(o["requires_confirmation"], asked, "{name}");
        assert!(
            v["fields"].get("processes.web").is_none(),
            "{name}: static sites have no web process"
        );
        assert_eq!(v["fields"]["build.script"]["value"], "build", "{name}");
        assert_eq!(
            v["code_changes"],
            json!([]),
            "{name}: no standalone for an export"
        );
    }
}
