# First-party technology packs

Declarative packs: detectors, catalogue mappings, templates and validation rules. They're compiled into the engine with `include_str!` and validated at build time (Engine Spec §5.1). The MVP packs are:
- `php`
- `laravel`
- `nodejs`
- `docker`
- `mysql`
- `postgresql`
- `redis`
- `caddy`

The pack format is defined by the Project Discovery and Catalogue specifications. The first packs arrive with epics E15 (Laravel) and E16 (Node.js). Packs never execute project code (SR-04).
