#!/usr/bin/env node
// The release SBOM (PRD §18.2; E10-05): one CycloneDX 1.5 JSON per platform, listing what that
// platform's release ships (owner decisions 2026-12-07):
// - the Rust crates compiled into the desktop app and the engine for <target>, from
//   cargo-cyclonedx (pinned; normal dependencies only, filtered to the target);
// - the npm packages the UI's production dependencies resolve to (pnpm's lockfile), with
//   their licences. Some are build-time only (Vue's compiler), so the list is a superset of
//   what the bundled UI contains.
//
//   node tools/release/sbom.mjs --target aarch64-apple-darwin --version 0.2.0 --out out/x.cdx.json
//
// Needs `cargo cyclonedx` (cargo install --locked cargo-cyclonedx@0.5.10) and pnpm.
import { execFileSync } from "node:child_process";
import { randomUUID } from "node:crypto";
import { readFileSync, rmSync, writeFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const root = join(dirname(fileURLToPath(import.meta.url)), "..", "..");
const arg = (name) => {
  const i = process.argv.indexOf(`--${name}`);
  return i >= 0 ? process.argv[i + 1] : undefined;
};
const target = arg("target");
const version = arg("version");
const out = arg("out");
if (!target || !version || !out) {
  console.error("usage: node tools/release/sbom.mjs --target <triple> --version <version> --out <file>");
  process.exit(2);
}

// On Windows, pnpm is pnpm.cmd, which only runs through a shell (none of the arguments needs quoting).
const run = (cmd, args) =>
  execFileSync(cmd, args, { cwd: root, encoding: "utf8", stdio: ["ignore", "pipe", "inherit"], shell: process.platform === "win32" });

// The Rust side: one SBOM per shipped binary, for this target. One run over the workspace writes
// <binary>_bin.cdx.json next to each binary's manifest; they're read, then removed.
const RUST = [
  join(root, "apps/desktop/src-tauri/veltrix-desktop_bin.cdx.json"),
  join(root, "engine/core/veltrix-engine_bin.cdx.json"),
];
const cargoVersion = run("cargo", ["cyclonedx", "--version"]).trim();
let rust;
try {
  run("cargo", [
    "cyclonedx", "--manifest-path", "Cargo.toml", "--format", "json", "--spec-version", "1.5",
    "--describe", "binaries", "--target", target, "--no-build-deps", "--quiet",
  ]);
  rust = RUST.map((path) => JSON.parse(readFileSync(path, "utf8")));
} finally {
  for (const path of RUST) rmSync(path, { force: true });
}

// The npm side: the UI's production dependencies, with their licences.
const licences = JSON.parse(run("pnpm", ["--filter", "@veltrix/desktop", "licenses", "list", "--prod", "--json"]));
const npm = [];
for (const [license, packages] of Object.entries(licences)) {
  for (const p of packages) {
    for (const v of p.versions) {
      npm.push({
        type: "library",
        "bom-ref": `pkg:npm/${p.name}@${v}`,
        name: p.name,
        version: v,
        purl: `pkg:npm/${p.name.startsWith("@") ? p.name.replace("@", "%40") : p.name}@${v}`,
        licenses: [{ expression: license }],
      });
    }
  }
}

// Merge: the release is the top-level component; the two binaries and the npm packages are its
// parts; crates shared by both binaries appear once.
const top = { type: "application", "bom-ref": `veltrix@${version}`, name: "VELTRIX", version, licenses: [{ expression: "Apache-2.0" }] };
const components = new Map();
const dependencies = new Map();
const add = (c) => components.has(c["bom-ref"]) || components.set(c["bom-ref"], c);
const depend = (ref, on) => {
  const set = dependencies.get(ref) ?? new Set();
  for (const d of on) set.add(d);
  dependencies.set(ref, set);
};
for (const bom of rust) {
  const app = bom.metadata.component;
  add({ ...app, version });
  depend(top["bom-ref"], [app["bom-ref"]]);
  for (const c of bom.components ?? []) add(c);
  for (const d of bom.dependencies ?? []) depend(d.ref, d.dependsOn ?? []);
}
for (const c of npm) add(c);
depend(top["bom-ref"], npm.map((c) => c["bom-ref"]));

const sbom = {
  bomFormat: "CycloneDX",
  specVersion: "1.5",
  serialNumber: `urn:uuid:${randomUUID()}`,
  version: 1,
  metadata: {
    timestamp: new Date().toISOString(),
    tools: {
      components: [
        { type: "application", name: "cargo-cyclonedx", version: cargoVersion.replace(/^cargo-cyclonedx\s+/, "") },
        { type: "application", name: "veltrix tools/release/sbom.mjs", version },
      ],
    },
    component: top,
    properties: [{ name: "veltrix:target", value: target }],
  },
  components: [...components.values()],
  dependencies: [...dependencies.entries()].map(([ref, on]) => ({ ref, dependsOn: [...on] })),
};
writeFileSync(out, JSON.stringify(sbom, null, 2) + "\n");
const crates = sbom.components.filter((c) => c.purl?.startsWith("pkg:cargo/")).length;
console.log(`ok: ${out}: ${crates} crates and ${npm.length} npm packages for ${target}`);
