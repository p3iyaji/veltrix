# Catalogue signing keys and offline signing

How the maintainer makes the catalogue signing keys and signs each catalogue bundle
(Catalogue Spec §6.1, §7.3; E12-07). The engine trusts two Ed25519 keys, built into it by
key ID (`TRUSTED_KEYS` in `engine/core/src/catalogue.rs`):

| Key ID | Role | Kept on | Fingerprint |
|---|---|---|---|
| `veltrix-catalogue-2026a` | **Primary**: signs every catalogue | USB drive `VELTRIX-KEY-1` | `SHA256:ivIfkCgYvF86zu5ffHgkQw9Ktxmz+UZtW52/NLsOm8s` |
| `veltrix-catalogue-2026b` | **Recovery**: used only if the primary is lost or leaked | USB drive `VELTRIX-KEY-2`, stored in a different place | `SHA256:iGU1qqKTuAHQ8C+4paJfNps0qWi6BvIOzNYTnuvC2dU` |

Both keys were made offline on 2026-12-25. A test checks the built-in keys against these
fingerprints, so a changed key can't slip in unnoticed.

**Private keys never touch this repository, the laptop's own disk, a cloud drive or a
chat (SR-20).** Only the public keys and their fingerprints are shared; they're printed by the
tool and are safe to publish.

## What you need

- Two USB drives you'll use for nothing else.
- Two passphrases, different from each other and from any other password: at least 12
  characters; five or six random words is a good choice. Keep them in your password manager,
  or written down and stored away from the drives. **A forgotten passphrase can't be
  recovered.**
- This repository checked out, with Node.js 24 or later.

## Making the keys (once)

1. **Prepare each drive.** In Disk Utility, choose *View › Show All Devices*, select the USB
   drive (the device, not just a volume), choose *Erase*, and set:
   - Name: `VELTRIX-KEY-1` (and `VELTRIX-KEY-2` for the second drive)
   - Format: *APFS (Encrypted)*, which asks for a drive password (it can be the same as that
     key's passphrase, or another one you keep with it)
   - Scheme: *GUID Partition Map*
2. **Go offline.** Turn Wi-Fi off and unplug any network cable.
3. **Make the primary key** on the first drive:
   ```sh
   node catalogue/tools/keygen.mjs --key-id veltrix-catalogue-2026a \
     --out /Volumes/VELTRIX-KEY-1/veltrix-catalogue-2026a.key
   ```
   Type the primary passphrase twice (nothing is shown as you type). The tool prints the key
   ID, the public key and its fingerprint.
4. **Make the recovery key** on the second drive, with the other passphrase:
   ```sh
   node catalogue/tools/keygen.mjs --key-id veltrix-catalogue-2026b \
     --out /Volumes/VELTRIX-KEY-2/veltrix-catalogue-2026b.key
   ```
5. **Copy the printed lines** (key ID, public key, fingerprint) for both keys into a text
   note. They're public: they go into the engine.
6. **Eject both drives**, turn Wi-Fi back on, and store `VELTRIX-KEY-2` somewhere else (another
   room, building or a safe).

The tool refuses to write inside the repository or over an existing file, and warns if the
target isn't removable media. Each key file is encrypted with its passphrase (scrypt and
AES-256-GCM); the drive's own encryption is a second layer.

## Signing a catalogue (each release)

A new bundle is prepared, unsigned, in `catalogue/bundles/<version>/`, with its manifest
naming `veltrix-catalogue-2026a`.

1. **Review** what changed: the versions, statuses and image digests (the diff in the pull
   request).
2. **Go offline** (Wi-Fi off), plug in `VELTRIX-KEY-1`, and sign:
   ```sh
   node catalogue/tools/sign.mjs catalogue/bundles/<version> \
     --key /Volumes/VELTRIX-KEY-1/veltrix-catalogue-2026a.key
   ```
   It checks the bundle against its manifest and that the manifest names this key, warns if
   the computer is online, asks for the passphrase, writes `manifest.json.sig` and checks the
   signature.
3. **Eject the drive**, turn Wi-Fi back on, then pack it:
   ```sh
   node catalogue/tools/pack.mjs catalogue/bundles/<version> catalogue/bundles/<version>.tar.zst
   ```
4. Commit the signature and the archive. The engine verifies both before using them.

## If a key is lost or leaked

- **Primary lost or leaked:** sign the next catalogue with the recovery key (the manifest names
  `veltrix-catalogue-2026b`), and ship an app update that removes the old key from
  `TRUSTED_KEYS` and adds a new recovery key made as above. If it leaked, also publish a
  catalogue that revokes anything it may have signed.
- **Recovery lost:** make a new recovery key and ship it in the next app update.
- Never reuse a key ID.
