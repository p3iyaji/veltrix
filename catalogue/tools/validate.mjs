#!/usr/bin/env node
// Validates the catalogue bundle schemas (draft 2020-12) and a bundle against them (Catalogue
// Spec §3; E12-01): the manifest's hashes, each file's schema, the rules a schema can't express,
// and known-bad bundles that must be rejected.
//
//   node catalogue/tools/validate.mjs [schemas/catalogue/v1] [bundle dir]
//
// The bundle defaults to the schemas' example. The engine's own verification (signature first,
// then the same checks) comes with E12-02.
import { appendFileSync, cpSync, mkdtempSync, readFileSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import Ajv2020 from "ajv/dist/2020.js";
import addFormats from "ajv-formats";
import { BUNDLE_FILES, check as checkManifest } from "./manifest.mjs";

const base = process.argv[2] ?? "schemas/catalogue/v1";
const bundleDir = process.argv[3] ?? join(base, "examples", "bundle");
const load = (p) => JSON.parse(readFileSync(p, "utf8"));

const ajv = new Ajv2020({ strict: true, strictTypes: false, strictRequired: false, allErrors: true });
addFormats(ajv);
const SCHEMAS = [
  "common.schema.json",
  "manifest.schema.json",
  "images.schema.json",
  "runtime.schema.json",
  "service.schema.json",
  "php-extensions.schema.json",
  "package-managers.schema.json",
  "known-issues.schema.json",
  "revocations.schema.json",
];
for (const f of SCHEMAS) ajv.addSchema(load(join(base, f)), f);
for (const f of SCHEMAS) ajv.getSchema(f);

/** The schema each bundle file follows; NOTICE is plain text, covered by its hash only. */
export function schemaOf(file) {
  if (file === "manifest.json") return "manifest.schema.json";
  if (file.startsWith("runtimes/")) return "runtime.schema.json";
  if (file.startsWith("services/")) return "service.schema.json";
  if (file === "NOTICE") return undefined;
  return `${file.replace(/\.json$/, "")}.schema.json`;
}

const schemaErrors = (schema, doc) => {
  const validate = ajv.getSchema(schema);
  return validate(doc) ? [] : validate.errors.map((e) => `${e.instancePath || "/"} ${e.message}`);
};

/**
 * Rules across files that a schema can't express. Each file's `id` matches its name; every
 * image ID used is pinned in images.json; versions and rule IDs are unique; at most one
 * recommended version per runtime, service and package manager.
 */
export function bundleRules(files) {
  const problems = [];
  const images = files["images.json"] ?? {};
  const used = (where, id) => {
    if (id !== undefined && !(id in images)) problems.push(`${where}: ${id} isn't in images.json`);
  };
  const unique = (where, values) => {
    const seen = new Set();
    for (const v of values) {
      if (seen.has(v)) problems.push(`${where}: ${v} appears twice`);
      seen.add(v);
    }
  };
  const oneRecommended = (where, versions) => {
    if (versions.filter((v) => v.recommended).length > 1) problems.push(`${where}: more than one recommended version`);
  };
  for (const [name, doc] of Object.entries(files)) {
    if (!name.startsWith("runtimes/") && !name.startsWith("services/")) continue;
    const expected = name.replace(/^(runtimes|services)\//, "").replace(/\.json$/, "");
    if (doc.id !== expected) problems.push(`${name}: id is ${doc.id}, expected ${expected}`);
    unique(name, doc.versions.map((v) => v.version));
    oneRecommended(name, doc.versions);
    for (const v of doc.versions) {
      for (const id of Object.values(v.images ?? {})) used(`${name} ${v.version}`, id);
      used(`${name} ${v.version}`, v.image);
      used(`${name} ${v.version} backup`, v.backup?.image);
    }
  }
  for (const m of files["package-managers.json"] ?? []) {
    used(`package-managers.json ${m.id}`, m.image);
    oneRecommended(`package-managers.json ${m.id}`, m.versions ?? []);
    unique(`package-managers.json ${m.id}`, (m.versions ?? []).map((v) => v.version));
  }
  unique("package-managers.json", (files["package-managers.json"] ?? []).map((m) => m.id));
  unique("php-extensions.json", (files["php-extensions.json"] ?? []).map((e) => e.name));
  unique("known-issues.json", (files["known-issues.json"] ?? []).map((r) => r.id));
  return problems;
}

/** Everything wrong with the bundle in `files` (parsed JSON by name, plus the manifest). */
export function problemsWith(files) {
  const problems = [];
  for (const [name, doc] of Object.entries(files)) {
    const schema = schemaOf(name);
    if (schema) for (const e of schemaErrors(schema, doc)) problems.push(`${name}: ${e}`);
  }
  if (problems.length === 0) problems.push(...bundleRules(files));
  return problems;
}

const parsed = Object.fromEntries(
  ["manifest.json", ...BUNDLE_FILES.filter((f) => f !== "NOTICE")].map((f) => [f, load(join(bundleDir, f))]),
);
let failures = 0;

console.log(`Bundle ${bundleDir}:`);
const manifestProblems = checkManifest(bundleDir);
console.log(`  ${manifestProblems.length ? "FAIL" : "ok  "} manifest hashes`);
for (const p of manifestProblems) console.log(`         ${p}`);
failures += manifestProblems.length ? 1 : 0;
for (const [name, doc] of Object.entries(parsed)) {
  const errors = schemaErrors(schemaOf(name), doc);
  console.log(`  ${errors.length ? "FAIL" : "ok  "} ${name}`);
  for (const e of errors.slice(0, 5)) console.log(`         ${e}`);
  failures += errors.length ? 1 : 0;
}
const rules = bundleRules(parsed);
console.log(`  ${rules.length ? "FAIL" : "ok  "} rules across files`);
for (const p of rules) console.log(`         ${p}`);
failures += rules.length ? 1 : 0;

// Each mutation of the valid bundle must be rejected.
const negative = [
  ["future schema_version", (b) => { b["manifest.json"].schema_version = 2; }],
  ["manifest without a file's hash", (b) => { delete b["manifest.json"].files["revocations.json"]; }],
  ["manifest with an extra file", (b) => { b["manifest.json"].files["extra.json"] = b["manifest.json"].files["NOTICE"]; }],
  ["bad digest", (b) => { b["images.json"]["catalogue:php-8.4-cli"].index_digest = "sha256:abc"; }],
  ["image without arm64", (b) => { delete b["images.json"]["catalogue:node-24"].platforms["linux/arm64"]; }],
  ["image from an unnamed source", (b) => { b["images.json"]["catalogue:node-24"].source = "someone"; }],
  ["image ID not pinned", (b) => { b["runtimes/php.json"].versions[1].images.cli = "catalogue:php-9.9-cli"; }],
  ["recommended PHP preview", (b) => { Object.assign(b["runtimes/php.json"].versions[1], { status: "preview", recommended: true }); }],
  ["recommended Node current", (b) => { Object.assign(b["runtimes/node.json"].versions[1], { status: "current" }); }],
  ["Node at minor granularity", (b) => { b["runtimes/node.json"].granularity = "minor"; }],
  ["two recommended MySQL versions", (b) => { b["services/mysql.json"].versions[0].recommended = true; b["services/mysql.json"].versions[0].status = "lts"; }],
  ["service file with the wrong id", (b) => { b["services/mariadb.json"].id = "mysql"; }],
  ["duplicate PHP version", (b) => { b["runtimes/php.json"].versions.push(b["runtimes/php.json"].versions[0]); }],
  ["pnpm without integrity", (b) => { delete b["package-managers.json"][2].versions[0].integrity; }],
  ["composer without its image", (b) => { delete b["package-managers.json"][0].image; }],
  ["known issue with an unknown fact", (b) => { b["known-issues.json"][0].when = { weather: "rain" }; }],
  ["known issue with two facts in one object", (b) => { b["known-issues.json"][0].when = { runtime: { id: "php" }, app_type: "server" }; }],
  ["known issue with a bad ID", (b) => { b["known-issues.json"][0].id = "L1-1"; }],
  ["duplicate known-issue ID", (b) => { b["known-issues.json"][1].id = b["known-issues.json"][0].id; }],
  ["revocation of nothing", (b) => { b["revocations.json"].push({ reason: "x", severity: "high" }); }],
  ["revocation with a low severity", (b) => { b["revocations.json"][0].severity = "low"; }],
];
// The negative cases are written against the example bundle's shape; another bundle (a real
// catalogue) gets the positive checks above and the changed-file check below.
const example = process.argv[3] === undefined;
console.log(example ? "Negative cases (must be rejected):" : "Negative cases: run on the example bundle only");
for (const [name, mutate] of example ? negative : []) {
  const bundle = structuredClone(parsed);
  mutate(bundle);
  const rejected = problemsWith(bundle).length > 0;
  console.log(`  ${rejected ? "ok  " : "FAIL"} ${name}${rejected ? "" : " (was accepted)"}`);
  failures += rejected ? 0 : 1;
}

// A file changed after the manifest was written is caught by its hash.
const copy = mkdtempSync(join(tmpdir(), "veltrix-catalogue-"));
try {
  cpSync(bundleDir, copy, { recursive: true });
  appendFileSync(join(copy, "NOTICE"), "changed\n");
  const caught = checkManifest(copy).some((p) => p.startsWith("NOTICE"));
  console.log(`  ${caught ? "ok  " : "FAIL"} a changed file${caught ? "" : " (was accepted)"}`);
  failures += caught ? 0 : 1;
} finally {
  rmSync(copy, { recursive: true, force: true });
}

console.log(failures ? `\n${failures} problem(s)` : "\nAll catalogue checks passed");
process.exit(failures ? 1 : 0);
