// Generates types for the .veltrix/ configuration files from schemas/veltrix/v1 (E13-02; owner
// decision 2026-12-09):
// - bundle.json: the six schema files as one document, references rewritten to its $defs.
// - src/generated.ts: TypeScript, from bundle.json (json-schema-to-typescript).
// - types.bundle.json: a shape-only copy for cargo-typify, which can't read the real schemas.
//   `allOf` parts are merged into one object, `unevaluatedProperties: false` becomes
//   `additionalProperties: false`, validation-only keywords (patterns, lengths, `if`/`then`,
//   `not`…) are dropped, and `anyOf` is read as `oneOf`. Validation always uses the real
//   schemas (engine/core/src/config/schema.rs); these types only describe the shape.
// `pnpm generate:config` then runs cargo-typify on types.bundle.json into
// engine/core/src/config/types.rs.
import { readFileSync, writeFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import { compile } from "json-schema-to-typescript";

const here = dirname(fileURLToPath(import.meta.url));
const pkg = join(here, "..");
const schemaDir = join(pkg, "..", "..", "schemas", "veltrix", "v1");

/** Each schema file and the name its root (and the prefix its definitions) gets. */
const FILES = {
  "common.schema.json": "Common",
  "project.schema.json": "Project",
  "dependencies.schema.json": "Dependencies",
  "pipeline.schema.json": "Pipeline",
  "environment.schema.json": "Environment",
  "templates-lock.schema.json": "TemplatesLock",
};
const ROOTS = Object.values(FILES).filter((n) => n !== "Common");

const pascal = (s) => s.replace(/(^|[_-])([a-z0-9])/g, (_, __, c) => c.toUpperCase());

/** `value` with every $ref pointing into the bundle's $defs. */
function rewrite(value, current) {
  if (Array.isArray(value)) return value.map((v) => rewrite(v, current));
  if (value === null || typeof value !== "object") return value;
  const out = {};
  for (const [k, v] of Object.entries(value)) {
    if (k === "$ref" && typeof v === "string") {
      const [file, fragment = ""] = v.split("#");
      const owner = FILES[file || current];
      if (!owner) throw new Error(`unknown reference ${v} in ${current}`);
      out.$ref = fragment.startsWith("/$defs/")
        ? `#/$defs/${owner}${pascal(fragment.slice(7))}`
        : `#/$defs/${owner}`;
    } else {
      out[k] = rewrite(v, current);
    }
  }
  return out;
}

const bundle = { $schema: "https://json-schema.org/draft/2020-12/schema", $defs: {} };
for (const [file, name] of Object.entries(FILES)) {
  const schema = JSON.parse(readFileSync(join(schemaDir, file), "utf8"));
  for (const [k, v] of Object.entries(schema.$defs ?? {})) bundle.$defs[`${name}${pascal(k)}`] = rewrite(v, file);
  if (name !== "Common") {
    // Without the title, the TypeScript type is named after the definition (Project, …).
    const { $schema, $id, $defs, title, ...root } = schema;
    bundle.$defs[name] = rewrite(root, file);
  }
}
writeFileSync(join(pkg, "bundle.json"), `${JSON.stringify(bundle, null, 2)}\n`);

// TypeScript, from the real bundle.
const tsRoot = {
  ...bundle,
  title: "VeltrixConfigFiles",
  type: "object",
  additionalProperties: false,
  properties: Object.fromEntries(ROOTS.map((n) => [n, { $ref: `#/$defs/${n}` }])),
};
const ts = await compile(tsRoot, "VeltrixConfigFiles", {
  bannerComment:
    "// Generated from schemas/veltrix/v1 by packages/config-types/scripts/generate.mjs. Do not edit.",
  additionalProperties: false,
  unreachableDefinitions: true,
  format: true,
});
writeFileSync(join(pkg, "src", "generated.ts"), ts);

// The shape-only bundle for cargo-typify.
const VALIDATION = new Set([
  "pattern", "minLength", "maxLength", "format", "minimum", "maximum", "exclusiveMinimum",
  "exclusiveMaximum", "minItems", "maxItems", "uniqueItems", "propertyNames", "minProperties",
  "maxProperties", "not", "if", "then", "else",
]);
const defOf = (ref) => bundle.$defs[ref.split("/").pop()];
function shape(value) {
  if (Array.isArray(value)) return value.map(shape);
  if (value === null || typeof value !== "object") return value;
  let out = {};
  for (const [k, v] of Object.entries(value)) if (!VALIDATION.has(k)) out[k] = shape(v);
  if (out.allOf) {
    const properties = {};
    const required = new Set(out.required ?? []);
    for (const part of out.allOf) {
      const p = part.$ref && Object.keys(part).length === 1 ? shape(defOf(part.$ref)) : part;
      Object.assign(properties, p.properties ?? {});
      for (const r of p.required ?? []) required.add(r);
    }
    Object.assign(properties, out.properties ?? {});
    delete out.allOf;
    out = { ...out, type: "object", properties, required: [...required].sort() };
  }
  if (out.unevaluatedProperties === false) {
    delete out.unevaluatedProperties;
    out.additionalProperties = false;
  }
  for (const comb of ["anyOf", "oneOf"]) {
    if (!out[comb]) continue;
    // Options that only constrained (now empty) carry no shape.
    const options = out[comb].filter((o) => Object.keys(o).some((k) => k !== "description"));
    delete out[comb];
    if (options.length) out.oneOf = options;
  }
  return out;
}
writeFileSync(join(pkg, "types.bundle.json"), `${JSON.stringify(shape(bundle), null, 2)}\n`);
console.log(`config-types: ${Object.keys(bundle.$defs).length} definitions`);
