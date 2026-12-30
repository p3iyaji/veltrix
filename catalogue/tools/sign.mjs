#!/usr/bin/env node
// Signs a catalogue bundle offline (E12-07; procedure in catalogue/SIGNING.md).
//
//   node catalogue/tools/sign.mjs <bundle-dir> --key /Volumes/VELTRIX-KEY-1/<key-id>.key
//
// Checks the bundle against its manifest, checks the manifest names this key, warns if the
// computer is online, asks for the passphrase, writes manifest.json.sig (the 64 raw bytes of
// the Ed25519 signature over manifest.json, Catalogue Spec §6.5) and verifies it.
import { existsSync, readFileSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { check } from "./manifest.mjs";
import { ask, askHidden, fingerprint, onlineInterfaces, open, signBytes, verifyBytes } from "./keys.mjs";

const [dir] = process.argv.slice(2);
const i = process.argv.indexOf("--key");
const keyPath = i > 0 ? process.argv[i + 1] : undefined;
if (!dir || !keyPath) {
  console.error("usage: sign.mjs <bundle-dir> --key <key file>");
  process.exit(2);
}

try {
  const problems = check(dir);
  if (problems.length) throw new Error(`the bundle doesn't match its manifest:\n  ${problems.join("\n  ")}`);
  const manifestBytes = readFileSync(join(dir, "manifest.json"));
  const manifest = JSON.parse(manifestBytes);
  const file = JSON.parse(readFileSync(keyPath, "utf8"));
  if (manifest.key_id !== file.key_id) {
    throw new Error(`the manifest names key ${manifest.key_id}, but this is ${file.key_id}`);
  }
  if (existsSync(join(dir, "manifest.json.sig"))) {
    throw new Error("manifest.json.sig already exists; remove it to sign again");
  }
  const online = await onlineInterfaces();
  if (online.length) {
    console.error(`Warning: this computer is online (${online.join(", ")}). Sign with the network off.`);
    if ((await ask("Sign anyway? Type yes to continue: ")).trim() !== "yes") throw new Error("cancelled");
  }
  console.error(`Signing catalogue ${manifest.version} (sequence ${manifest.sequence}) with ${file.key_id}.`);
  const key = open(file, await askHidden("Passphrase: "));
  const signature = signBytes(key, manifestBytes);
  const raw = Buffer.from(file.public_key, "base64");
  if (!verifyBytes(raw, manifestBytes, signature)) throw new Error("the new signature doesn't verify");
  writeFileSync(join(dir, "manifest.json.sig"), signature, { flag: "wx" });
  console.log(`Signed ${join(dir, "manifest.json")} with ${file.key_id} (${fingerprint(raw)}).`);
} catch (e) {
  console.error(`sign: ${e.message}`);
  process.exit(1);
}
