#!/usr/bin/env node
// Builds an unsigned catalogue bundle from catalogue/sources and upstream data (Catalogue Spec
// §7.2 steps 1–4; E12-10).
//
//   node catalogue/tools/refresh.mjs --version 2026.12.1 --sequence 1 \
//        --published 2026-12-26T10:00:00Z --as-of 2027-01-01 [--out catalogue/bundles/2026.12.1]
//
// 1. Lifecycle: endoflife.date for every runtime and service, cross-checked with php.net's
//    supported versions and the Node.js release schedule; any difference stops the refresh.
// 2. Images: each tag resolved to its index and per-platform digests (registry.mjs); a line's
//    newest patch falls back to the newest tag the registry has, if the image lags upstream.
// 3. Packages: pnpm and Yarn versions with their npm integrity.
// 4. Writes the bundle files and manifest.json (key veltrix-catalogue-2026a), ready to review
//    and sign offline. Statuses are computed for --as-of.
// PHP's bundled extensions come from catalogue/sources/php-bundled.json (written by smoke.mjs).
import { mkdirSync, readFileSync, writeFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import { build } from "./manifest.mjs";
import { resolve, tags } from "./registry.mjs";

const root = join(dirname(fileURLToPath(import.meta.url)), "..");
const UA = "veltrix-catalogue-refresh";
const KEY_ID = "veltrix-catalogue-2026a";

const opts = {};
for (let i = 2; i < process.argv.length; i += 2) opts[process.argv[i].replace(/^--/, "")] = process.argv[i + 1];
for (const k of ["version", "sequence", "published", "as-of"]) {
  if (!opts[k]) {
    console.error(`--${k} is required`);
    process.exit(2);
  }
}
const asOf = opts["as-of"];
const out = opts.out ?? join(root, "bundles", opts.version);
const sources = JSON.parse(readFileSync(join(root, "sources/catalogue.json"), "utf8"));
const read = (f) => JSON.parse(readFileSync(join(root, "sources", f), "utf8"));

async function getJson(url) {
  const res = await fetch(url, { headers: { "User-Agent": UA } });
  if (!res.ok) throw new Error(`${url}: HTTP ${res.status}`);
  return res.json();
}

/** endoflife.date cycles by name. */
async function lifecycle(product) {
  const rows = await getJson(`https://endoflife.date/api/${product}.json`);
  return new Map(rows.map((r) => [String(r.cycle), r]));
}

const date = (v) => (typeof v === "string" ? v : null);
const before = (a, b) => a !== null && a < b;
const cmpVersion = (a, b) => {
  const x = a.split(/[.-]/).map(Number);
  const y = b.split(/[.-]/).map(Number);
  for (let i = 0; i < Math.max(x.length, y.length); i++) if ((x[i] ?? 0) !== (y[i] ?? 0)) return (x[i] ?? 0) - (y[i] ?? 0);
  return 0;
};

const images = {};
const problems = [];

/** Pins `id` to `ref`; returns false if the tag doesn't exist. */
async function pin(id, ref, source = "docker-official-image") {
  const r = await resolve(ref);
  if (!r) return false;
  images[id] = { ref, index_digest: r.index_digest, platforms: r.platforms, source, sbom: r.sbom === "available" ? "available" : "unavailable" };
  return true;
}

/** The newest patch of `line` that `repo` has a tag for, as `tag(patch)`, at most `latest`. */
async function newestTagged(repo, line, latest, tag) {
  const all = new Set(await tags(repo));
  const prefix = `${line}.`;
  const patches = [...all]
    .map((t) => /^(\d+(?:\.\d+)+)/.exec(t)?.[1])
    .filter((v) => v && (v === line || v.startsWith(prefix)) && cmpVersion(v, latest) <= 0 && all.has(tag(v)))
    .sort(cmpVersion);
  return patches.pop();
}

async function phpRuntime() {
  const eol = await lifecycle("php");
  const active = await getJson("https://www.php.net/releases/active.php");
  const official = new Map(Object.values(active).flatMap((m) => Object.entries(m).map(([k, v]) => [k, v.version])));
  const bundled = read("php-bundled.json");
  const s = sources.php;
  const versions = [];
  for (const line of s.lines) {
    const c = eol.get(line);
    if (!c) throw new Error(`php ${line}: not on endoflife.date`);
    if (official.has(line) && official.get(line) !== c.latest) {
      problems.push(`php ${line}: php.net says ${official.get(line)}, endoflife.date says ${c.latest}`);
    }
    if (!official.has(line) && !before(date(c.eol), asOf)) problems.push(`php ${line}: php.net doesn't list it as supported`);
    const tag = (v, variant) => `${v}-${variant}-${s.debian}`;
    let patch = c.latest;
    if (!(await resolve(`docker.io/library/php:${tag(patch, "cli")}`))) {
      patch = await newestTagged("library/php", line, c.latest, (v) => tag(v, "cli"));
      if (!patch) throw new Error(`php ${line}: no ${s.debian} image`);
      console.error(`php ${line}: image lags upstream, using ${patch}`);
    }
    const ids = {};
    for (const variant of s.variants) {
      const id = `catalogue:php-${line}-${variant}`;
      if (!(await pin(id, `docker.io/library/php:${tag(patch, variant)}`))) throw new Error(`${id}: tag missing`);
      ids[variant] = id;
    }
    if (s.frankenphp.includes(line)) {
      const id = `catalogue:frankenphp-1-php${line}`;
      if (await pin(id, `docker.io/dunglas/frankenphp:1-php${line}-${s.debian}`, "upstream:dunglas/frankenphp")) ids.frankenphp = id;
      else console.error(`php ${line}: no FrankenPHP image`);
    }
    const support = date(c.support);
    const end = date(c.eol);
    const status = (s.status ?? {})[line] ?? (asOf < c.releaseDate ? "preview" : !before(support, asOf) ? "active" : !before(end, asOf) ? "security" : "eol");
    if (!bundled[line]) throw new Error(`php ${line}: no bundled extensions in php-bundled.json (run smoke.mjs)`);
    versions.push({
      version: line,
      latest_patch: patch,
      status,
      released: c.releaseDate,
      ...(support ? { active_until: support } : {}),
      eol: end,
      recommended: line === s.recommended,
      images: { cli: ids.cli, fpm: ids.fpm, ...(ids.frankenphp ? { frankenphp: ids.frankenphp } : {}), apache: ids.apache },
      bundled_extensions: bundled[line],
      notes: s.notes[line] ?? [],
    });
  }
  return { id: "php", granularity: "minor", constraint_syntax: "composer", versions };
}

async function nodeRuntime() {
  const eol = await lifecycle("nodejs");
  const schedule = await getJson("https://raw.githubusercontent.com/nodejs/Release/main/schedule.json");
  const s = sources.node;
  const versions = [];
  for (const line of s.lines) {
    const c = eol.get(line);
    const plan = schedule[`v${line}`];
    if (!c || !plan) throw new Error(`node ${line}: missing upstream data`);
    if (plan.end !== c.eol) problems.push(`node ${line}: end ${plan.end} (schedule) vs ${c.eol} (endoflife.date)`);
    if ((plan.lts ?? false) !== (c.lts || false)) problems.push(`node ${line}: LTS ${plan.lts} vs ${c.lts}`);
    const tag = (v) => `${v}-${s.debian}-slim`;
    let patch = c.latest;
    if (!(await pin(`catalogue:node-${line}`, `docker.io/library/node:${tag(patch)}`))) {
      patch = await newestTagged("library/node", line, c.latest, tag);
      if (!patch || !(await pin(`catalogue:node-${line}`, `docker.io/library/node:${tag(patch)}`))) throw new Error(`node ${line}: no image`);
      console.error(`node ${line}: image lags upstream, using ${patch}`);
    }
    const status = before(plan.end, asOf)
      ? "eol"
      : !plan.lts || asOf < plan.lts
        ? "current"
        : asOf < plan.maintenance
          ? "active_lts"
          : "maintenance_lts";
    versions.push({
      version: line,
      latest_patch: patch,
      ...(plan.codename ? { codename: plan.codename } : {}),
      status,
      released: plan.start,
      eol: plan.end,
      recommended: line === s.recommended,
      images: { runtime: `catalogue:node-${line}` },
      corepack: Number(line) < 25,
      notes: s.notes[line] ?? [],
    });
  }
  return { id: "node", granularity: "major", constraint_syntax: "npm", versions };
}

async function service(id) {
  const s = sources.services[id];
  const eol = await lifecycle(s.endoflife ?? id);
  const repo = `library/${s.image ?? id}`;
  const versions = [];
  for (const [line, upgradeFrom] of Object.entries(s.lines)) {
    const c = eol.get(line);
    if (!c) throw new Error(`${id} ${line}: not on endoflife.date`);
    const tag = (v) => s.tag.replace("{latest}", v);
    const imageId = `catalogue:${id}-${line}`;
    let patch = String(c.latest);
    if (!(await pin(imageId, `docker.io/${repo}:${tag(patch)}`))) {
      patch = await newestTagged(repo, line, patch, tag);
      if (!patch || !(await pin(imageId, `docker.io/${repo}:${tag(patch)}`))) throw new Error(`${id} ${line}: no image`);
      console.error(`${id} ${line}: image lags upstream, using ${patch}`);
    }
    const end = date(c.eol);
    const status = before(end, asOf)
      ? "eol"
      : id === "postgresql" || id === "redis"
        ? "supported"
        : c.lts
          ? "lts"
          : "innovation";
    versions.push({
      version: line,
      status,
      eol: end,
      recommended: line === s.recommended,
      image: imageId,
      client_in_image: s.client_in_image,
      ...(s.backup ? { backup: s.backup } : {}),
      health: s.health,
      ...(s.env ? { env: s.env } : {}),
      upgrade_from: upgradeFrom,
      licence_note: s.licence_notes?.[line] ?? s.licence_note ?? null,
    });
  }
  const family = { mysql: "mysql", mariadb: "mysql", postgresql: "postgresql", redis: "redis" }[id];
  const granularity = id === "postgresql" ? "major" : "minor";
  return { id, granularity, engine_family: family, versions };
}

async function tools() {
  for (const [id, t] of Object.entries(sources.tools)) {
    const re = new RegExp(t.tags);
    const newest = (await tags(t.repo)).filter((x) => re.test(x)).sort(cmpVersion).pop();
    if (!newest || !(await pin(id, `docker.io/${t.repo}:${newest}`, t.source ?? "docker-official-image"))) {
      throw new Error(`${id}: no tag matching ${t.tags}`);
    }
  }
}

async function packageManagers() {
  const composer = images["catalogue:composer-2"].ref.split(":").pop();
  const list = [
    { id: "composer", provision: "image", image: "catalogue:composer-2", versions: [{ version: composer, recommended: true }] },
    { id: "npm", provision: "bundled_with_node" },
  ];
  for (const [id, p] of Object.entries(sources.package_managers)) {
    const meta = await getJson(`https://registry.npmjs.org/${p.npm.replace("/", "%2f")}`);
    const versions = [];
    for (const major of p.majors) {
      const newest = Object.keys(meta.versions)
        .filter((v) => /^\d+\.\d+\.\d+$/.test(v) && v.startsWith(`${major}.`) && !meta.versions[v].deprecated)
        .sort(cmpVersion)
        .pop();
      if (!newest) throw new Error(`${id} ${major}: no release`);
      versions.push({ version: newest, ...(major === p.recommended ? { recommended: true } : {}), integrity: meta.versions[newest].dist.integrity });
    }
    list.push({ id, provision: "corepack_or_global", versions });
  }
  return list;
}

const NOTICE = (asOfDate) => `VELTRIX catalogue bundle ${opts.version}

Versions, statuses and end-of-life dates as of ${asOfDate}, from:
- endoflife.date (https://endoflife.date), data under the MIT licence, cross-checked with
  php.net's supported versions (https://www.php.net/supported-versions.php) and the Node.js
  release schedule (https://github.com/nodejs/Release);
- MySQL, MariaDB, PostgreSQL and Redis lifecycle pages as published by endoflife.date.

Images are pinned by digest from Docker Hub: Docker Official Images (php, node, mysql,
mariadb, postgres, redis, composer, caddy, busybox, alpine), and reviewed upstream images
(dunglas/frankenphp, mlocati/php-extension-installer, rclone/rclone). Each image keeps its
own licence. Package manager versions and integrity values come from the npm registry.
`;

const files = {
  "runtimes/php.json": await phpRuntime(),
  "runtimes/node.json": await nodeRuntime(),
};
for (const id of ["mysql", "mariadb", "postgresql", "redis"]) files[`services/${id}.json`] = await service(id);
await tools();
files["services/sqlite.json"] = {
  id: "sqlite",
  granularity: "major",
  engine_family: "sqlite",
  versions: [{ version: "3", status: "supported", eol: null, recommended: true, backup: { tool: "sqlite3", flags: ["-bail"], image: "catalogue:sqlite-tools" }, licence_note: null }],
};
files["package-managers.json"] = await packageManagers();
files["php-extensions.json"] = read("php-extensions.json");
files["known-issues.json"] = read("known-issues.json");
files["revocations.json"] = [];
files["images.json"] = Object.fromEntries(Object.entries(images).sort(([a], [b]) => a.localeCompare(b)));

if (problems.length) {
  console.error(`Upstream sources disagree; review before building:\n  ${problems.join("\n  ")}`);
  process.exit(1);
}
mkdirSync(join(out, "runtimes"), { recursive: true });
mkdirSync(join(out, "services"), { recursive: true });
for (const [name, value] of Object.entries(files)) writeFileSync(join(out, name), `${JSON.stringify(value, null, 2)}\n`);
writeFileSync(join(out, "NOTICE"), NOTICE(asOf));
const manifest = build(out, { version: opts.version, sequence: opts.sequence, published: opts.published, keyId: KEY_ID });
writeFileSync(join(out, "manifest.json"), `${JSON.stringify(manifest, null, 2)}\n`);
console.log(`wrote ${out}: ${Object.keys(images).length} images`);
