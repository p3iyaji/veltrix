#!/usr/bin/env node
// Validates the .veltrix JSON Schemas (draft 2020-12), checks every example against its
// schema, and checks that the negative suite's structural cases are rejected.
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

const ex = (p) => load(join(examplesDir, p));
console.log("Examples (must pass):");
const examplesDir = join(base, "examples");
for (const f of walk(examplesDir)) {
  const errors = check(kindOf(f), load(f));
  console.log(`  ${errors.length ? "FAIL" : "ok  "} ${relative(base, f)}`);
  for (const e of errors.slice(0, 5)) console.log(`         ${e.instancePath || "/"} ${e.message}`);
  if (errors.length) problems++;
}

// The negative suite (Config Spec §10.3; E13-07): schemas/veltrix/tests/invalid/*.json, each an
// example plus RFC 6902 patches, tagged with the rule or schema keyword it must fail on. The
// engine checks every case gives its rule (engine/core/src/config/rules/tests.rs); Ajv checks
// here that the structural ones (S:<keyword>, and G002's newer schema_version) are rejected by
// the schemas themselves. Cases with raw bytes are about strict reading, which Ajv doesn't do.
const suiteDir = join(base, "..", "tests", "invalid");
const patchDoc = (doc, ops, where) => {
  for (const op of ops) {
    const parts = op.path.split("/").slice(1).map((t) => t.replaceAll("~1", "/").replaceAll("~0", "~"));
    const last = parts.pop();
    let parent = doc;
    for (const t of parts) {
      parent = parent?.[Array.isArray(parent) ? Number(t) : t];
      if (parent === undefined) throw new Error(`${where}: no ${op.path}`);
    }
    if (Array.isArray(parent)) {
      const i = last === "-" ? parent.length : Number(last);
      if (op.op === "add") parent.splice(i, 0, op.value);
      else if (op.op === "replace") parent[i] = op.value;
      else if (op.op === "remove") parent.splice(i, 1);
      else throw new Error(`${where}: unsupported ${op.op}`);
    } else {
      if (op.op !== "add" && !(last in parent)) throw new Error(`${where}: ${op.op} of missing ${op.path}`);
      if (op.op === "remove") delete parent[last];
      else if (op.op === "add" || op.op === "replace") parent[last] = op.value;
      else throw new Error(`${where}: unsupported ${op.op}`);
    }
  }
};
console.log("Negative suite (structural cases must be rejected by the schemas):");
const cases = readdirSync(suiteDir).filter((f) => f.endsWith(".json")).sort();
let structural = 0;
for (const name of cases) {
  const c = load(join(suiteDir, name));
  const tag = `${c.rule}-`.replace(":", "-");
  if (!name.startsWith(tag) || !c.description || !c.base) {
    console.log(`  FAIL ${name}: needs a rule matching its name, a description and a base`);
    problems++;
    continue;
  }
  // Every patch must apply to its example, whatever the rule.
  const docs = {};
  try {
    for (const [file, ops] of Object.entries(c.patch ?? {})) {
      const doc = ex(`${c.base}/${file.replace(/^\.veltrix\//, "")}`);
      patchDoc(doc, ops, name);
      docs[file] = doc;
    }
  } catch (e) {
    console.log(`  FAIL ${name}: ${e.message}`);
    problems++;
    continue;
  }
  if (!(c.rule.startsWith("S:") || c.rule === "G002") || c.raw) continue;
  structural++;
  const rejected = Object.entries(docs).some(([file, doc]) => check(kindOf(file), doc).length > 0);
  console.log(`  ${rejected ? "ok  " : "FAIL"} ${name}${rejected ? "" : " (was accepted)"}`);
  if (!rejected) problems++;
}
console.log(`  ${cases.length} cases, ${structural} checked by the schemas`);

console.log(problems ? `\n${problems} problem(s)` : "\nAll schema checks passed");
process.exit(problems ? 1 : 0);
