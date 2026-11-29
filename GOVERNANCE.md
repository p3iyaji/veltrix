# VELTRIX governance

## Founding phase (current)
VELTRIX has a **single maintainer**, the founder. The founder:
- owns the copyright in the code written so far and the VELTRIX trademarks
- decides on scope, releases and Architecture Decision Records (ADRs)
- acts as security contact and conduct contact

Decisions are recorded in Architecture Decision Records (ADRs) and specifications, and discussed in public issues where possible. Security matters are the exception and are handled privately (see [SECURITY.md](SECURITY.md)).

## Becoming a maintainer
Once outside contributions are open (see [CONTRIBUTING.md](CONTRIBUTING.md)), a contributor can be invited to become a maintainer when they have:
- made sustained, high-quality contributions over at least three months
- shown good judgement in reviews and in following the project's security rules
- agreed to the maintainer responsibilities below

The current maintainers make the invitation by consensus. A new maintainer is added to `.github/CODEOWNERS` for the areas they look after.

**Maintainer responsibilities:**
- Use hardware-key two-factor authentication on GitHub and any account with release access.
- Review pull requests in their areas.
- Follow the release process.
- Respond to security reports within the time limits in SECURITY.md.

## Decisions with more than one maintainer
- **Day-to-day:** lazy consensus on the pull request or issue.
- **Architecture:** a new or superseding ADR, which must be approved by a maintainer other than its author.
- **Disagreements:** if the maintainers can't agree, the founder decides until a steering structure is adopted. This section will be revised when there are three or more maintainers.

## Future home
The project may later move to a foundation or a company. The CLA lets contribution grants move with it. Released versions stay available under Apache-2.0.

## Contacts
| Purpose | Contact |
|---|---|
| Security vulnerabilities | GitHub private vulnerability reporting on this repository (see SECURITY.md) |
| Code of conduct | *To be published before the first public release. Until then, open a private security advisory and mark it "conduct".* |
| Trademark questions | *To be published with the trademark registration.* |
