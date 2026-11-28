# VELTRIX

**Build. Test. Ship.** A universal software delivery platform: a desktop app that discovers your project, builds and tests it in containers, and deploys it to your own Linux servers. You don't need a hosted service, and your code and credentials never leave your machine and your servers.

> **Status: pre-alpha, not usable yet.** The specifications are drafted and the repository skeleton is in place. Feature work starts with milestone M0 (see the [MVP backlog](docs/planning/mvp-backlog.md)). Nothing here is ready to install.

## What the first release (MVP) will do
- Import a **Laravel** or **Node.js** application (Express/NestJS servers, Next.js/Nuxt SSR, Vite static sites) and discover its stack, with the source of every finding shown.
- Configure dependencies visually and check version compatibility against a signed catalogue.
- Design CI/CD pipelines visually. Pipelines are stored as reviewable JSON in `.veltrix/` in your repository.
- Build and test in isolated containers. Works with Docker Engine, Docker Desktop, Podman, OrbStack, Colima and Rancher Desktop.
- Deploy over SSH to Ubuntu, Debian or AlmaLinux servers:
  - Caddy with automatic TLS
  - backups before migrations
  - readiness checks and a deployment diff
  - promotion of the **same tested image** to production
  - automatic recovery
- Run on macOS, Windows and Linux.

The full requirements are in the [PRD](docs/prd/VELTRIX-PRD-v1.1.md).

## Repository layout

```
apps/desktop/        Tauri + Vue 3 desktop app (UI)
engine/              Rust engine service: the only component that executes anything
  core/              binary `veltrix-engine`, lifecycle, IPC, jobs, storage
  discovery/ catalogue/ pipeline/ deploy/ adapters/ testkit/
packs/               first-party declarative technology packs (Laravel, Node.js, …)
schemas/             .veltrix JSON Schemas and SQLite DDL
catalogue/           catalogue source data and signing tooling
packages/            shared TypeScript packages
fixtures/            golden sample apps for tests
docs/                PRD, ADRs, specifications, threat model, UX, plans
tools/               repository tooling (schema validation, …)
```

R2 components (`apps/control-plane/`, `agents/linux-agent/`) will be added when Release 2 starts.

## Building from source

**Prerequisites:**
- **Rust:** install through [rustup](https://rustup.rs). The pinned version in `rust-toolchain.toml` is installed automatically.
- **Node.js:** an LTS release (see `.node-version`).
- **pnpm:** the version in `package.json` (`packageManager`). Run `corepack enable` if your Node.js ships Corepack, or install it with `npm i -g pnpm@<version>`.
- **Git** 2.34 or later.

```sh
cargo build --workspace          # engine
cargo test --workspace
cargo run -p veltrix-core --bin veltrix-engine -- version

pnpm install --frozen-lockfile   # desktop UI and tooling
pnpm -r build
pnpm validate:schemas            # checks schemas/veltrix examples
```

The desktop shell (Tauri) arrives with backlog story E09-01. Until then, `apps/desktop` builds as a web UI only.

## Documentation
- [PRD v1.1](docs/prd/VELTRIX-PRD-v1.1.md): requirements and architecture
- [Architecture decision records](docs/adr/README.md)
- [Specifications](docs/specs/): engine, configuration schemas, discovery, catalogue, deployment, SQLite
- [Threat model](docs/security/threat-model.md)
- [UX information architecture](docs/ux/information-architecture.md)
- [MVP backlog](docs/planning/mvp-backlog.md) and [acceptance test plan](docs/testing/acceptance-test-plan.md)

## Contributing
Outside pull requests can't be merged yet. They open once the Contributor Licence Agreement is published. Issues and discussion are welcome now. See [CONTRIBUTING.md](CONTRIBUTING.md).

## Security
Please report vulnerabilities privately. See [SECURITY.md](SECURITY.md).

## Licence
- Code: [Apache-2.0](LICENSE)
- Documentation: [CC BY 4.0](docs/LICENSE.md)

The VELTRIX name and logo are covered by [TRADEMARKS.md](TRADEMARKS.md).
