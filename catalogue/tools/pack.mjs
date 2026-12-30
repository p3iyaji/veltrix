#!/usr/bin/env node
// Packs a signed bundle into the `tar.zst` the engine installs (Catalogue Spec §3, §6.5).
//
//   node catalogue/tools/pack.mjs <bundle-dir> <out.tar.zst>
//
// The archive is reproducible: the manifest's files, then manifest.json and manifest.json.sig,
// as plain ustar entries (mode 0644, owner 0, time 0), compressed with zstd level 19. Packing
// checks the bundle against its manifest and refuses an unsigned one.
import { existsSync, readFileSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { constants, zstdCompressSync } from "node:zlib";
import { BUNDLE_FILES, check } from "./manifest.mjs";

/** One ustar header block for regular file `name` of `size` bytes. */
function header(name, size) {
  if (Buffer.byteLength(name) > 100) throw new Error(`${name}: name too long`);
  const h = Buffer.alloc(512);
  const field = (offset, length, value) => h.write(value, offset, length, "ascii");
  const octal = (offset, length, n) => field(offset, length, n.toString(8).padStart(length - 1, "0") + "\0");
  field(0, 100, name);
  octal(100, 8, 0o644);
  octal(108, 8, 0);
  octal(116, 8, 0);
  octal(124, 12, size);
  octal(136, 12, 0);
  h.fill(" ", 148, 156);
  field(156, 1, "0");
  field(257, 6, "ustar\0");
  field(263, 2, "00");
  const sum = h.reduce((a, b) => a + b, 0);
  field(148, 8, sum.toString(8).padStart(6, "0") + "\0 ");
  return h;
}

/** The tar bytes for `entries` ([name, bytes]). */
export function tar(entries) {
  const parts = [];
  for (const [name, bytes] of entries) {
    parts.push(header(name, bytes.length), bytes);
    const pad = (512 - (bytes.length % 512)) % 512;
    if (pad) parts.push(Buffer.alloc(pad));
  }
  parts.push(Buffer.alloc(1024));
  return Buffer.concat(parts);
}

/** The `tar.zst` bytes for the signed bundle in `dir`. */
export function pack(dir) {
  const problems = check(dir);
  if (problems.length) throw new Error(`the bundle doesn't match its manifest:\n  ${problems.join("\n  ")}`);
  if (!existsSync(join(dir, "manifest.json.sig"))) throw new Error("the bundle isn't signed yet");
  const names = [...BUNDLE_FILES, "manifest.json", "manifest.json.sig"];
  const body = tar(names.map((n) => [n, readFileSync(join(dir, n))]));
  return zstdCompressSync(body, { params: { [constants.ZSTD_c_compressionLevel]: 19 } });
}

if (process.argv[1]?.endsWith("pack.mjs")) {
  const [dir, out] = process.argv.slice(2);
  if (!dir || !out) {
    console.error("usage: pack.mjs <bundle-dir> <out.tar.zst>");
    process.exit(2);
  }
  try {
    const bytes = pack(dir);
    writeFileSync(out, bytes);
    console.log(`wrote ${out} (${bytes.length} bytes)`);
  } catch (e) {
    console.error(`pack: ${e.message}`);
    process.exit(1);
  }
}
