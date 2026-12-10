# Golden sample apps

These are the test applications for discovery, template snapshots and end-to-end acceptance tests:
- **Laravel:** queues, scheduler, Vite, plus MySQL and PostgreSQL variants.
- **Node.js:** Express/NestJS, Next.js/Nuxt SSR, a Vite static SPA, and an app using Prisma migrations.
- **Hostile fixtures:** used for the discovery security tests.

They implement the golden-app requirements of the Project Discovery Specification and the acceptance test plan.

Keys or certificates under `fixtures/` must be **throwaway test material**, and must be named in the README of the fixture that uses them.

## Laravel (E15-07)

| Fixture | Covers | Booted in CI |
|---|---|---|
| `laravel-13-mysql-redis` | Laravel 13, Pest, Vite, MySQL, Redis queue/cache/sessions (phpredis), scheduler, `/up` | yes |
| `laravel-12-horizon-pgsql` | Laravel 12, Horizon, PostgreSQL, Larastan, Pint | yes |
| `laravel-11-sqlite-eol` | Laravel 11 (out of support), SQLite, database queue | yes |
| `laravel-10-sqlite-kernel` | Laravel 10, `Kernel.php` schedule, Mix, no `/up` | no (discovery only) |
| `laravel-13-api-octane` | Laravel 13, API only, Octane installed | yes |

- **Discovery:** each fixture holds the files discovery reads, hand-written but realistic, and an `expected.json`:
  - `fields`: what discovery must propose;
  - `ambiguous`: the fields that must ask for confirmation;
  - `warnings`: the warning codes;
  - `known_wrong`: misses accepted for now, each with a reason.

  `discovery::golden_tests` checks every fixture on every change.
- **Build and boot:** the *Golden apps build and boot* workflow (`golden-boot.yml`) runs `tools/ci/laravel-boot.sh` for the Laravel fixtures with a `boot.json`. It:
  1. creates a real app from `laravel/laravel` at the fixture's version, in containers, with Composer's insecure-package block off (the pipeline audit reports advisories);
  2. renders the Dockerfile, Compose files and env files from the fixture's `expected.json` (the `laravel_boot` example);
  3. builds the image with the images in `laravel/boot-images.json` (pinned by digest);
  4. runs the migrations as a release task;
  5. starts `web`, checks the health path, `/` (when there's a frontend) and the non-root user;
  6. keeps the workers and scheduler up for 30 s.

## Node.js, Python and Java (E16-07)

| Fixture | Covers | Booted in CI |
|---|---|---|
| `express-prisma-pg` | Express, Prisma on PostgreSQL, npm, Jest | no |
| `nestjs-typeorm-mysql` | NestJS, TypeORM with its script, MySQL, pnpm, ESLint, TypeScript | no |
| `fastify-knex-sqlite` | Fastify, Knex, SQLite, Yarn 1 | yes, with its migration |
| `next-standalone-prisma` | Next.js standalone, Prisma, a BullMQ worker script | yes, web only |
| `next-static-export` | Next.js `output: 'export'` | no |
| `nuxt-ssr` | Nuxt 3 SSR, Yarn Berry through Corepack | yes |
| `vite-react-spa`, `vite-vue-spa` | Static SPAs; a custom `outDir` in the Vue one | no |
| `astro-static`, `astro-ssr-node` | Astro's static output; server output → unsupported | no |
| `pnpm-turbo-monorepo` | Two apps and a shared package | no |
| `conflicting-locks` | npm and Yarn lock files | no |
| `python-django`, `spring-boot` | The Release 2 messages | no |

- **Discovery:** the same `expected.json` and test as the Laravel fixtures. Their lock files list no packages: Node.js discovery reads only which lock file exists (and Yarn's header), and listing hand-picked versions made dependency review flag advisories in test data (owner decision 2026-12-10).
- **Build and boot:** the workflow's `node` job runs `tools/ci/node-boot.sh` for the three runnable fixtures. Their committed lock files are hand-written for discovery, so the job makes a real one in a container, with install scripts off. Then it renders and builds with the E16-05 templates (the `node_boot` example), runs the migration release task for server apps, starts `web`, and checks the health path and a non-root user. A server app's workers must stay up for 30 s.
- **Next.js's standalone image** holds only the server, not its migration CLI or worker scripts, so the Next.js fixture boots `web` only. That's a known limit of the standalone template.
