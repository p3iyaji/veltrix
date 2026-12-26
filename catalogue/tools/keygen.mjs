#!/usr/bin/env node
// Makes a catalogue signing key (E12-07; procedure in catalogue/SIGNING.md).
//
//   node catalogue/tools/keygen.mjs --key-id veltrix-catalogue-2026-primary \
//        --out /Volumes/VELTRIX-KEY-1/veltrix-catalogue-2026-primary.key
//
// Asks for a passphrase twice (not echoed), writes the encrypted key file (mode 0600, never
// overwriting), and prints the public key to send to the engine's trusted list. The key file
// must not be written inside this repository.
import { existsSync, realpathSync, writeFileSync } from "node:fs";
import { dirname, resolve, sep } from "node:path";
import { fileURLToPath } from "node:url";
import { MIN_PASSPHRASE, askHidden, fingerprint, generate } from "./keys.mjs";

function arg(name) {
  const i = process.argv.indexOf(name);
  return i > 0 ? process.argv[i + 1] : undefined;
}

const keyId = arg("--key-id");
const out = arg("--out");
if (!keyId || !out) {
  console.error("usage: keygen.mjs --key-id <id> --out <path on removable media>");
  process.exit(2);
}

const repo = realpathSync(resolve(dirname(fileURLToPath(import.meta.url)), "../.."));
const target = resolve(out);
const folder = existsSync(dirname(target)) ? realpathSync(dirname(target)) : undefined;
if (!folder) {
  console.error(`The folder ${dirname(target)} doesn't exist. Is the drive plugged in?`);
  process.exit(1);
}
if (folder === repo || folder.startsWith(repo + sep)) {
  console.error("Refusing to write a signing key inside the repository (SR-20).");
  process.exit(1);
}
if (existsSync(target)) {
  console.error(`${target} already exists; not overwriting it.`);
  process.exit(1);
}
if (!folder.startsWith("/Volumes/") && !folder.startsWith("/media/") && !folder.startsWith("/run/media/")) {
  console.error(
    `Warning: ${folder} doesn't look like removable media. The key should live on a USB drive.`,
  );
}

try {
  const pass = await askHidden(`Passphrase for ${keyId} (at least ${MIN_PASSPHRASE} characters): `);
  const again = await askHidden("Type it again: ");
  if (pass !== again) throw new Error("the passphrases don't match");
  console.error("Making the key (this takes a moment)…");
  const file = generate(keyId, pass);
  writeFileSync(target, JSON.stringify(file, null, 2) + "\n", { mode: 0o600, flag: "wx" });
  const raw = Buffer.from(file.public_key, "base64");
  console.log(`\nWrote ${target}\n`);
  console.log(`Key ID:       ${keyId}`);
  console.log(`Public key:   ${file.public_key}`);
  console.log(`Fingerprint:  ${fingerprint(raw)}`);
  console.log("\nSend the three lines above (they're public). Never send or copy the key file.");
} catch (e) {
  console.error(`keygen: ${e.message}`);
  process.exit(1);
}
