#!/usr/bin/env node
// Validates the .veltrix JSON Schemas (draft 2020-12), checks every example against its
// schema, and checks that known-bad documents are rejected.
// Usage: node tools/validate-schemas.mjs [schemas/veltrix/v1]
import { readFileSync, readdirSync, statSync } from "node:fs";
import { basename, join, relative, sep } from "node:path";
import Ajv2020 from "ajv/dist/2020.js";
import addFormats from "ajv-formats";

const base = process.argv[2] ?? "schemas/veltrix/v1";
const load = (p) => JSON.parse(readFileSync(p, "utf8"));

// strictTypes and strictRequired are off: they are Ajv style rules (a `type` beside every
// `properties`; `required` only for locally declared properties) that draft 2020-12 does not need.
// Unknown keywords and formats are still errors (strictSchema).
const ajv = new Ajv2020({ strict: true, strictTypes: false, strictRequired: false, allErrors: true });
addFormats(ajv);

const schemaFiles = readdirSync(base).filter((f) => f.endsWith(".schema.json"));
for (const f of schemaFiles) ajv.addSchema(load(join(base, f)), f);
for (const f of schemaFiles) ajv.getSchema(f); // compile all, so schema errors surface now

const kindOf = (path) => {
  if (path.split(sep).includes("environments")) return "environment.schema.json";
  const kinds = {
    "project.json": "project.schema.json",
    "dependencies.json": "dependencies.schema.json",
    "pipeline.json": "pipeline.schema.json",
    "templates.lock": "templates-lock.schema.json",
  };
  const k = kinds[basename(path)];
  if (!k) throw new Error(`no schema mapping for ${path}`);
  return k;
};

const walk = (dir) =>
  readdirSync(dir)
    .sort()
    .flatMap((e) => (statSync(join(dir, e)).isDirectory() ? walk(join(dir, e)) : [join(dir, e)]));

let problems = 0;
const check = (schema, doc) => {
  const validate = ajv.getSchema(schema);
  return validate(doc) ? [] : validate.errors;
};

console.log("Examples (must pass):");
const examplesDir = join(base, "examples");
for (const f of walk(examplesDir)) {
  const errors = check(kindOf(f), load(f));
  console.log(`  ${errors.length ? "FAIL" : "ok  "} ${relative(base, f)}`);
  for (const e of errors.slice(0, 5)) console.log(`         ${e.instancePath || "/"} ${e.message}`);
  if (errors.length) problems++;
}

// Negative cases: each mutation of a valid example must be rejected.
const ex = (p) => load(join(examplesDir, p));
const negative = [
  ["unknown stage field", "pipeline.schema.json", "laravel/pipeline.json", (p) => { p.stages[0].bogus = 1; }],
  ["commands on image_build", "pipeline.schema.json", "laravel/pipeline.json", (p) => { p.stages[4].commands = ["x"]; }],
  ["bad duration", "pipeline.schema.json", "laravel/pipeline.json", (p) => { p.stages[3].timeout = "20 minutes"; }],
  ["remote runner in v1", "pipeline.schema.json", "laravel/pipeline.json", (p) => { p.defaults.runner = "remote"; }],
  ["unknown stage type", "pipeline.schema.json", "laravel/pipeline.json", (p) => { p.stages[1].type = "teleport"; }],
  ["bad cron", "pipeline.schema.json", "laravel/pipeline.json", (p) => { p.triggers.push({ type: "schedule", cron: "every day" }); }],
  ["laravel app typed static", "project.schema.json", "laravel/project.json", (p) => { p.app.type = "static"; }],
  ["server app without web process", "project.schema.json", "laravel/project.json", (p) => { delete p.processes.web; }],
  ["static app with web process", "project.schema.json", "vite-spa/project.json", (p) => { p.processes = { web: { port: 80 } }; }],
  ["command as a string, not argv", "project.schema.json", "laravel/project.json", (p) => { p.processes.workers[0].command = "php artisan queue:work"; }],
  ["production targeting local", "environment.schema.json", "laravel/environments/production.json", (p) => { p.target = "local"; }],
  ["lowercase variable name", "environment.schema.json", "laravel/environments/production.json", (p) => { p.variables.db_host = "x"; }],
  ["secret value in config", "environment.schema.json", "laravel/environments/production.json", (p) => { p.secrets[0].value = "s3cret"; }],
  ["invalid domain", "environment.schema.json", "laravel/environments/production.json", (p) => { p.domains[0].host = "Not A Host"; }],
  ["python runtime in MVP", "dependencies.schema.json", "laravel/dependencies.json", (p) => { p.runtimes.python = { selected: "3.12" }; }],
  ["future schema_version", "project.schema.json", "laravel/project.json", (p) => { p.schema_version = 2; }],
  // The lookahead-free patterns (E13-02) refuse what the old lookaheads refused.
  ["absolute dockerfile path", "project.schema.json", "laravel/project.json", (p) => { p.build.dockerfile = "/etc/Dockerfile"; }],
  ["backslash dockerfile path", "project.schema.json", "laravel/project.json", (p) => { p.build.dockerfile = "\\server\\Dockerfile"; }],
  ["drive-letter dockerfile path", "project.schema.json", "laravel/project.json", (p) => { p.build.dockerfile = "C:Dockerfile"; }],
  ["duration without a number", "pipeline.schema.json", "laravel/pipeline.json", (p) => { p.stages[3].timeout = "h"; }],
  ["duration units twice", "pipeline.schema.json", "laravel/pipeline.json", (p) => { p.stages[3].timeout = "1h1h"; }],
  ["domain over 253 characters", "environment.schema.json", "laravel/environments/production.json", (p) => { p.domains[0].host = ("a".repeat(63) + ".").repeat(3) + "a".repeat(62) + ".com"; }],
];
console.log("Negative cases (must be rejected):");
for (const [name, schema, file, mutate] of negative) {
  const doc = ex(file);
  mutate(doc);
  const rejected = check(schema, doc).length > 0;
  console.log(`  ${rejected ? "ok  " : "FAIL"} ${name}${rejected ? "" : " (was accepted)"}`);
  if (!rejected) problems++;
}

console.log(problems ? `\n${problems} problem(s)` : "\nAll schema checks passed");
process.exit(problems ? 1 : 0);
