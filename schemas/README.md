# Schemas

| Path | Contents | Checked by |
|---|---|---|
| `veltrix/v1/` | JSON Schemas (draft 2020-12) for `.veltrix/` files, plus examples. The engine validates with them (`engine/core/src/config/schema.rs`); `pnpm generate:config` generates TypeScript (`packages/config-types`) and Rust (`engine/core/src/config/types.rs`) types from them | `pnpm validate:schemas`; the engine's tests; CI *IPC contract* (generated types up to date) |
| `veltrix/tests/` | The negative suite (Config Spec §10.3; E13-07): `invalid/*.json`, one case per file, each tagged with the rule or schema keyword it must fail on; `bases.json` gives the context the examples pass in. See `veltrix/tests/README.md` | `pnpm validate:schemas` (structural cases rejected by Ajv; every patch applies); the engine's tests (every case gives its rule; every rule has a case) |
| `discovery/v1/` | The discovery detector schema (Discovery Spec §6.1; E14-02). Packs keep detectors in `packs/<pack>/detectors/*.json`; the engine embeds them (`engine/core/src/discovery/detectors.rs`) | `pnpm validate:detectors`; the engine's tests (patterns anchored and bounded, globs and pointers valid, every file embedded) |
| `catalogue/v1/` | JSON Schemas (draft 2020-12) for the catalogue bundle's files (Catalogue Spec §3–§6), plus an example bundle with its manifest | `pnpm validate:catalogue` |
| `sqlite/engine/`, `sqlite/vault/` | SQLite DDL migrations (`V<n>__<name>.sql`) | `python3 tools/check-sqlite-ddl.py` |
| `ipc/v1/` | Engine IPC: one file per operation (`$defs.Params`, `$defs.Result`, `since`), plus `common.json`, `errors.json`, `events.json`. Rust and TypeScript types are generated from them (`pnpm generate:ipc`) | CI job *IPC contract* (generated types up to date) and the engine's contract tests (`engine/core/tests/ipc_contract.rs`) |

Published schema IDs use `https://schemas.veltrix.dev/v1/…`. The domain is not registered yet (see the trademark and domain check). Each file carries an integer `schema_version`. Older versions are upgraded in memory and never silently rewritten.
