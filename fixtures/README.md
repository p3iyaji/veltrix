# Golden sample apps

These are the test applications for discovery, template snapshots and end-to-end acceptance tests:
- **Laravel:** queues, scheduler, Vite, plus MySQL and PostgreSQL variants.
- **Node.js:** Express/NestJS, Next.js/Nuxt SSR, a Vite static SPA, and an app using Prisma migrations.
- **Hostile fixtures:** used for the discovery security tests.

They implement the golden-app requirements of the Project Discovery Specification and the acceptance test plan.

Keys or certificates under `fixtures/` must be **throwaway test material**, and must be named in the README of the fixture that uses them.
