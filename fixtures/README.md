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
- **Build and boot:** the *Laravel build and boot* workflow runs `tools/ci/laravel-boot.sh` for each fixture with a `boot.json`. It:
  1. creates a real app from `laravel/laravel` at the fixture's version, in containers, with Composer's insecure-package block off (the pipeline audit reports advisories);
  2. renders the Dockerfile, Compose files and env files from the fixture's `expected.json` (the `laravel_boot` example);
  3. builds the image with the images in `laravel/boot-images.json` (pinned by digest);
  4. runs the migrations as a release task;
  5. starts `web`, checks the health path, `/` (when there's a frontend) and the non-root user;
  6. keeps the workers and scheduler up for 30 s.
