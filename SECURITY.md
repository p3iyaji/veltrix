# Security policy

VELTRIX deploys software to production servers and stores credentials, so we treat security reports as the highest priority.

## Reporting a vulnerability
**Do not open a public issue.** Instead, use **GitHub private vulnerability reporting**: go to the repository's *Security* tab and choose *Report a vulnerability*.

Please include:
- the affected component (desktop, engine, packs, catalogue, schemas, release artefacts)
- the version or commit
- steps to reproduce, and the impact you expect

**Our response times during the founding phase:**

| Step | Target |
|---|---|
| Acknowledge the report | 3 working days |
| Initial assessment and severity | 7 days |
| Fix or mitigation for critical and high issues | 30 days |
| Public advisory | When a fixed release is available, or after 90 days, whichever comes first, unless we agree otherwise with you |

We credit reporters in the advisory unless you ask us not to. There is no bug bounty at present.

## Supported versions
VELTRIX is pre-release. Until 1.0, only the latest pre-release receives fixes. From 1.0, this table will list the supported release lines.

## Scope
**In scope:**
- **Engine:**
  - the IPC allow-list and authentication
  - permission and approval enforcement
  - the vault and secret masking
  - container isolation
  - SSH host-key pinning
  - deployment locks and recovery
- **Desktop app:** cases where the web view gains capabilities beyond the engine's IPC contract.
- **Catalogue and updates:** signature checks for the catalogue bundle and updates, and anti-rollback.
- **Generated files:** generated server configuration, such as Compose, Caddy and environment files.
- **Release and supply chain:** the release pipeline and supply chain of this repository.

**Out of scope:**
- **Vulnerabilities in the user's own application,** or in the images it chooses. VELTRIX surfaces these through its audit features.
- **Attacks that need an already-compromised user account on the desktop machine.** See accepted risks AR-01 to AR-08 in the [threat model](docs/security/threat-model.md).

## How we protect the project
These measures come from the threat model, SR-17 to SR-20:
- **Maintainer accounts:** hardware-key two-factor authentication on all maintainer accounts, with no SMS fallback.
- **Branches and tags:** `main` is protected, and release tags are signed.
- **Release builds** need approval in a protected environment.
- **CI:**
  - GitHub Actions are pinned by commit SHA
  - workflow tokens have least privilege
  - pull-request workflows have no secrets
- **Dependencies** are checked with `cargo-deny`, `cargo-audit`, `cargo-vet` and `pnpm audit`. Lock files are committed.
- **Signing keys** for updates, catalogue bundles and code are kept offline or in hardware, separately from GitHub.
