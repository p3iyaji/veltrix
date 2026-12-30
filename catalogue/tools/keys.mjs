// Catalogue signing keys (Catalogue Spec §6.1, §7.3; E12-07): Ed25519 keys kept in a
// passphrase-encrypted file on removable media, never in this repository (SR-20).
//
// Key file (JSON, mode 0600):
//   { "format": "veltrix-catalogue-key/1", "key_id": "...", "public_key": "<base64, 32 bytes>",
//     "kdf": { "name": "scrypt", "N": 131072, "r": 8, "p": 1, "salt": "<base64>" },
//     "cipher": "aes-256-gcm", "iv": "<base64>", "tag": "<base64>",
//     "ciphertext": "<base64 of the PKCS#8 DER private key>" }
//
// scrypt (N = 2^17) makes each passphrase guess cost about 128 MiB and a fraction of a second;
// AES-256-GCM authenticates the key ID and public key with the private key, so a key file
// edited to claim another ID fails to open. Only Node's built-in crypto is used.
import {
  createCipheriv,
  createDecipheriv,
  createHash,
  createPrivateKey,
  createPublicKey,
  generateKeyPairSync,
  randomBytes,
  scryptSync,
  sign,
  verify,
} from "node:crypto";

export const FORMAT = "veltrix-catalogue-key/1";
export const KEY_ID = /^[a-z0-9][a-z0-9-]{0,63}$/;
export const MIN_PASSPHRASE = 12;
const KDF = { name: "scrypt", N: 131072, r: 8, p: 1 };
const MAXMEM = 256 * 1024 * 1024;

const b64 = (bytes) => Buffer.from(bytes).toString("base64");
const unb64 = (text) => Buffer.from(text, "base64");

/** The raw 32-byte Ed25519 public key of `key` (a KeyObject, public or private). */
export function rawPublic(key) {
  const pub = key.type === "private" ? createPublicKey(key) : key;
  return Buffer.from(pub.export({ format: "jwk" }).x, "base64url");
}

/** A short, human-checkable fingerprint of a raw public key. */
export function fingerprint(raw) {
  return `SHA256:${createHash("sha256").update(raw).digest("base64").replace(/=+$/, "")}`;
}

function derive(passphrase, kdf) {
  return scryptSync(passphrase.normalize("NFC"), unb64(kdf.salt), 32, {
    N: kdf.N,
    r: kdf.r,
    p: kdf.p,
    maxmem: MAXMEM,
  });
}

/** Additional authenticated data: binds the ID and public key to the encrypted private key. */
const aad = (keyId, publicKey) => Buffer.from(`${FORMAT}\n${keyId}\n${publicKey}`, "utf8");

/** A new key pair, as the key file's JSON object (private key encrypted with `passphrase`). */
export function generate(keyId, passphrase) {
  if (!KEY_ID.test(keyId)) throw new Error(`key ID ${keyId} must match ${KEY_ID}`);
  if (passphrase.length < MIN_PASSPHRASE) {
    throw new Error(`the passphrase must be at least ${MIN_PASSPHRASE} characters`);
  }
  const { privateKey } = generateKeyPairSync("ed25519");
  const publicKey = b64(rawPublic(privateKey));
  const kdf = { ...KDF, salt: b64(randomBytes(16)) };
  const iv = randomBytes(12);
  const cipher = createCipheriv("aes-256-gcm", derive(passphrase, kdf), iv);
  cipher.setAAD(aad(keyId, publicKey));
  const der = privateKey.export({ format: "der", type: "pkcs8" });
  const ciphertext = Buffer.concat([cipher.update(der), cipher.final()]);
  der.fill(0);
  return {
    format: FORMAT,
    key_id: keyId,
    public_key: publicKey,
    kdf,
    cipher: "aes-256-gcm",
    iv: b64(iv),
    tag: b64(cipher.getAuthTag()),
    ciphertext: b64(ciphertext),
  };
}

/** The private KeyObject in key file `file` (parsed JSON); a wrong passphrase throws. */
export function open(file, passphrase) {
  if (file?.format !== FORMAT) throw new Error("this isn't a VELTRIX catalogue key file");
  if (file.kdf?.name !== "scrypt" || file.cipher !== "aes-256-gcm") {
    throw new Error("unsupported key file encryption");
  }
  const decipher = createDecipheriv("aes-256-gcm", derive(passphrase, file.kdf), unb64(file.iv));
  decipher.setAAD(aad(file.key_id, file.public_key));
  decipher.setAuthTag(unb64(file.tag));
  let der;
  try {
    der = Buffer.concat([decipher.update(unb64(file.ciphertext)), decipher.final()]);
  } catch {
    throw new Error("wrong passphrase, or the key file is damaged");
  }
  const key = createPrivateKey({ key: der, format: "der", type: "pkcs8" });
  der.fill(0);
  if (b64(rawPublic(key)) !== file.public_key) {
    throw new Error("the key file's public key doesn't match its private key");
  }
  return key;
}

/** The 64-byte Ed25519 signature of `bytes`. */
export const signBytes = (key, bytes) => sign(null, bytes, key);

/** Whether `signature` is `raw` public key's signature of `bytes`. */
export function verifyBytes(raw, bytes, signature) {
  const key = createPublicKey({
    key: { kty: "OKP", crv: "Ed25519", x: Buffer.from(raw).toString("base64url") },
    format: "jwk",
  });
  return verify(null, bytes, key, signature);
}

/** Reads a line from the terminal without echoing it. */
export function askHidden(question) {
  const { stdin, stderr } = process;
  if (!stdin.isTTY) return Promise.reject(new Error("a passphrase must be typed in a terminal"));
  return new Promise((resolve, reject) => {
    let value = "";
    stderr.write(question);
    stdin.setRawMode(true);
    stdin.resume();
    stdin.setEncoding("utf8");
    const done = (err) => {
      stdin.setRawMode(false);
      stdin.pause();
      stdin.removeListener("data", onData);
      stderr.write("\n");
      if (err) reject(err);
      else resolve(value);
    };
    const onData = (chunk) => {
      for (const ch of chunk) {
        if (ch === "\r" || ch === "\n") return done();
        if (ch === "\u0003") return done(new Error("cancelled"));
        if (ch === "\u007f" || ch === "\b") value = value.slice(0, -1);
        else value += ch;
      }
    };
    stdin.on("data", onData);
  });
}

/** Reads a visible answer from the terminal. */
export async function ask(question) {
  const { createInterface } = await import("node:readline/promises");
  const rl = createInterface({ input: process.stdin, output: process.stderr });
  try {
    return await rl.question(question);
  } finally {
    rl.close();
  }
}

/** Network interfaces with a non-loopback address: signing is meant to happen offline. */
export async function onlineInterfaces() {
  const { networkInterfaces } = await import("node:os");
  return Object.entries(networkInterfaces())
    .filter(([, addrs]) => (addrs ?? []).some((a) => !a.internal && !a.address.startsWith("fe80:")))
    .map(([name]) => name);
}
