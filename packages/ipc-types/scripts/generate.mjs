// Bundles schemas/ipc/v1 into one schema, checks it, and generates:
// - packages/ipc-types/bundle.json (the engine validates requests against it; cargo-typify
//   generates the Rust types from it, see `pnpm generate:ipc`),
// - packages/ipc-types/src/generated.ts and src/methods.ts (TypeScript),
// - engine/core/src/ipc/operations.rs (the engine's operation registry, Engine Spec §4.12).
//
// Why a bundle: both generators handle references between files poorly. Each operation file
// `<method>.json` has `$defs.Input` and `$defs.Result`; in the bundle they become
// `<Method>Input` and `<Method>Result` (engine.status → EngineStatusInput), and references
// to common.json / errors.json / events.json point at the bundle's own `$defs`.
//
// Only keywords the engine's validator checks are allowed (KEYWORDS), so a schema can never
// promise a constraint that isn't enforced.
import { readdirSync, readFileSync, writeFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import Ajv2020 from "ajv/dist/2020.js";
import { compile } from "json-schema-to-typescript";

const here = dirname(fileURLToPath(import.meta.url));
const pkg = join(here, "..");
const schemaDir = join(pkg, "..", "..", "schemas", "ipc", "v1");
const SHARED = ["common.json", "errors.json", "events.json"];
const catalogueFile = join(schemaDir, "..", "error-catalogue.json");
const rustRegistry = join(pkg, "..", "..", "engine", "core", "src", "ipc", "operations.rs");

// Keywords the engine's validator (engine/core/src/validate.rs) enforces, plus annotations.
const KEYWORDS = new Set([
  "type", "enum", "const", "properties", "required", "additionalProperties", "items",
  "minItems", "maxItems",
  "minimum", "maximum", "minLength", "maxLength", "anyOf", "$ref",
  "description", "default", "title",
]);
const TOP = new Set(["$schema", "$id", "title", "description", "since", "class", "job",
  "idempotent", "clients", "envelope", "$defs"]);
const CLASSES = ["read", "local-exec", "repo-write", "secret-write", "remote-read",
  "remote-change", "high-risk"];
const CLIENTS = ["desktop", "git-credential", "trigger"];

/** Fails on any keyword outside KEYWORDS, anywhere inside a schema. */
function checkKeywords(node, where) {
  if (Array.isArray(node)) return node.forEach((n, i) => checkKeywords(n, `${where}/${i}`));
  if (!node || typeof node !== "object") return;
  for (const [k, v] of Object.entries(node)) {
    if (!KEYWORDS.has(k)) throw new Error(`${where}: keyword "${k}" isn't checked by the engine's validator`);
    if (k === "properties") {
      for (const [name, sub] of Object.entries(v)) checkKeywords(sub, `${where}/properties/${name}`);
    } else if (k === "items" || k === "additionalProperties") {
      if (typeof v === "object") checkKeywords(v, `${where}/${k}`);
    } else if (k === "anyOf") {
      v.forEach((sub, i) => checkKeywords(sub, `${where}/anyOf/${i}`));
    }
  }
}

const pascal = (method) =>
  method
    .split(/[._]/)
    .map((p) => p.charAt(0).toUpperCase() + p.slice(1))
    .join("");

/** Rewrites `$ref`s: shared files → bundle `$defs`; an operation's own Params/Result → its names. */
function rewrite(node, own) {
  if (Array.isArray(node)) return node.map((n) => rewrite(n, own));
  if (node && typeof node === "object") {
    const out = {};
    for (const [k, v] of Object.entries(node)) {
      if (k === "$ref" && typeof v === "string") {
        const [file, pointer] = v.split("#");
        const name = pointer.replace("/$defs/", "");
        if (file === "" && own) out[k] = `#/$defs/${own[name] ?? name}`;
        else if (file === "" || SHARED.includes(file)) out[k] = `#/$defs/${name}`;
        else throw new Error(`unsupported $ref ${v}`);
      } else {
        out[k] = rewrite(v, own);
      }
    }
    return out;
  }
  return node;
}

const files = readdirSync(schemaDir).filter((f) => f.endsWith(".json")).sort();
const defs = {};
const methods = {};
const add = (name, schema, from) => {
  if (defs[name]) throw new Error(`duplicate definition ${name} (${from})`);
  defs[name] = schema;
};
for (const file of files) {
  const schema = JSON.parse(readFileSync(join(schemaDir, file), "utf8"));
  if (schema.$schema !== "https://json-schema.org/draft/2020-12/schema") {
    throw new Error(`${file}: $schema must be draft 2020-12`);
  }
  for (const [name, def] of Object.entries(schema.$defs ?? {})) checkKeywords(def, `${file}#/$defs/${name}`);
  if (SHARED.includes(file)) {
    for (const [name, def] of Object.entries(schema.$defs ?? {})) add(name, rewrite(def), file);
    continue;
  }
  const method = file.replace(/\.json$/, "");
  for (const k of Object.keys(schema)) if (!TOP.has(k)) throw new Error(`${file}: unknown top-level key "${k}"`);
  if (schema.title !== method) throw new Error(`${file}: title must be "${method}"`);
  if (!/^1\.\d+$/.test(schema.since ?? "")) throw new Error(`${file}: since must be "1.<minor>"`);
  if (!CLASSES.includes(schema.class)) throw new Error(`${file}: class must be one of ${CLASSES}`);
  for (const flag of ["job", "idempotent", "envelope"]) {
    if (typeof schema[flag] !== "boolean") throw new Error(`${file}: ${flag} must be true or false`);
  }
  if (!Array.isArray(schema.clients) || !schema.clients.length || !schema.clients.every((c) => CLIENTS.includes(c))) {
    throw new Error(`${file}: clients must list some of ${CLIENTS}`);
  }
  const keys = Object.keys(schema.$defs ?? {}).sort().join(",");
  if (keys !== "Input,Result") throw new Error(`${file}: $defs must be exactly Input and Result`);
  const own = { Input: `${pascal(method)}Input`, Result: `${pascal(method)}Result` };
  for (const part of ["Input", "Result"]) {
    add(own[part], { ...rewrite(schema.$defs[part], own), description: `${method}: ${part.toLowerCase()}.` }, file);
  }
  methods[method] = {
    since: schema.since,
    class: schema.class,
    job: schema.job,
    idempotent: schema.idempotent,
    clients: schema.clients,
    envelope: schema.envelope,
  };
}

// The error catalogue: every entry valid, and KnownErrorCode generated from its keys.
const catalogue = JSON.parse(readFileSync(catalogueFile, "utf8"));
const codes = Object.keys(catalogue.errors).sort();
for (const code of codes) {
  if (!/^[A-Z]+(_[A-Z0-9]+)+$/.test(code)) throw new Error(`catalogue: bad code ${code}`);
}
add("KnownErrorCode", {
  type: "string",
  enum: codes,
  description: "Every code in schemas/ipc/error-catalogue.json. New codes may appear in a minor version.",
}, "error-catalogue.json");

const bundle = {
  $schema: "https://json-schema.org/draft/2020-12/schema",
  $id: "https://schemas.veltrix.dev/ipc/v1/bundle.json",
  title: "IpcV1",
  description: "Generated from schemas/ipc/v1 by packages/ipc-types/scripts/generate.mjs. Do not edit.",
  $defs: Object.fromEntries(Object.entries(defs).sort(([a], [b]) => a.localeCompare(b))),
};

// Strict validation catches typos in keywords; `since` is ours.
const ajv = new Ajv2020({ strict: true, allErrors: true });
ajv.compile(bundle);
const { $id: _bundleId, ...anonymous } = bundle;
const entry = ajv.compile({ ...anonymous, $ref: "#/$defs/CatalogueEntry" });
for (const code of codes) {
  if (!entry(catalogue.errors[code])) {
    throw new Error(`catalogue ${code}: ${ajv.errorsText(entry.errors)}`);
  }
}

writeFileSync(join(pkg, "bundle.json"), JSON.stringify(bundle, null, 2) + "\n");

// The desktop's error explanations (UX §11.2; E09-10): the catalogue's English title, why
// and fix, keyed by explanation_id, in this package so CI's freshness check covers them (`engine.starting` → errors.engine.starting.title), so the
// UI shows and later translates them like its other messages.
const explanations = {};
for (const code of codes) {
  const { explanation_id: id, title, why, fix } = catalogue.errors[code];
  const [area, name] = id.split(/\.(.*)/s);
  if (!area || !name || explanations[area]?.[name]) throw new Error(`catalogue ${code}: bad or repeated explanation_id ${id}`);
  for (const text of [title, why, fix]) {
    // ICU messages: the catalogue's text must not use ICU syntax.
    if (/[{}#|<>]/.test(text)) throw new Error(`catalogue ${code}: ${JSON.stringify(text)} has ICU syntax`);
  }
  (explanations[area] ??= {})[name] = { title, why, fix };
}
writeFileSync(
  join(pkg, "errors.en.json"),
  JSON.stringify({ errors: explanations }, null, 2) + "\n",
);

const banner = "// Generated from schemas/ipc/v1 by scripts/generate.mjs. Do not edit; run `pnpm generate:ipc`.";
const ts = await compile(bundle, "IpcV1", {
  bannerComment: banner,
  unreachableDefinitions: true,
  additionalProperties: false,
  strictIndexSignatures: true,
  format: true,
});
writeFileSync(join(pkg, "src", "generated.ts"), ts);

const table = Object.entries(methods)
  .map(([m, v]) => `  ${JSON.stringify(m)}: ${JSON.stringify(v)},`)
  .join("\n");
const pairs = Object.keys(methods)
  .map((m) => `  ${JSON.stringify(m)}: { input: ${pascal(m)}Input; result: ${pascal(m)}Result };`)
  .join("\n");
const imports = Object.keys(methods)
  .flatMap((m) => [`${pascal(m)}Input`, `${pascal(m)}Result`])
  .join(",\n  ");
writeFileSync(
  join(pkg, "src", "methods.ts"),
  `${banner}
import type {
  ${imports},
} from "./generated";

/**
 * Every IPC method with a schema: the protocol minor that added it, its permission class,
 * whether it runs as a job, whether it needs an idempotency key, which clients may call it,
 * and whether its params use the {meta, input} envelope (all but engine.hello).
 */
export const METHODS = {
${table}
} as const;

export type Method = keyof typeof METHODS;

/** Input and result types per method. */
export interface MethodTypes {
${pairs}
}
`,
);
const rustClass = (c) => c.split("-").map((p) => p[0].toUpperCase() + p.slice(1)).join("");
const rustClient = { desktop: "Desktop", "git-credential": "GitCredential", trigger: "Trigger" };
const rows = Object.entries(methods)
  .map(
    ([m, v]) => `    Operation {
        method: ${JSON.stringify(m)},
        since: ${JSON.stringify(v.since)},
        class: OperationClass::${rustClass(v.class)},
        job: ${v.job},
        idempotent: ${v.idempotent},
        clients: &[${v.clients.map((c) => `ClientKind::${rustClient[c]}`).join(", ")}],
        envelope: ${v.envelope},
        input: ${JSON.stringify(`${pascal(m)}Input`)},
    },`,
  )
  .join("\n");
writeFileSync(
  rustRegistry,
  `// Generated from schemas/ipc/v1 by packages/ipc-types/scripts/generate.mjs. Do not edit;
// run \`pnpm generate:ipc\`.

use super::handshake::ClientKind;
use crate::registry::{Operation, OperationClass};

/// Every operation with a schema (Engine Spec §4.12). Anything else is rejected.
pub const OPERATIONS: &[Operation] = &[
${rows}
];
`,
);
console.log(
  `ipc-types: ${Object.keys(methods).length} methods, ${Object.keys(defs).length} definitions, ${codes.length} error codes`,
);
