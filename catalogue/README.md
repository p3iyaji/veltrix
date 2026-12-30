# Catalogue source data and signing tooling

What VELTRIX knows about the software it builds and runs on: versions, statuses, end-of-life
dates, pinned images, PHP extensions, package managers, known issues and revocations
(Catalogue Spec §7.1, in the docs repository). It ships as a
signed bundle of JSON files (`tar.zst`, versioned `YYYY.MM.N`).

**Signing keys are never stored here or anywhere in this repository (SR-20).** Bundles are
signed offline, after the diff of each new bundle has been reviewed.

| Path | Contents |
|---|---|
| `tools/manifest.mjs` | Writes a bundle's `manifest.json` (the SHA-256 of every file) and checks a bundle against it |
| `tools/validate.mjs` | Validates a bundle: manifest hashes, each file's schema (`schemas/catalogue/v1/`) and the rules across files |
| `tools/keygen.mjs` | Makes a signing key on removable media (see [SIGNING.md](SIGNING.md)) |
| `tools/sign.mjs` | Signs a bundle's manifest offline |
| `tools/pack.mjs` | Packs a signed bundle into the `tar.zst` the engine installs |

```sh
node catalogue/tools/manifest.mjs write <dir> --version 2026.12.1 --sequence 1 \
  --published 2026-12-09T10:00:00Z --key-id veltrix-catalogue-2026a
node catalogue/tools/manifest.mjs check <dir>
pnpm validate:catalogue                         # the example bundle
node catalogue/tools/validate.mjs schemas/catalogue/v1 <dir>   # another bundle
```

## Making a catalogue release

| Path | Contents |
|---|---|
| `sources/catalogue.json` | The choices a person makes: which lines are included, which is recommended, notes, image variants, licence notes, service settings |
| `sources/php-extensions.json`, `sources/known-issues.json` | Copied into each bundle as they are |
| `sources/php-bundled.json` | Each PHP line's compiled-in extensions, read from its image by `smoke.mjs bundled` |
| `tools/refresh.mjs` | Builds an unsigned bundle: lifecycle data from endoflife.date, cross-checked with php.net and the Node.js schedule; image digests from Docker Hub; pnpm and Yarn from npm |
| `tools/registry.mjs` | Resolves image tags to index and per-platform digests |
| `tools/smoke.mjs` | Checks a bundle on this machine: every image pulls by digest, versions match, services pass their health command, every extension installs on every PHP line |
| `bundles/<version>/` | A bundle as reviewed and signed; `bundles/<version>.tar.zst` the archive the engine installs |
| `bundles/BASELINE` | The version built into the engine and installed on first start |

```sh
node catalogue/tools/smoke.mjs bundled
node catalogue/tools/refresh.mjs --version 2026.12.1 --sequence 1 \
  --published 2026-12-24T01:00:00Z --as-of 2027-01-01
node catalogue/tools/validate.mjs schemas/catalogue/v1 catalogue/bundles/2026.12.1
node catalogue/tools/smoke.mjs check catalogue/bundles/2026.12.1
# review the diff, then sign offline and pack: see SIGNING.md
echo 2026.12.1 > catalogue/bundles/BASELINE
```

Statuses are computed for `--as-of` (a date a few days after publication, so the bundle is
right for most of its 90 days). Each new bundle needs a higher `--sequence`. The engine builds
in the archive named by `BASELINE`, and a test refuses a baseline the engine's trusted keys
didn't sign.
