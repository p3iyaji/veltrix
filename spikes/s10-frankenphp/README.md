# Spike S10: FrankenPHP with Laravel apps

Builds four Laravel apps (13 + MySQL/Redis, 12 + PostgreSQL/Horizon, 11 + SQLite, 13 API-only
with Octane installed) on FrankenPHP following the Catalogue Spec §17.1 template, plus the
php-apache fallback and PHP 8.6, and probes health, DB, cache, sessions, queue worker,
scheduler, static assets, uploads, proxy headers, throughput and memory.

Result: FrankenPHP stays the default; php-apache works as the fallback. Template findings:
trusted proxies, upload limits, `optimize` at process start (not as a release task),
Composer on the runtime base, preview status for new PHP minors (phpredis vs PHP 8.6).

```sh
W=/tmp/s10
./make-apps.sh $W          # skeletons via composer --no-install --no-scripts; locks resolved in containers
./run.sh $W                # all variants, or e.g. ./run.sh $W A-fp85 B-fp84
```
