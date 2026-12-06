#!/usr/bin/env node
// Signs a published release's installers with the update key and publishes the update feeds
// (FR-26, SR-20; E10-04). The owner runs this on their own machine after publishing the
// release: the update key never reaches CI (owner decision 2026-12-06).
//
//   node tools/release/publish-update.mjs v0.2.0 --key ~/keys/veltrix-update.key [--dry-run]
//
// The key's password comes from TAURI_SIGNING_PRIVATE_KEY_PASSWORD, or the signer asks for it.
//
// 1. Checks the release is published (the installers must be downloadable) and has an update
//    installer for every platform: the macOS .app.tar.gz (arm64, x64), the Windows setup and
//    the Linux AppImage.
// 2. Downloads them and checks each against the SHA-256 the release workflow published.
// 3. Signs each with the update key, binding the signature to the version (`--app-version`),
//    which the app requires (`requireSignedVersion`).
// 4. Writes the feeds in Tauri's update format: a stable release goes to `stable.json` and
//    `beta.json` (beta users get stable releases too); a pre-release to `beta.json` only. A feed
//    never goes backwards: if it already offers this version or a later one, it's left alone.
// 5. Uploads the feeds to the `updates` release (creating it the first time) and the signatures
//    to the version's release. --dry-run stops before uploading and leaves everything in the
//    printed folder.
import { execFileSync, spawnSync } from "node:child_process";
import { createHash } from "node:crypto";
import { existsSync, mkdtempSync, readFileSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";

const REPO = process.env.VELTRIX_REPO ?? "p3iyaji/veltrix";
const FEEDS_TAG = "updates";

function usage(message) {
  if (message) console.error(`error: ${message}`);
  console.error("usage: node tools/release/publish-update.mjs <tag> --key <update key file> [--dry-run]");
  process.exit(2);
}

const args = process.argv.slice(2);
const tag = args.find((a) => !a.startsWith("--") && args[args.indexOf(a) - 1] !== "--key");
const keyIndex = args.indexOf("--key");
const key = keyIndex >= 0 ? args[keyIndex + 1] : undefined;
const dryRun = args.includes("--dry-run");
if (!tag || !/^v\d+\.\d+\.\d+(-[0-9A-Za-z.-]+)?$/.test(tag)) usage("the first argument must be a release tag, such as v0.2.0");
if (!key || !existsSync(key)) usage("--key must name the update key file");
const version = tag.slice(1);
const channels = version.includes("-") ? ["beta"] : ["stable", "beta"];

const gh = (...a) => execFileSync("gh", a, { encoding: "utf8", stdio: ["ignore", "pipe", "inherit"] });

/** Compares two SemVer versions (pre-releases sort before their release). */
function compare(a, b) {
  const parse = (v) => {
    const [core, pre] = v.split("-", 2);
    return { nums: core.split(".").map(Number), pre };
  };
  const x = parse(a);
  const y = parse(b);
  for (let i = 0; i < 3; i++) if (x.nums[i] !== y.nums[i]) return x.nums[i] - y.nums[i];
  if (x.pre === y.pre) return 0;
  if (!x.pre) return 1;
  if (!y.pre) return -1;
  const xs = x.pre.split(".");
  const ys = y.pre.split(".");
  for (let i = 0; i < Math.max(xs.length, ys.length); i++) {
    if (xs[i] === undefined) return -1;
    if (ys[i] === undefined) return 1;
    const xn = /^\d+$/.test(xs[i]);
    const yn = /^\d+$/.test(ys[i]);
    if (xn && yn && Number(xs[i]) !== Number(ys[i])) return Number(xs[i]) - Number(ys[i]);
    if (xn !== yn) return xn ? -1 : 1;
    if (xs[i] !== ys[i]) return xs[i] < ys[i] ? -1 : 1;
  }
  return 0;
}

// 1. The release, published, with every update installer.
const release = JSON.parse(gh("release", "view", tag, "--repo", REPO, "--json", "isDraft,body,publishedAt,assets"));
if (release.isDraft) usage(`${tag} is still a draft: publish it first, so its installers can be downloaded`);
const names = release.assets.map((a) => a.name);
const PLATFORMS = {
  "darwin-aarch64": `VELTRIX-${version}-macos-arm64.app.tar.gz`,
  "darwin-x86_64": `VELTRIX-${version}-macos-x64.app.tar.gz`,
  "windows-x86_64": `VELTRIX-${version}-windows-x64-setup.exe`,
  "linux-x86_64": `VELTRIX-${version}-linux-x86_64.AppImage`,
};
const missing = Object.values(PLATFORMS).filter((n) => !names.includes(n));
if (missing.length) usage(`${tag} has no ${missing.join(", ")} (only signed releases can be update sources)`);

// 2. Download and check the checksums the release workflow published.
const dir = mkdtempSync(join(tmpdir(), `veltrix-update-${version}-`));
const sums = new Map();
const sumFiles = [...Object.values(PLATFORMS).filter((n) => !n.endsWith(".AppImage")).map((n) => `${n}.sha256`), "VELTRIX-linux-SHA256SUMS"];
gh("release", "download", tag, "--repo", REPO, "--dir", dir, ...[...Object.values(PLATFORMS), ...sumFiles].flatMap((n) => ["--pattern", n]));
for (const f of sumFiles) {
  for (const line of readFileSync(join(dir, f), "utf8").split("\n")) {
    const m = /^([0-9a-f]{64})\s+\*?(.+)$/.exec(line.trim());
    if (m) sums.set(m[2], m[1]);
  }
}
for (const name of Object.values(PLATFORMS)) {
  const actual = createHash("sha256").update(readFileSync(join(dir, name))).digest("hex");
  if (sums.get(name) !== actual) usage(`${name} doesn't match its published SHA-256`);
}
console.log(`ok: downloaded and checked ${Object.keys(PLATFORMS).length} installers into ${dir}`);

// 3. Sign each, bound to this version.
const platforms = {};
for (const [platform, name] of Object.entries(PLATFORMS)) {
  const file = join(dir, name);
  const signed = spawnSync(
    "pnpm",
    ["--filter", "@veltrix/desktop", "exec", "tauri", "signer", "sign", "--private-key-path", key, "--app-version", version, file],
    { stdio: ["inherit", "inherit", "inherit"] },
  );
  if (signed.status !== 0) usage(`signing ${name} failed`);
  platforms[platform] = {
    signature: readFileSync(`${file}.sig`, "utf8").trim(),
    url: `https://github.com/${REPO}/releases/download/${tag}/${name}`,
  };
}
console.log("ok: signed every installer with the update key");

// 4. The feeds, never moving backwards.
const feed = { version, notes: release.body ?? "", pub_date: release.publishedAt, platforms };
const toUpload = [];
for (const channel of channels) {
  const name = `${channel}.json`;
  let current;
  try {
    gh("release", "download", FEEDS_TAG, "--repo", REPO, "--dir", dir, "--pattern", name, "--clobber");
    current = JSON.parse(readFileSync(join(dir, name), "utf8")).version;
  } catch {
    current = undefined; // no feed yet
  }
  if (current && compare(current, version) >= 0) {
    console.log(`skip: ${name} already offers ${current}`);
    continue;
  }
  writeFileSync(join(dir, name), JSON.stringify(feed, null, 2) + "\n");
  toUpload.push(join(dir, name));
  console.log(`ok: ${name} now offers ${version}${current ? ` (was ${current})` : ""}`);
}

// 5. Upload.
if (dryRun) {
  console.log(`dry run: nothing uploaded; the feeds and signatures are in ${dir}`);
  process.exit(0);
}
const sigs = Object.values(PLATFORMS).map((n) => join(dir, `${n}.sig`));
gh("release", "upload", tag, "--repo", REPO, "--clobber", ...sigs);
if (toUpload.length) {
  try {
    gh("release", "view", FEEDS_TAG, "--repo", REPO, "--json", "tagName");
  } catch {
    gh("release", "create", FEEDS_TAG, "--repo", REPO, "--title", "Update feeds", "--prerelease", "--latest=false",
      "--notes", "The update feeds the VELTRIX app reads (stable.json, beta.json). Not a release: don't install from here.");
  }
  gh("release", "upload", FEEDS_TAG, "--repo", REPO, "--clobber", ...toUpload);
}
console.log(`done: ${tag} is offered on ${toUpload.length ? toUpload.map((p) => p.split("/").pop()).join(" and ") : "no feed (already current)"}`);
