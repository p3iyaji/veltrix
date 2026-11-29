# Schemas

| Path | Contents | Checked by |
|---|---|---|
| `veltrix/v1/` | JSON Schemas (draft 2020-12) for `.veltrix/` files, plus examples | `pnpm validate:schemas` |
| `sqlite/engine/`, `sqlite/vault/` | SQLite DDL migrations (`V<n>__<name>.sql`) | `python3 tools/check-sqlite-ddl.py` |
| `ipc/` *(planned, E09-01)* | Engine IPC message schemas | – |

Published schema IDs use `https://schemas.veltrix.dev/v1/…`. The domain is not registered yet (see the trademark and domain check). Each file carries an integer `schema_version`. Older versions are upgraded in memory and never silently rewritten.
