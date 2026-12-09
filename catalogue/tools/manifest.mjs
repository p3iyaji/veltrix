#!/usr/bin/env node
// The catalogue bundle's manifest (Catalogue Spec §3, CC1; E12-01): writes manifest.json with the
// SHA-256 of every other file, or checks that a bundle's files match its manifest.
//
//   node catalogue/tools/manifest.mjs write <dir> --version 2026.12.1 --sequence 1 \
//        --published 2026-12-09T10:00:00Z --key-id veltrix-catalogue-2026a [--min-engine 0.1.0]
//   node catalogue/tools/manifest.mjs check <dir>
//
// expires_at is published_at + 90 days (CC10). manifest.json.sig is written by the offline
// signing step (E12-07), not here; it and manifest.json are the only files the manifest doesn't
// list. Files are hashed as bytes, so line endings matter.
import { createHash } from "node:crypto";
import { readFileSync, readdirSync, statSync, writeFileSync } from "node:fs";
import { join, relative, sep } from "node:path";

/** The files every bundle has, in manifest order (schemas/catalogue/v1/manifest.schema.json). */
export const BUNDLE_FILES = [
  "images.json",
  "runtimes/php.json",
  "runtimes/node.json",
  "services/mysql.json",
  "services/mariadb.json",
  "services/postgresql.json",
  "services/redis.json",
  "services/sqlite.json",
  "php-extensions.json",
  "package-managers.json",
  "known-issues.json",
  "revocations.json",
  "NOTICE",
];
const UNLISTED = new Set(["manifest.json", "manifest.json.sig"]);
const DAY = 86_400_000;

export const sha256 = (bytes) => `sha256:${createHash("sha256").update(bytes).digest("hex")}`;

/** Every file under `dir`, relative, with `/` separators. */
export function filesIn(dir) {
  const walk = (d) =>
    readdirSync(d)
      .sort()
      .flatMap((e) => (statSync(join(d, e)).isDirectory() ? walk(join(d, e)) : [join(d, e)]));
  return walk(dir).map((f) => relative(dir, f).split(sep).join("/"));
}

/** Problems with `dir` against its manifest: missing, extra or changed files. Empty when it matches. */
export function check(dir) {
  const manifest = JSON.parse(readFileSync(join(dir, "manifest.json"), "utf8"));
  const listed = manifest.files ?? {};
  const present = filesIn(dir).filter((f) => !UNLISTED.has(f));
  const problems = [];
  for (const f of Object.keys(listed)) {
    if (!present.includes(f)) problems.push(`${f}: listed but missing`);
    else if (sha256(readFileSync(join(dir, f))) !== listed[f]) problems.push(`${f}: hash doesn't match`);
  }
  for (const f of present) if (!(f in listed)) problems.push(`${f}: not in the manifest`);
  return problems;
}

/** The manifest for `dir`'s files. */
export function build(dir, { version, sequence, published, keyId, minEngine = "0.1.0" }) {
  const present = new Set(filesIn(dir));
  const missing = BUNDLE_FILES.filter((f) => !present.has(f));
  if (missing.length) throw new Error(`missing bundle files: ${missing.join(", ")}`);
  const extra = [...present].filter((f) => !UNLISTED.has(f) && !BUNDLE_FILES.includes(f));
  if (extra.length) throw new Error(`files that aren't part of a bundle: ${extra.join(", ")}`);
  const at = new Date(published);
  if (Number.isNaN(at.getTime()) || !published.endsWith("Z")) throw new Error("--published must be a UTC time ending in Z");
  const iso = (d) => d.toISOString().replace(/\.000Z$/, "Z");
  return {
    schema_version: 1,
    version,
    sequence: Number(sequence),
    published_at: iso(at),
    expires_at: iso(new Date(at.getTime() + 90 * DAY)),
    min_engine: minEngine,
    key_id: keyId,
    files: Object.fromEntries(BUNDLE_FILES.map((f) => [f, sha256(readFileSync(join(dir, f)))])),
  };
}

function main(argv) {
  const [command, dir, ...rest] = argv;
  const opts = {};
  for (let i = 0; i < rest.length; i += 2) {
    const key = rest[i]?.replace(/^--/, "").replace(/-([a-z])/g, (_, c) => c.toUpperCase());
    opts[key] = rest[i + 1];
  }
  if (command === "write" && dir) {
    for (const k of ["version", "sequence", "published", "keyId"]) {
      if (!opts[k]) throw new Error(`--${k.replace(/[A-Z]/g, (c) => `-${c.toLowerCase()}`)} is required`);
    }
    writeFileSync(join(dir, "manifest.json"), `${JSON.stringify(build(dir, opts), null, 2)}\n`);
    console.log(`wrote ${join(dir, "manifest.json")}`);
    return 0;
  }
  if (command === "check" && dir) {
    const problems = check(dir);
    for (const p of problems) console.log(`  ${p}`);
    console.log(problems.length ? `${problems.length} problem(s)` : "manifest matches");
    return problems.length ? 1 : 0;
  }
  console.error("usage: manifest.mjs write <dir> --version V --sequence N --published T --key-id K [--min-engine E]\n       manifest.mjs check <dir>");
  return 2;
}

if (import.meta.url === `file://${process.argv[1]}` || process.argv[1]?.endsWith("manifest.mjs")) {
  try {
    process.exit(main(process.argv.slice(2)));
  } catch (e) {
    console.error(e.message);
    process.exit(1);
  }
}
