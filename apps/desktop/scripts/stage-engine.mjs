// Builds the engine for a target and puts it where the Tauri bundler expects the sidecar
// (E10-01): src-tauri/binaries/veltrix-engine-<target triple>[.exe]. The bundle then ships it
// next to the app's own executable, where the core looks for it (src-tauri/src/main.rs).
//
//   node scripts/stage-engine.mjs aarch64-apple-darwin
import { spawnSync } from "node:child_process";
import { copyFileSync, mkdirSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const target = process.argv[2];
if (!target || !/^[a-z0-9_]+-[a-z0-9_]+-[a-z0-9_-]+$/.test(target)) {
  console.error("usage: node scripts/stage-engine.mjs <target triple>");
  process.exit(2);
}
const root = join(dirname(fileURLToPath(import.meta.url)), "..", "..", "..");
const exe = target.includes("windows") ? ".exe" : "";

const build = spawnSync("cargo", ["build", "-p", "veltrix-core", "--bin", "veltrix-engine", "--release", "--locked", "--target", target], {
  cwd: root,
  stdio: "inherit",
});
if (build.status !== 0) process.exit(build.status ?? 1);

const from = join(root, "target", target, "release", `veltrix-engine${exe}`);
const dir = join(root, "apps", "desktop", "src-tauri", "binaries");
mkdirSync(dir, { recursive: true });
const to = join(dir, `veltrix-engine-${target}${exe}`);
copyFileSync(from, to);
console.log(`staged ${to}`);
