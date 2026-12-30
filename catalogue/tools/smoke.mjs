#!/usr/bin/env node
// Smoke-tests catalogue images on this machine's architecture (Catalogue Spec §7.2 step 5,
// §18.2; E12-08's local part). Uses the docker CLI; removes every image it pulled that wasn't
// there before, by ID, and runs everything else in throwaway containers (--rm).
//
//   node catalogue/tools/smoke.mjs bundled            # writes sources/php-bundled.json
//   node catalogue/tools/smoke.mjs check <bundle-dir> # pulls by digest and checks each image
//   node catalogue/tools/smoke.mjs extensions <bundle-dir> # only the PHP extension checks
//
// check: every image pulls by its index digest; PHP
// and Node.js report their latest_patch; Corepack is present exactly when the catalogue says;
// each service starts and passes its health command; every catalogue PHP extension installs
// with the pinned php-extension-installer on every PHP line its constraint allows.
import { execFileSync, spawnSync } from "node:child_process";
import { mkdtempSync, readFileSync, writeFileSync } from "node:fs";
import { arch, tmpdir } from "node:os";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const root = join(dirname(fileURLToPath(import.meta.url)), "..");
const platform = arch() === "arm64" ? "linux/arm64" : "linux/amd64";
const docker = (args, opts = {}) => execFileSync("docker", args, { encoding: "utf8", stdio: ["ignore", "pipe", "pipe"], ...opts }).trim();
const tryDocker = (args) => spawnSync("docker", args, { encoding: "utf8" });

const before = new Set(docker(["images", "-q", "--no-trunc"]).split("\n").filter(Boolean));
function cleanup() {
  const now = docker(["images", "-q", "--no-trunc"]).split("\n").filter(Boolean);
  const mine = [...new Set(now.filter((id) => !before.has(id)))];
  if (mine.length) tryDocker(["rmi", "-f", ...mine]);
  console.error(`removed ${mine.length} image(s) pulled by this run`);
}

const results = [];
const report = (ok, what, detail = "") => {
  results.push({ ok, what, detail });
  console.log(`${ok ? "ok  " : "FAIL"} ${what}${detail ? `: ${detail}` : ""}`);
};

function php_m(ref) {
  return docker(["run", "--rm", "--platform", platform, ref, "php", "-m"])
    .split("\n")
    .map((l) => l.trim())
    .filter((l) => l && !l.startsWith("["))
    .map((l) => l.toLowerCase().replace(/\s+/g, "_"))
    .map((l) => (l === "zend_opcache" ? "opcache" : l))
    .filter((l, i, a) => a.indexOf(l) === i)
    .sort();
}

function bundled() {
  const s = JSON.parse(readFileSync(join(root, "sources/catalogue.json"), "utf8")).php;
  const out = {};
  for (const line of s.lines) {
    const ref = `php:${line}-cli-${s.debian}`;
    out[line] = php_m(ref);
    console.log(`php ${line}: ${out[line].length} extensions`);
  }
  writeFileSync(join(root, "sources/php-bundled.json"), `${JSON.stringify(out, null, 2)}\n`);
}

/** `ref@index_digest`, pulled for this platform. Pulling by digest proves the content matches
 * the pin (and the platform digest comes from that same index). Docker Hub's pull limit
 * (429) is waited out: up to six hours, retrying every ten minutes. */
function pull(image) {
  const name = image.ref.split(":").slice(0, -1).join(":");
  const pinned = `${name}@${image.index_digest}`;
  for (let attempt = 0; ; attempt++) {
    const r = tryDocker(["pull", "--quiet", "--platform", platform, pinned]);
    if (r.status === 0) return pinned;
    const limited = /429|rate limit/i.test(r.stderr);
    if (!limited || attempt >= 36) throw new Error(r.stderr.trim());
    console.error(`rate-limited pulling ${image.ref}; waiting 10 minutes (attempt ${attempt + 1})`);
    spawnSync("sleep", ["600"]);
  }
}

function waitHealthy(container, command, seconds = 90) {
  for (let i = 0; i < seconds; i++) {
    if (tryDocker(["exec", container, ...command]).status === 0) return true;
    spawnSync("sleep", ["1"]);
  }
  return false;
}

/** The installer script copied out of its image into a fresh host folder (bind-mounted later). */
function extractInstaller(ref) {
  if (!ref) return undefined;
  const dir = mkdtempSync(join(tmpdir(), "veltrix-ipe-"));
  const name = `veltrix-smoke-ipe-${process.pid}`;
  tryDocker(["create", "--name", name, ref, "true"]);
  const r = tryDocker(["cp", `${name}:/usr/bin/install-php-extensions`, join(dir, "install-php-extensions")]);
  tryDocker(["rm", "-f", name]);
  return r.status === 0 ? dir : undefined;
}

function check(dir, only) {
  const read = (f) => JSON.parse(readFileSync(join(dir, f), "utf8"));
  const images = read("images.json");
  const pinned = {};
  for (const [id, image] of Object.entries(images)) {
    if (only && !only(id)) continue;
    try {
      pinned[id] = pull(image);
      report(true, `${id} pulls by its digest`);
    } catch (e) {
      report(false, `${id} pulls`, e.stderr?.toString().trim() || e.message);
    }
  }

  const php = read("runtimes/php.json");
  const installer = extractInstaller(pinned["catalogue:php-extension-installer-2"]);
  const extensions = read("php-extensions.json");
  // SMOKE_PHP=8.2,8.3 limits the PHP checks to those lines.
  const lines = process.env.SMOKE_PHP?.split(",");
  for (const v of php.versions) {
    if (lines && !lines.includes(v.version)) continue;
    const cli = pinned[v.images.cli];
    if (!cli) continue;
    const version = docker(["run", "--rm", "--platform", platform, cli, "php", "-r", "echo PHP_VERSION;"]);
    report(version === v.latest_patch, `php ${v.version} is ${v.latest_patch}`, version);
    const bundledNow = php_m(cli);
    const missing = v.bundled_extensions.filter((e) => !bundledNow.includes(e));
    report(missing.length === 0, `php ${v.version} bundles its listed extensions`, missing.join(", "));
    for (const variant of ["fpm", "apache", "frankenphp"]) {
      const ref = pinned[v.images[variant]];
      if (!ref) continue;
      const out = tryDocker(["run", "--rm", "--platform", platform, "--entrypoint", "php", ref, "-r", "echo PHP_MAJOR_VERSION.'.'.PHP_MINOR_VERSION;"]);
      report(out.stdout.trim() === v.version, `php ${v.version} ${variant} image runs PHP ${v.version}`, out.stdout.trim() || out.stderr.trim());
    }
    // Every catalogue extension whose constraint allows this line, installed in one container.
    const allowed = (e) => !e.php || satisfiesSimple(v.latest_patch, e.php);
    const names = extensions.filter((e) => e.kind !== "bundled" && allowed(e) && !bundledNow.includes(e.name)).map((e) => e.name);
    if (installer && names.length) {
      const script = `set -e; cp /installer/install-php-extensions /usr/local/bin/; IPE_KEEP_SYSPKG_CACHE=0 install-php-extensions ${names.join(" ")} >/tmp/ipe.log 2>&1 || { tail -40 /tmp/ipe.log; exit 1; }; php -m`;
      // PECL's server and Debian's mirrors fail now and then (and Docker's clock can lag the
      // mirrors' signatures): those failures are retried, a build error isn't.
      const transient = /does not have REST|not responding|No releases available|not valid yet|Could not download|Download failed|Temporary failure|Could not resolve|timed out/i;
      let r;
      for (let attempt = 1; ; attempt++) {
        r = tryDocker(["run", "--rm", "--platform", platform, "-v", `${installer}:/installer:ro`, cli, "sh", "-c", script]);
        if (r.status === 0 || attempt >= 4 || !transient.test(r.stdout + r.stderr)) break;
        console.error(`php ${v.version}: transient failure, retrying in a minute (attempt ${attempt})`);
        spawnSync("sleep", ["60"]);
      }
      const got = r.stdout.toLowerCase();
      const absent = names.filter((n) => !got.includes(`\n${n}\n`) && !got.startsWith(`${n}\n`));
      report(r.status === 0 && absent.length === 0, `php ${v.version}: ${names.length} catalogue extensions install`, r.status ? r.stdout.slice(-1500) + r.stderr.slice(-500) : absent.join(", "));
    }
  }

  const node = read("runtimes/node.json");
  for (const v of node.versions) {
    const ref = pinned[v.images.runtime];
    if (!ref) continue;
    const version = docker(["run", "--rm", "--platform", platform, ref, "node", "-p", "process.versions.node"]);
    report(version === v.latest_patch, `node ${v.version} is ${v.latest_patch}`, version);
    const corepack = tryDocker(["run", "--rm", "--platform", platform, ref, "sh", "-c", "command -v corepack"]).status === 0;
    report(corepack === v.corepack, `node ${v.version} corepack ${v.corepack ? "present" : "absent"}`);
  }

  for (const id of ["mysql", "mariadb", "postgresql", "redis"]) {
    for (const v of read(`services/${id}.json`).versions) {
      const ref = pinned[v.image];
      if (!ref) continue;
      const name = `veltrix-smoke-${id}-${v.version.replace(/\./g, "-")}-${process.pid}`;
      const env = v.env
        ? Object.entries(v.env).flatMap(([k, n]) => ["-e", `${n}=${k === "database" ? "app" : k === "user" ? "app" : "smoke-password"}`])
        : [];
      tryDocker(["run", "-d", "--rm", "--platform", platform, "--name", name, ...env, ref]);
      const healthy = waitHealthy(name, v.health.command, 120);
      report(healthy, `${id} ${v.version} starts and passes its health command`);
      tryDocker(["rm", "-f", "-v", name]);
    }
  }
}

/** Composer constraint check for the simple forms the catalogue uses (">=8.1", "<8.5", ">=8.1 <8.5"). */
function satisfiesSimple(version, constraint) {
  const cmp = (a, b) => {
    const x = a.split(".").map(Number);
    const y = b.split(".").map(Number);
    for (let i = 0; i < 3; i++) if ((x[i] ?? 0) !== (y[i] ?? 0)) return (x[i] ?? 0) - (y[i] ?? 0);
    return 0;
  };
  return constraint.split(/\s+/).every((part) => {
    const m = /^(>=|<=|>|<|=)?(\d+(?:\.\d+)*)$/.exec(part);
    if (!m) throw new Error(`unsupported constraint ${constraint}`);
    const c = cmp(version, m[2]);
    return { ">=": c >= 0, "<=": c <= 0, ">": c > 0, "<": c < 0, "=": c === 0, undefined: c === 0 }[m[1]];
  });
}

const [command, dir] = process.argv.slice(2);
try {
  if (command === "bundled") bundled();
  else if (command === "check" && dir) check(dir);
  // Only the PHP CLI images and the extension installer: the extension checks alone.
  else if (command === "extensions" && dir) check(dir, (id) => /^catalogue:php-[0-9.]+-cli$|^catalogue:php-extension-installer-2$/.test(id));
  else {
    console.error("usage: smoke.mjs bundled | smoke.mjs check <bundle-dir> | smoke.mjs extensions <bundle-dir>");
    process.exit(2);
  }
} finally {
  cleanup();
}
const failed = results.filter((r) => !r.ok);
console.log(`\n${results.length - failed.length} passed, ${failed.length} failed`);
process.exit(failed.length ? 1 : 0);
