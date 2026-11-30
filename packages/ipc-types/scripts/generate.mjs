// Bundles schemas/ipc/v1 into one schema, checks it, and generates the TypeScript types.
// The Rust types are generated from the same bundle by cargo-typify (see `pnpm generate:ipc`).
//
// Why a bundle: both generators handle references between files poorly. Each operation file
// `<method>.json` has `$defs.Params` and `$defs.Result`; in the bundle they become
// `<Method>Params` and `<Method>Result` (engine.status → EngineStatusParams), and references
// to common.json / errors.json / events.json point at the bundle's own `$defs`.
import { readdirSync, readFileSync, writeFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import Ajv2020 from "ajv/dist/2020.js";
import { compile } from "json-schema-to-typescript";

const here = dirname(fileURLToPath(import.meta.url));
const pkg = join(here, "..");
const schemaDir = join(pkg, "..", "..", "schemas", "ipc", "v1");
const SHARED = ["common.json", "errors.json", "events.json"];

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
  if (SHARED.includes(file)) {
    for (const [name, def] of Object.entries(schema.$defs ?? {})) add(name, rewrite(def), file);
    continue;
  }
  const method = file.replace(/\.json$/, "");
  if (schema.title !== method) throw new Error(`${file}: title must be "${method}"`);
  if (!/^1\.\d+$/.test(schema.since ?? "")) throw new Error(`${file}: since must be "1.<minor>"`);
  const keys = Object.keys(schema.$defs ?? {}).sort().join(",");
  if (keys !== "Params,Result") throw new Error(`${file}: $defs must be exactly Params and Result`);
  const own = { Params: `${pascal(method)}Params`, Result: `${pascal(method)}Result` };
  for (const part of ["Params", "Result"]) {
    add(own[part], { ...rewrite(schema.$defs[part], own), description: `${method}: ${part.toLowerCase()}.` }, file);
  }
  methods[method] = { since: schema.since, description: schema.description };
}

const bundle = {
  $schema: "https://json-schema.org/draft/2020-12/schema",
  $id: "https://schemas.veltrix.dev/ipc/v1/bundle.json",
  title: "IpcV1",
  description: "Generated from schemas/ipc/v1 by packages/ipc-types/scripts/generate.mjs. Do not edit.",
  $defs: Object.fromEntries(Object.entries(defs).sort(([a], [b]) => a.localeCompare(b))),
};

// Strict validation catches typos in keywords; `since` is ours.
const ajv = new Ajv2020({ strict: true, allErrors: true });
ajv.addKeyword("since");
ajv.compile(bundle);

writeFileSync(join(pkg, "bundle.json"), JSON.stringify(bundle, null, 2) + "\n");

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
  .map(([m, v]) => `  ${JSON.stringify(m)}: { since: ${JSON.stringify(v.since)} },`)
  .join("\n");
const pairs = Object.keys(methods)
  .map((m) => `  ${JSON.stringify(m)}: { params: ${pascal(m)}Params; result: ${pascal(m)}Result };`)
  .join("\n");
const imports = Object.keys(methods)
  .flatMap((m) => [`${pascal(m)}Params`, `${pascal(m)}Result`])
  .join(",\n  ");
writeFileSync(
  join(pkg, "src", "methods.ts"),
  `${banner}
import type {
  ${imports},
} from "./generated";

/** Every IPC method with a schema, and the protocol minor that added it. */
export const METHODS = {
${table}
} as const;

export type Method = keyof typeof METHODS;

/** Params and result types per method. */
export interface MethodTypes {
${pairs}
}
`,
);
console.log(`ipc-types: ${Object.keys(methods).length} methods, ${Object.keys(defs).length} definitions`);
