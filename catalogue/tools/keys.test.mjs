// node --test catalogue/tools/keys.test.mjs
import assert from "node:assert/strict";
import { cpSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { test } from "node:test";
import { zstdDecompressSync } from "node:zlib";
import { generate, open, rawPublic, signBytes, verifyBytes } from "./keys.mjs";
import { build } from "./manifest.mjs";
import { pack } from "./pack.mjs";

const PASS = "correct horse battery staple";

test("a key file opens only with its passphrase", () => {
  const file = generate("veltrix-catalogue-test", PASS);
  assert.equal(file.format, "veltrix-catalogue-key/1");
  assert.equal(Buffer.from(file.public_key, "base64").length, 32);
  assert.doesNotMatch(JSON.stringify(file), /PRIVATE KEY/);
  const key = open(file, PASS);
  assert.equal(rawPublic(key).toString("base64"), file.public_key);
  assert.throws(() => open(file, "wrong passphrase!!"), /wrong passphrase/);
});

test("a key file edited to claim another ID or public key doesn't open", () => {
  const file = generate("veltrix-catalogue-test", PASS);
  assert.throws(() => open({ ...file, key_id: "veltrix-catalogue-other" }, PASS), /wrong passphrase/);
  const other = generate("veltrix-catalogue-test", PASS);
  assert.throws(() => open({ ...file, public_key: other.public_key }, PASS), /wrong passphrase/);
});

test("short passphrases and bad key IDs are refused", () => {
  assert.throws(() => generate("veltrix-catalogue-test", "short"), /at least 12/);
  assert.throws(() => generate("Bad_ID", PASS), /must match/);
});

test("signatures verify against the public key only, over the exact bytes", () => {
  const file = generate("veltrix-catalogue-test", PASS);
  const key = open(file, PASS);
  const raw = Buffer.from(file.public_key, "base64");
  const bytes = Buffer.from('{"version":"2026.12.1"}\n');
  const sig = signBytes(key, bytes);
  assert.equal(sig.length, 64);
  assert.ok(verifyBytes(raw, bytes, sig));
  assert.ok(!verifyBytes(raw, Buffer.from('{"version":"2026.12.2"}\n'), sig));
  const stranger = Buffer.from(generate("veltrix-catalogue-test", PASS).public_key, "base64");
  assert.ok(!verifyBytes(stranger, bytes, sig));
});

test("a signed bundle packs reproducibly; an unsigned one is refused", () => {
  const dir = mkdtempSync(join(tmpdir(), "veltrix-pack-"));
  try {
    cpSync("schemas/catalogue/v1/examples/bundle", dir, { recursive: true });
    rmSync(join(dir, "manifest.json.sig"), { force: true });
    const manifest = build(dir, {
      version: "2026.12.1",
      sequence: 1,
      published: "2026-12-24T10:00:00Z",
      keyId: "veltrix-catalogue-test",
    });
    writeFileSync(join(dir, "manifest.json"), `${JSON.stringify(manifest, null, 2)}\n`);
    assert.throws(() => pack(dir), /isn't signed/);
    const key = open(generate("veltrix-catalogue-test", PASS), PASS);
    writeFileSync(join(dir, "manifest.json.sig"), signBytes(key, readFileSync(join(dir, "manifest.json"))));
    const a = pack(dir);
    assert.deepEqual(pack(dir), a);
    const body = zstdDecompressSync(a);
    assert.equal(body.subarray(0, 11).toString(), "images.json");
    assert.equal(body.subarray(257, 262).toString(), "ustar");
    writeFileSync(join(dir, "NOTICE"), "changed\n");
    assert.throws(() => pack(dir), /hash doesn't match/);
  } finally {
    rmSync(dir, { recursive: true, force: true });
  }
});
