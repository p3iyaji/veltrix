# Contributing to VELTRIX

Thank you for your interest. VELTRIX is in its founding phase with a single maintainer (see [GOVERNANCE.md](GOVERNANCE.md)).

## Current status: outside code contributions are not open yet

Contributions will be governed by a **Contributor Licence Agreement (CLA)**. It grants the project a licence to your contribution; it doesn't transfer your copyright. **No outside pull request will be merged until the CLA is published.** This will happen before the first public alpha, or sooner if real contributions arrive. Please don't spend time on a large pull request before then; it can't be accepted.

**Our commitment:** every released version of VELTRIX stays available under Apache-2.0. The CLA exists so the project can move to a future foundation or company. It is not there to close the code.

## What you can do now
- **Report bugs and request features** using the issue templates.
- **Comment on the specifications.** The design is documented in `docs/`. Questions, gaps and contradictions are valuable at this stage.
- **Report security issues privately.** See [SECURITY.md](SECURITY.md). Never use a public issue for these.

## How work is organised
- **Requirements:** [PRD](docs/prd/VELTRIX-PRD-v1.1.md).
- **Decisions:** [ADRs](docs/adr/README.md). A change that contradicts an accepted ADR needs a new ADR, written from `docs/adr/0000-template.md`.
- **Work items:** the [MVP backlog](docs/planning/mvp-backlog.md), where story IDs look like `E03-01`. Reference the story ID in the branch name and pull request.
- **Definition of Done:** backlog §11.

## Development workflow (maintainers, and contributors once the CLA is live)
1. **Branches:** branch from `main` and name the branch `<story-id>-short-description`. Don't push directly to `main`.
2. **Commits:** keep them small and focused, with present-tense messages (`engine: add lifecycle states`). Sign your commits.
3. **Local checks** must pass before you open a pull request:
   ```sh
   cargo fmt --all --check
   cargo clippy --workspace --all-targets -- -D warnings
   cargo test --workspace
   pnpm install --frozen-lockfile && pnpm -r lint && pnpm -r typecheck && pnpm -r build
   pnpm validate:schemas
   ```
4. **Pull requests:** fill in the template. CI must be green. Code-owner review is required for `engine/`, `packs/`, `schemas/` and `.github/workflows/`.
5. **New dependencies:** justify every new Rust crate or npm package in the pull request. It must pass `cargo deny check` and `cargo vet` (Rust) or `pnpm audit` (npm). Prefer well-maintained crates with few dependencies.

## Rules that are never relaxed
These come from the [threat model](docs/security/threat-model.md).
- **The UI never runs commands.** Every side effect goes through an engine operation on the allow-list (Engine Service Specification §4).
- **Secrets are never** logged, returned to the UI, written to `.veltrix/`, or put in command arguments.
- **High-risk operations** need a native confirmation dialog from the engine. A web-view dialog is not enough.
- **No telemetry** without opt-in.
- **Test-only features stay out of releases.** The `e2e-confirm` Cargo feature is one example; it must never be enabled in a release build.

## Documentation licence
Documentation contributions are licensed under CC BY 4.0. Code contributions are licensed under Apache-2.0, under the terms of the CLA.
