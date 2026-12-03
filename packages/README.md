# Shared TypeScript packages

Each sub-directory is a pnpm workspace package named `@veltrix/<name>`. Packages, built and planned:

| Package | Contents | Backlog |
|---|---|---|
| `ipc-types` | TypeScript types and the method table for the engine IPC, generated from `schemas/ipc/v1` | E04-04 |
| `ipc-client` | Typed client for the engine IPC as the page reaches it through the Tauri core: calls, and event subscriptions with replay (Engine Spec §4.7) | E09-01 |
| `ui` | Design tokens and themed shadcn-vue components (UX §12) | E09-02 |
| `config-types` | TypeScript types generated from `schemas/veltrix/v1/` | E13 |
