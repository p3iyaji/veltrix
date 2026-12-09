# Negative suite for `.veltrix/` files

Each file in `invalid/` is one configuration that VELTRIX must reject or warn about (Config Spec §10.3). Every rule in Config Spec §6 has at least one case, and the engine's tests fail if one is missing.

A case starts from an example in `../v1/examples/` and changes it:

```json
{
  "rule": "P010",
  "file": ".veltrix/pipeline.json",
  "pointer": "/stages/3/secrets/1",
  "description": "A stage uses a secret the pipeline doesn't declare.",
  "base": "laravel",
  "patch": { ".veltrix/pipeline.json": [{ "op": "replace", "path": "/stages/3/secrets", "value": ["TEST_API_KEY", "OTHER_KEY"] }] },
  "delete": [],
  "raw": {},
  "context": {}
}
```

- **`rule`**: the rule ID (`P010`), or `S:<keyword>` for a schema error (`S:pattern`). The file name starts with it, with `:` written as `-`: `P010-…`, `S-pattern-…`.
- **`file`** and **`pointer`** (optional): where the finding must be.
- **`base`**: `laravel`, `nextjs` or `vite-spa`.
- **`patch`**: per file, RFC 6902 JSON Patch operations (`add`, `remove`, `replace`).
- **`delete`**: files to leave out.
- **`raw`**: files replaced by exact text, for problems JSON can't express: duplicate keys, a byte-order mark, invalid JSON. `{"repeat": " ", "times": 1048577}` makes a large file.
- **`context`**: changes to what the rules see, beyond the files (`bases.json` gives the defaults):
  - `repo` adds or replaces repository files (`null` removes one);
  - `links_out` lists paths that are symbolic links leading outside the repository;
  - `branches` lists the branch names;
  - `today` sets the date.

**Checks:**
- **The engine** (`engine/core/src/config/rules/tests.rs`): every case gives a finding with its rule (and its file and pointer, when given), with the rule's severity.
- **`pnpm validate:schemas`**: every patch applies to its example, and the schemas themselves reject every structural case (`S:*` and `G002`).
- **Near misses:** changes that look wrong but must not be reported stay in the engine's tests.
