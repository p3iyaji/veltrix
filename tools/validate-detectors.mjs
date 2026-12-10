#!/usr/bin/env node
// Validates the discovery detector schema (draft 2020-12) and every pack's detectors against it
// (Discovery Spec §6.1; E14-02). The engine's tests check the rest: anchored patterns, globs,
// pointers, and that every file is embedded.
// Usage: node tools/validate-detectors.mjs
import { readFileSync, readdirSync, existsSync } from "node:fs";
import { join } from "node:path";
import Ajv2020 from "ajv/dist/2020.js";

const load = (p) => JSON.parse(readFileSync(p, "utf8"));
const ajv = new Ajv2020({ strict: true, strictTypes: false, strictRequired: false, allErrors: true });
const validate = ajv.compile(load("schemas/discovery/v1/detector.schema.json"));

let problems = 0;
let count = 0;
const ids = new Map();
for (const pack of readdirSync("packs").sort()) {
  const dir = join("packs", pack, "detectors");
  if (!existsSync(dir)) continue;
  for (const f of readdirSync(dir).sort()) {
    const path = join(dir, f);
    count++;
    let doc;
    try {
      doc = load(path);
    } catch (e) {
      console.log(`  FAIL ${path}: ${e.message}`);
      problems++;
      continue;
    }
    const ok = validate(doc);
    const own = doc.pack === pack && typeof doc.id === "string" && doc.id.startsWith(`${pack}.`);
    const dup = ids.get(doc.id);
    console.log(`  ${ok && own && !dup ? "ok  " : "FAIL"} ${path}`);
    for (const e of (validate.errors ?? []).slice(0, 5)) console.log(`         ${e.instancePath || "/"} ${e.message}`);
    if (!own) console.log(`         pack and id must be "${pack}" and "${pack}.…"`);
    if (dup) console.log(`         id ${doc.id} is also in ${dup}`);
    if (!ok || !own || dup) problems++;
    ids.set(doc.id, path);
  }
}
console.log(problems ? `\n${problems} problem(s) in ${count} detector(s)` : `\nAll ${count} detector(s) valid`);
process.exit(problems ? 1 : 0);
