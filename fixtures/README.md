# Golden sample apps

These are the test applications for discovery, template snapshots and end-to-end acceptance tests:
- **Laravel:** queues, scheduler, Vite, plus MySQL and PostgreSQL variants.
- **Node.js:** Express/NestJS, Next.js/Nuxt SSR, a Vite static SPA, and an app using Prisma migrations.
- **Hostile fixtures:** used for the discovery security tests.

See the [Project Discovery Specification](../docs/specs/project-discovery-specification.md) §19 and the [acceptance test plan](../docs/testing/acceptance-test-plan.md).

Keys or certificates under `fixtures/` must be **throwaway test material**, and must be named in the README of the fixture that uses them.
