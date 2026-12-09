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

```sh
node catalogue/tools/manifest.mjs write <dir> --version 2026.12.1 --sequence 1 \
  --published 2026-12-09T10:00:00Z --key-id veltrix-catalogue-2026a
node catalogue/tools/manifest.mjs check <dir>
pnpm validate:catalogue                         # the example bundle
node catalogue/tools/validate.mjs schemas/catalogue/v1 <dir>   # another bundle
```

`sources/` (hand-maintained data) and `bundles/` (published bundle metadata) come with the
refresh pipeline (E12-06). Signing is done offline (E12-07); the engine verifies bundles in
E12-02.
