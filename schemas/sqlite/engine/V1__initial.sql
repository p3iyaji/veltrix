-- VELTRIX engine database (engine.db), schema version 1
-- Reference DDL for the SQLite Schema Specification.
-- Conventions:
--   * STRICT tables; ids are UUIDv7 as 16-byte BLOBs; timestamps are ISO 8601 UTC TEXT
--     ('YYYY-MM-DDTHH:MM:SS.sssZ'); hashes are TEXT 'sha256:<hex>'; JSON is TEXT checked with json_valid().
--   * History tables are append-only (triggers). Deletion only by the retention task, which sets
--     engine_flags('retention') = 1 inside its own transaction.
--   * No secret values anywhere in this file's tables. Secret values live in vault.db.

PRAGMA auto_vacuum = INCREMENTAL;   -- must run before the first table is created
PRAGMA foreign_keys = ON;

-- ---------------------------------------------------------------- meta
CREATE TABLE engine_meta (
  key   TEXT PRIMARY KEY,
  value TEXT NOT NULL
) STRICT;

CREATE TABLE engine_flags (
  name   TEXT PRIMARY KEY CHECK (name IN ('retention')),
  active INTEGER NOT NULL DEFAULT 0 CHECK (active IN (0, 1))
) STRICT;
INSERT INTO engine_flags (name, active) VALUES ('retention', 0);

CREATE TABLE settings (
  scope      TEXT NOT NULL,            -- 'global' or 'project:<uuid hex>'
  key        TEXT NOT NULL,
  value      TEXT NOT NULL CHECK (json_valid(value)),
  updated_at TEXT NOT NULL,
  PRIMARY KEY (scope, key)
) STRICT;

-- ---------------------------------------------------------------- workspaces, repositories, projects
CREATE TABLE workspaces (
  id          BLOB PRIMARY KEY CHECK (length(id) = 16),
  name        TEXT NOT NULL CHECK (length(name) BETWEEN 1 AND 100),
  created_at  TEXT NOT NULL,
  archived_at TEXT
) STRICT;

CREATE TABLE repositories (
  id                BLOB PRIMARY KEY CHECK (length(id) = 16),
  path              TEXT NOT NULL UNIQUE,          -- absolute path on this machine
  git_config_trust  TEXT NOT NULL DEFAULT 'none_needed'
                    CHECK (git_config_trust IN ('none_needed', 'trusted', 'untrusted')),
  git_config_hash   TEXT,                          -- hash of executable keys reviewed (SR-03)
  trusted_at        TEXT,
  created_at        TEXT NOT NULL
) STRICT;

CREATE TABLE projects (
  id                         BLOB PRIMARY KEY CHECK (length(id) = 16),
  workspace_id               BLOB NOT NULL REFERENCES workspaces(id),
  repository_id              BLOB NOT NULL REFERENCES repositories(id),
  root                       TEXT NOT NULL DEFAULT '.',
  name                       TEXT NOT NULL,
  slug                       TEXT NOT NULL CHECK (slug GLOB '[a-z]*' AND slug NOT GLOB '*[^a-z0-9-]*'),
  language                   TEXT CHECK (language IN ('php', 'node')),
  framework                  TEXT,
  app_type                   TEXT CHECK (app_type IN ('server', 'ssr', 'static')),
  status                     TEXT NOT NULL DEFAULT 'active' CHECK (status IN ('active', 'archived')),
  active_profile_version_id  BLOB,
  last_config_hash           TEXT,
  config_valid               INTEGER CHECK (config_valid IN (0, 1)),
  created_at                 TEXT NOT NULL,
  archived_at                TEXT,
  UNIQUE (repository_id, root)
) STRICT;
CREATE INDEX projects_workspace ON projects (workspace_id, status);

CREATE TABLE environments (
  id          BLOB PRIMARY KEY CHECK (length(id) = 16),
  project_id  BLOB NOT NULL REFERENCES projects(id),
  name        TEXT NOT NULL,
  kind        TEXT NOT NULL CHECK (kind IN ('local', 'development', 'testing', 'staging', 'production')),
  created_at  TEXT NOT NULL,
  removed_at  TEXT,                                -- file deleted from .veltrix/environments/
  UNIQUE (project_id, name)
) STRICT;

-- ---------------------------------------------------------------- discovery and configuration
CREATE TABLE project_profile_versions (
  id                     BLOB PRIMARY KEY CHECK (length(id) = 16),
  project_id             BLOB NOT NULL REFERENCES projects(id),
  job_id                 BLOB NOT NULL,
  head_sha               TEXT,
  dirty                  INTEGER NOT NULL CHECK (dirty IN (0, 1)),
  engine_version         TEXT NOT NULL,
  pack_versions          TEXT NOT NULL CHECK (json_valid(pack_versions)),
  catalogue_version      TEXT NOT NULL,
  facts                  TEXT NOT NULL CHECK (json_valid(facts)),
  proposal               TEXT NOT NULL CHECK (json_valid(proposal)),
  requires_confirmation  TEXT NOT NULL CHECK (json_valid(requires_confirmation)),
  confirmed_at           TEXT,                     -- set once
  confirmed_config_hash  TEXT,                     -- set once
  created_at             TEXT NOT NULL
) STRICT;
CREATE INDEX profile_versions_project ON project_profile_versions (project_id, created_at);

CREATE TABLE discovery_dismissals (
  project_id     BLOB NOT NULL REFERENCES projects(id),
  field          TEXT NOT NULL,
  value_hash     TEXT NOT NULL,
  evidence_hash  TEXT NOT NULL,
  dismissed_at   TEXT NOT NULL,
  PRIMARY KEY (project_id, field, value_hash, evidence_hash)
) STRICT;

CREATE TABLE config_snapshots (                     -- parsed .veltrix/ by configuration hash (cache)
  config_hash      TEXT PRIMARY KEY,
  schema_versions  TEXT NOT NULL CHECK (json_valid(schema_versions)),
  parsed           TEXT NOT NULL CHECK (json_valid(parsed)),   -- upgraded in memory to current versions
  created_at       TEXT NOT NULL
) STRICT;

CREATE TABLE config_validations (                   -- cache; prunable
  id             BLOB PRIMARY KEY CHECK (length(id) = 16),
  project_id     BLOB NOT NULL REFERENCES projects(id),
  commit_sha     TEXT,                              -- NULL = working tree
  config_hash    TEXT NOT NULL,
  findings       TEXT NOT NULL CHECK (json_valid(findings)),
  error_count    INTEGER NOT NULL,
  warning_count  INTEGER NOT NULL,
  created_at     TEXT NOT NULL
) STRICT;
CREATE INDEX config_validations_lookup ON config_validations (project_id, config_hash);

CREATE TABLE config_approvals (                     -- sensitive-configuration gate (SR-02); append-only
  id                 BLOB PRIMARY KEY CHECK (length(id) = 16),
  project_id         BLOB NOT NULL REFERENCES projects(id),
  config_hash        TEXT NOT NULL,
  sensitive_changes  TEXT NOT NULL CHECK (json_valid(sensitive_changes)),
  approval_id        BLOB,                          -- approvals.id when a confirmation was needed
  approved_at        TEXT NOT NULL
) STRICT;
CREATE INDEX config_approvals_latest ON config_approvals (project_id, approved_at);

-- ---------------------------------------------------------------- catalogue
CREATE TABLE catalogue_versions (
  version          TEXT PRIMARY KEY,
  sequence         INTEGER NOT NULL UNIQUE,
  published_at     TEXT NOT NULL,
  expires_at       TEXT NOT NULL,
  key_id           TEXT NOT NULL,
  manifest_sha256  TEXT NOT NULL,
  local_path       TEXT NOT NULL,
  is_head          INTEGER NOT NULL DEFAULT 0 CHECK (is_head IN (0, 1)),
  source           TEXT NOT NULL CHECK (source IN ('baseline', 'download', 'archive')),
  fetched_at       TEXT NOT NULL
) STRICT;
CREATE UNIQUE INDEX catalogue_single_head ON catalogue_versions (is_head) WHERE is_head = 1;

-- ---------------------------------------------------------------- jobs and history
CREATE TABLE jobs (
  id              BLOB PRIMARY KEY CHECK (length(id) = 16),     -- = operation_id
  kind            TEXT NOT NULL,
  parent_id       BLOB REFERENCES jobs(id),
  project_id      BLOB REFERENCES projects(id),
  environment_id  BLOB REFERENCES environments(id),
  state           TEXT NOT NULL CHECK (state IN ('queued', 'preparing', 'running', 'waiting_approval',
                    'cancelling', 'succeeded', 'failed', 'timed_out', 'cancelled', 'skipped', 'interrupted')),
  input_hash      TEXT NOT NULL,
  input           TEXT NOT NULL CHECK (json_valid(input)),          -- validated input; never secrets
  commit_sha      TEXT,
  config_hash     TEXT,
  attempt         INTEGER NOT NULL DEFAULT 1 CHECK (attempt >= 1),
  checkpoint      TEXT,
  correlation_id  BLOB NOT NULL CHECK (length(correlation_id) = 16),
  timeout_at      TEXT,
  created_at      TEXT NOT NULL,
  started_at      TEXT,
  finished_at     TEXT,
  result          TEXT CHECK (result IS NULL OR json_valid(result)),
  error           TEXT CHECK (error IS NULL OR json_valid(error))
) STRICT;
CREATE INDEX jobs_active ON jobs (state) WHERE state NOT IN ('succeeded', 'failed', 'timed_out', 'cancelled', 'skipped');
CREATE INDEX jobs_project ON jobs (project_id, created_at);
CREATE INDEX jobs_parent ON jobs (parent_id);

CREATE TABLE state_transitions (
  id              BLOB PRIMARY KEY CHECK (length(id) = 16),
  entity_type     TEXT NOT NULL CHECK (entity_type IN ('job', 'pipeline_run', 'deployment', 'approval', 'change_plan')),
  entity_id       BLOB NOT NULL CHECK (length(entity_id) = 16),
  from_state      TEXT,
  to_state        TEXT NOT NULL,
  reason          TEXT,
  correlation_id  BLOB NOT NULL,
  at              TEXT NOT NULL
) STRICT;
CREATE INDEX state_transitions_entity ON state_transitions (entity_type, entity_id, at);

CREATE TABLE idempotency_keys (                     -- 24 h; prunable
  method      TEXT NOT NULL,
  key         TEXT NOT NULL,
  input_hash  TEXT NOT NULL,
  response    TEXT NOT NULL CHECK (json_valid(response)),
  created_at  TEXT NOT NULL,
  expires_at  TEXT NOT NULL,
  PRIMARY KEY (method, key)
) STRICT;

CREATE TABLE confirmation_challenges (              -- single-use; prunable after expiry
  id          BLOB PRIMARY KEY CHECK (length(id) = 16),
  operation   TEXT NOT NULL,
  summary     TEXT NOT NULL,
  bindings    TEXT NOT NULL CHECK (json_valid(bindings)),
  token_hash  TEXT,                                 -- hash of the issued confirmation token
  created_at  TEXT NOT NULL,
  expires_at  TEXT NOT NULL,
  used_at     TEXT
) STRICT;

CREATE TABLE log_index (                            -- job logs live in files (Engine Spec §9.3); prunable
  job_id      BLOB PRIMARY KEY REFERENCES jobs(id),
  path        TEXT NOT NULL,
  line_count  INTEGER NOT NULL DEFAULT 0,
  byte_size   INTEGER NOT NULL DEFAULT 0,
  first_ts    TEXT,
  last_ts     TEXT,
  truncated   INTEGER NOT NULL DEFAULT 0 CHECK (truncated IN (0, 1)),
  created_at  TEXT NOT NULL
) STRICT;

-- ---------------------------------------------------------------- pipelines
CREATE TABLE pipeline_runs (
  id             BLOB PRIMARY KEY REFERENCES jobs(id),
  project_id     BLOB NOT NULL REFERENCES projects(id),
  number         INTEGER NOT NULL,                  -- per-project run number shown in the UI
  trigger_type   TEXT NOT NULL CHECK (trigger_type IN ('manual', 'git_poll', 'git_hook', 'schedule', 'rerun')),
  trigger_detail TEXT CHECK (trigger_detail IS NULL OR json_valid(trigger_detail)),
  ref_name       TEXT,
  commit_sha     TEXT NOT NULL,
  config_hash    TEXT NOT NULL,
  pipeline_name  TEXT NOT NULL,
  state          TEXT NOT NULL,                     -- cache of the latest state transition
  release_id     BLOB,                              -- set once when the build produces a release
  created_at     TEXT NOT NULL,
  finished_at    TEXT,
  UNIQUE (project_id, number)
) STRICT;
CREATE INDEX pipeline_runs_project ON pipeline_runs (project_id, created_at);
CREATE INDEX pipeline_runs_commit ON pipeline_runs (project_id, commit_sha);

CREATE TABLE pipeline_jobs (
  id            BLOB PRIMARY KEY REFERENCES jobs(id),
  run_id        BLOB NOT NULL REFERENCES pipeline_runs(id),
  stage_id      TEXT NOT NULL,
  stage_type    TEXT NOT NULL,
  attempt       INTEGER NOT NULL DEFAULT 1,
  image_ref     TEXT,
  image_digest  TEXT,                               -- resolved digest actually used
  network       TEXT CHECK (network IN ('none', 'internal', 'egress')),
  exit_code     INTEGER,
  state         TEXT NOT NULL,
  started_at    TEXT,
  finished_at   TEXT,
  UNIQUE (run_id, stage_id, attempt)
) STRICT;

CREATE TABLE test_reports (
  id               BLOB PRIMARY KEY CHECK (length(id) = 16),
  pipeline_job_id  BLOB NOT NULL REFERENCES pipeline_jobs(id),
  format           TEXT NOT NULL CHECK (format IN ('junit', 'coverage')),
  tests            INTEGER, failures INTEGER, errors INTEGER, skipped INTEGER,
  duration_ms      INTEGER,
  summary          TEXT NOT NULL CHECK (json_valid(summary)),
  artifact_id      BLOB,
  created_at       TEXT NOT NULL
) STRICT;

CREATE TABLE trigger_state (                        -- polling and schedules (mutable)
  project_id     BLOB NOT NULL REFERENCES projects(id),
  trigger_key    TEXT NOT NULL,                      -- e.g. 'git_poll:origin:main', 'schedule:0 3 * * *'
  last_seen_sha  TEXT,
  last_fired_at  TEXT,
  next_due_at    TEXT,
  missed_count   INTEGER NOT NULL DEFAULT 0,
  updated_at     TEXT NOT NULL,
  PRIMARY KEY (project_id, trigger_key)
) STRICT;

-- ---------------------------------------------------------------- compatibility
CREATE TABLE compatibility_reports (
  id                 BLOB PRIMARY KEY CHECK (length(id) = 16),
  project_id         BLOB NOT NULL REFERENCES projects(id),
  job_id             BLOB REFERENCES jobs(id),
  level              INTEGER NOT NULL CHECK (level IN (1, 2)),
  commit_sha         TEXT,
  config_hash        TEXT NOT NULL,
  catalogue_version  TEXT NOT NULL,
  targets            TEXT NOT NULL CHECK (json_valid(targets)),
  passed INTEGER NOT NULL, failed INTEGER NOT NULL, warning INTEGER NOT NULL,
  not_run INTEGER NOT NULL, unknown INTEGER NOT NULL,
  created_at         TEXT NOT NULL
) STRICT;
CREATE INDEX compat_reports_project ON compatibility_reports (project_id, config_hash, level);

CREATE TABLE compatibility_checks (
  id              BLOB PRIMARY KEY CHECK (length(id) = 16),
  report_id       BLOB NOT NULL REFERENCES compatibility_reports(id),
  check_id        TEXT NOT NULL,
  status          TEXT NOT NULL CHECK (status IN ('passed', 'failed', 'warning', 'not_run', 'unknown')),
  message         TEXT NOT NULL,
  evidence        TEXT CHECK (evidence IS NULL OR json_valid(evidence)),
  explanation_id  TEXT,
  fix             TEXT CHECK (fix IS NULL OR json_valid(fix))
) STRICT;
CREATE INDEX compat_checks_report ON compatibility_checks (report_id);

-- ---------------------------------------------------------------- credentials and secrets (metadata only)
CREATE TABLE credentials (
  id            BLOB PRIMARY KEY CHECK (length(id) = 16),
  kind          TEXT NOT NULL CHECK (kind IN ('ssh_key', 'registry', 'git_https', 'git_ssh_key', 's3')),
  label         TEXT NOT NULL,
  public_part   TEXT,                               -- public key or user name; never the secret
  fingerprint   TEXT,
  vault_id      BLOB NOT NULL CHECK (length(vault_id) = 16),   -- vault.db secrets.id
  created_at    TEXT NOT NULL,
  revoked_at    TEXT
) STRICT;

CREATE TABLE secret_refs (
  id               BLOB PRIMARY KEY CHECK (length(id) = 16),     -- = vault.db secrets.id
  project_id       BLOB NOT NULL REFERENCES projects(id),
  scope_kind       TEXT NOT NULL CHECK (scope_kind IN ('pipeline', 'environment')),
  scope_name       TEXT NOT NULL DEFAULT '',                     -- environment name, '' for pipeline
  name             TEXT NOT NULL CHECK (name GLOB '[A-Z_]*' AND name NOT GLOB '*[^A-Z0-9_]*'),
  description      TEXT,
  current_version  INTEGER NOT NULL CHECK (current_version >= 1),
  created_at       TEXT NOT NULL,
  updated_at       TEXT NOT NULL,
  deleted_at       TEXT,
  UNIQUE (project_id, scope_kind, scope_name, name)
) STRICT;

-- ---------------------------------------------------------------- servers
CREATE TABLE servers (
  id                     BLOB PRIMARY KEY CHECK (length(id) = 16),
  label                  TEXT NOT NULL UNIQUE,      -- the "target" name used in .veltrix/environments
  host                   TEXT NOT NULL,             -- host name or IP: lives here, never in the repository
  port                   INTEGER NOT NULL DEFAULT 22 CHECK (port BETWEEN 1 AND 65535),
  admin_user             TEXT,
  admin_credential_id    BLOB REFERENCES credentials(id),
  deploy_user            TEXT NOT NULL DEFAULT 'veltrix',
  deploy_credential_id   BLOB REFERENCES credentials(id),
  jump_server_id         BLOB REFERENCES servers(id),
  expected_fingerprint   TEXT,                       -- SR-08
  os_id TEXT, os_version TEXT, arch TEXT CHECK (arch IS NULL OR arch IN ('x86_64', 'arm64')),
  created_at             TEXT NOT NULL,
  removed_at             TEXT
) STRICT;

CREATE TABLE deploy_targets (                       -- machine-specific binding: target name -> server
  project_id   BLOB NOT NULL REFERENCES projects(id),
  target_name  TEXT NOT NULL,
  server_id    BLOB NOT NULL REFERENCES servers(id),
  bound_at     TEXT NOT NULL,
  PRIMARY KEY (project_id, target_name)
) STRICT;

CREATE TABLE server_host_keys (
  id                    BLOB PRIMARY KEY CHECK (length(id) = 16),
  server_id             BLOB NOT NULL REFERENCES servers(id),
  key_type              TEXT NOT NULL,
  fingerprint_sha256    TEXT NOT NULL,
  public_key            TEXT NOT NULL,
  trusted_at            TEXT NOT NULL,
  trusted_by_operation  BLOB NOT NULL,
  superseded_at         TEXT                         -- set once
) STRICT;
CREATE UNIQUE INDEX host_keys_current ON server_host_keys (server_id) WHERE superseded_at IS NULL;

CREATE TABLE inspection_reports (                   -- last 10 per server; prunable
  id               BLOB PRIMARY KEY CHECK (length(id) = 16),
  server_id        BLOB NOT NULL REFERENCES servers(id),
  job_id           BLOB REFERENCES jobs(id),
  scope            TEXT NOT NULL CHECK (scope IN ('full', 'quick')),
  facts            TEXT NOT NULL CHECK (json_valid(facts)),
  inspection_hash  TEXT NOT NULL,
  verdicts         TEXT NOT NULL CHECK (json_valid(verdicts)),
  created_at       TEXT NOT NULL
) STRICT;
CREATE INDEX inspection_reports_server ON inspection_reports (server_id, created_at);

CREATE TABLE change_plans (
  id                         BLOB PRIMARY KEY CHECK (length(id) = 16),
  server_id                  BLOB NOT NULL REFERENCES servers(id),
  template                   TEXT NOT NULL,
  template_version           TEXT NOT NULL,
  purpose                    TEXT NOT NULL,
  based_on_inspection_hash   TEXT NOT NULL,
  plan_hash                  TEXT NOT NULL,
  state                      TEXT NOT NULL CHECK (state IN ('draft', 'proposed', 'approved', 'applying',
                               'applied', 'failed', 'rejected', 'expired', 'invalidated')),
  approval_id                BLOB,
  created_at                 TEXT NOT NULL,
  finished_at                TEXT
) STRICT;

CREATE TABLE change_plan_steps (                    -- immutable
  id            BLOB PRIMARY KEY CHECK (length(id) = 16),
  plan_id       BLOB NOT NULL REFERENCES change_plans(id),
  seq           INTEGER NOT NULL,
  key           TEXT NOT NULL,
  description   TEXT NOT NULL,
  action        TEXT NOT NULL,
  params        TEXT NOT NULL CHECK (json_valid(params)),
  commands_preview TEXT NOT NULL CHECK (json_valid(commands_preview)),
  privileged    INTEGER NOT NULL CHECK (privileged IN (0, 1)),
  risk          TEXT NOT NULL CHECK (risk IN ('low', 'medium', 'high')),
  reverse_action TEXT,
  UNIQUE (plan_id, seq)
) STRICT;

CREATE TABLE change_plan_step_runs (                -- append-only
  id           BLOB PRIMARY KEY CHECK (length(id) = 16),
  step_id      BLOB NOT NULL REFERENCES change_plan_steps(id),
  job_id       BLOB NOT NULL REFERENCES jobs(id),
  outcome      TEXT NOT NULL CHECK (outcome IN ('already_satisfied', 'succeeded', 'failed', 'reversed')),
  detail       TEXT CHECK (detail IS NULL OR json_valid(detail)),
  started_at   TEXT NOT NULL,
  finished_at  TEXT NOT NULL
) STRICT;

-- ---------------------------------------------------------------- artefacts and releases
CREATE TABLE artifacts (
  id            BLOB PRIMARY KEY CHECK (length(id) = 16),
  digest        TEXT NOT NULL UNIQUE,
  kind          TEXT NOT NULL CHECK (kind IN ('image_tarball', 'static_archive', 'release_archive', 'sbom', 'test_report')),
  size          INTEGER NOT NULL,
  local_path    TEXT,                               -- NULL once removed from the local store
  created_at    TEXT NOT NULL,
  last_used_at  TEXT NOT NULL
) STRICT;

CREATE TABLE releases (                             -- immutable
  id                  BLOB PRIMARY KEY CHECK (length(id) = 16),
  project_id          BLOB NOT NULL REFERENCES projects(id),
  rid                 TEXT NOT NULL,
  run_id              BLOB NOT NULL REFERENCES pipeline_runs(id),
  commit_sha          TEXT NOT NULL,
  config_hash         TEXT NOT NULL,
  dependencies_hash   TEXT NOT NULL,
  catalogue_version   TEXT NOT NULL,
  digest              TEXT NOT NULL,                -- image ID or archive SHA-256 (Deployment Spec §6.1)
  digest_kind         TEXT NOT NULL CHECK (digest_kind IN ('image_id', 'archive_sha256')),
  platform            TEXT NOT NULL CHECK (platform IN ('linux/amd64', 'linux/arm64')),
  registry_digest     TEXT,                         -- manifest digest when pushed to a registry
  source_image_id     TEXT,                         -- for release-directory archives
  resolved_images     TEXT NOT NULL CHECK (json_valid(resolved_images)),
  sbom_artifact_id    BLOB REFERENCES artifacts(id),
  smoke_test          TEXT NOT NULL CHECK (smoke_test IN ('passed', 'failed', 'not_run')),
  author              TEXT NOT NULL,
  created_at          TEXT NOT NULL,
  UNIQUE (project_id, rid)
) STRICT;
CREATE INDEX releases_digest ON releases (project_id, digest);

CREATE TABLE release_artifacts (
  release_id   BLOB NOT NULL REFERENCES releases(id),
  artifact_id  BLOB NOT NULL REFERENCES artifacts(id),
  role         TEXT NOT NULL CHECK (role IN ('image', 'archive', 'sbom', 'test_report')),
  PRIMARY KEY (release_id, artifact_id)
) STRICT;

-- ---------------------------------------------------------------- deployments
CREATE TABLE readiness_reports (
  id              BLOB PRIMARY KEY CHECK (length(id) = 16),
  project_id      BLOB NOT NULL REFERENCES projects(id),
  environment_id  BLOB NOT NULL REFERENCES environments(id),
  release_id      BLOB NOT NULL REFERENCES releases(id),
  server_id       BLOB REFERENCES servers(id),
  report          TEXT NOT NULL CHECK (json_valid(report)),
  report_hash     TEXT NOT NULL,
  passed INTEGER NOT NULL, failed INTEGER NOT NULL, warning INTEGER NOT NULL,
  not_run INTEGER NOT NULL, unknown INTEGER NOT NULL,
  blocking        INTEGER NOT NULL CHECK (blocking IN (0, 1)),
  created_at      TEXT NOT NULL
) STRICT;

CREATE TABLE deployment_diffs (
  id               BLOB PRIMARY KEY CHECK (length(id) = 16),
  project_id       BLOB NOT NULL REFERENCES projects(id),
  environment_id   BLOB NOT NULL REFERENCES environments(id),
  from_release_rid TEXT,                             -- from the server's state.json; may be from another machine
  from_digest      TEXT,
  to_release_id    BLOB NOT NULL REFERENCES releases(id),
  diff             TEXT NOT NULL CHECK (json_valid(diff)),
  diff_hash        TEXT NOT NULL,
  created_at       TEXT NOT NULL
) STRICT;

CREATE TABLE approvals (
  id                  BLOB PRIMARY KEY CHECK (length(id) = 16),
  subject_type        TEXT NOT NULL CHECK (subject_type IN ('deployment', 'change_plan', 'pipeline_gate',
                        'config_change', 'backup_restore', 'lock_takeover', 'host_key', 'vault_export')),
  subject_id          BLOB NOT NULL,
  bindings            TEXT NOT NULL CHECK (json_valid(bindings)),   -- e.g. digest, diff_hash, environment, server
  binding_hash        TEXT NOT NULL,
  state               TEXT NOT NULL CHECK (state IN ('pending', 'approved', 'rejected', 'expired', 'invalidated', 'consumed')),
  requested_at        TEXT NOT NULL,
  expires_at          TEXT,
  decided_at          TEXT,                          -- set once
  decided_by          TEXT,                          -- 'local-user' in the MVP
  device_auth         INTEGER CHECK (device_auth IN (0, 1)),
  native_dialog       INTEGER CHECK (native_dialog IN (0, 1)),
  invalidated_reason  TEXT,
  consumed_at         TEXT
) STRICT;
CREATE INDEX approvals_subject ON approvals (subject_type, subject_id);
CREATE INDEX approvals_pending ON approvals (state) WHERE state = 'pending';

CREATE TABLE deployments (
  id                   BLOB PRIMARY KEY REFERENCES jobs(id),
  project_id           BLOB NOT NULL REFERENCES projects(id),
  environment_id       BLOB NOT NULL REFERENCES environments(id),
  server_id            BLOB REFERENCES servers(id),   -- NULL for local environments
  release_id           BLOB NOT NULL REFERENCES releases(id),
  kind                 TEXT NOT NULL CHECK (kind IN ('deploy', 'rollback')),
  method               TEXT NOT NULL CHECK (method IN ('compose', 'release_directory', 'static', 'local')),
  state                TEXT NOT NULL CHECK (state IN ('queued', 'readiness', 'awaiting_approval', 'locking', 'verifying',
                         'preparing', 'transferring', 'backing_up', 'migrating', 'activating', 'health_checking',
                         'succeeded', 'failed', 'recovering', 'recovered', 'recovery_failed', 'cancelled', 'interrupted')),
  readiness_report_id  BLOB REFERENCES readiness_reports(id),
  diff_id              BLOB REFERENCES deployment_diffs(id),
  approval_id          BLOB REFERENCES approvals(id),
  failure_code         TEXT,
  created_at           TEXT NOT NULL,
  finished_at          TEXT
) STRICT;
CREATE INDEX deployments_env ON deployments (environment_id, created_at);
CREATE INDEX deployments_release ON deployments (release_id);

CREATE TABLE deployment_steps (                     -- append-only checkpoints
  id             BLOB PRIMARY KEY CHECK (length(id) = 16),
  deployment_id  BLOB NOT NULL REFERENCES deployments(id),
  seq            INTEGER NOT NULL,
  key            TEXT NOT NULL,
  outcome        TEXT NOT NULL CHECK (outcome IN ('succeeded', 'failed', 'skipped', 'undone', 'recovered')),
  verify         TEXT CHECK (verify IS NULL OR json_valid(verify)),
  error          TEXT CHECK (error IS NULL OR json_valid(error)),
  started_at     TEXT NOT NULL,
  finished_at    TEXT NOT NULL,
  UNIQUE (deployment_id, seq)
) STRICT;

CREATE TABLE locks (                                -- engine-side environment lock (current state only)
  environment_id         BLOB PRIMARY KEY REFERENCES environments(id),
  deployment_id          BLOB NOT NULL REFERENCES deployments(id),
  acquired_at            TEXT NOT NULL,
  server_lock            TEXT NOT NULL CHECK (server_lock IN ('not_taken', 'held', 'released', 'unknown')),
  server_lock_expires_at INTEGER                    -- server Unix time (Deployment Spec §9)
) STRICT;

CREATE TABLE migration_records (                    -- append-only events per migration
  id              BLOB PRIMARY KEY CHECK (length(id) = 16),
  environment_id  BLOB NOT NULL REFERENCES environments(id),
  deployment_id   BLOB REFERENCES deployments(id),
  migration       TEXT NOT NULL,
  tool            TEXT NOT NULL,
  risk            TEXT NOT NULL CHECK (risk IN ('safe', 'destructive', 'unknown')),
  risk_reasons    TEXT CHECK (risk_reasons IS NULL OR json_valid(risk_reasons)),
  event           TEXT NOT NULL CHECK (event IN ('pending', 'applied', 'failed', 'restored_by_backup')),
  backup_id       BLOB,
  at              TEXT NOT NULL
) STRICT;
CREATE INDEX migration_records_env ON migration_records (environment_id, at);

CREATE TABLE backups (
  id                BLOB PRIMARY KEY CHECK (length(id) = 16),
  environment_id    BLOB NOT NULL REFERENCES environments(id),
  service_name      TEXT NOT NULL,
  deployment_id     BLOB REFERENCES deployments(id),
  path_on_server    TEXT NOT NULL,
  format            TEXT NOT NULL CHECK (format IN ('sql_zst', 'pg_custom', 'sqlite')),
  size              INTEGER NOT NULL,
  sha256            TEXT NOT NULL,
  verify_status     TEXT NOT NULL CHECK (verify_status IN ('not_run', 'basic_passed', 'test_restore_passed', 'failed')),
  verified_at       TEXT,
  offsite_status    TEXT NOT NULL DEFAULT 'none' CHECK (offsite_status IN ('none', 'uploaded', 'failed')),
  created_at        TEXT NOT NULL,
  deleted_at        TEXT                            -- removed on the server by retention
) STRICT;
CREATE INDEX backups_env ON backups (environment_id, service_name, created_at);

CREATE TABLE health_check_results (                 -- timer results prunable; deployment-linked kept
  id              BLOB PRIMARY KEY CHECK (length(id) = 16),
  environment_id  BLOB NOT NULL REFERENCES environments(id),
  deployment_id   BLOB REFERENCES deployments(id),
  kind            TEXT NOT NULL CHECK (kind IN ('internal', 'external', 'public', 'workers', 'timer')),
  target          TEXT NOT NULL,
  status          TEXT NOT NULL CHECK (status IN ('passed', 'failed', 'unknown')),
  http_status     INTEGER,
  latency_ms      INTEGER,
  detail          TEXT CHECK (detail IS NULL OR json_valid(detail)),
  at              TEXT NOT NULL
) STRICT;
CREATE INDEX health_results_env ON health_check_results (environment_id, at);

CREATE TABLE domain_checks (
  id              BLOB PRIMARY KEY CHECK (length(id) = 16),
  environment_id  BLOB NOT NULL REFERENCES environments(id),
  host            TEXT NOT NULL,
  result          TEXT NOT NULL CHECK (result IN ('passed', 'dns_unresolved', 'dns_mismatch', 'proxied', 'unreachable', 'error')),
  detail          TEXT CHECK (detail IS NULL OR json_valid(detail)),
  at              TEXT NOT NULL
) STRICT;

CREATE TABLE certificates (                         -- observed state; latest per host matters
  id              BLOB PRIMARY KEY CHECK (length(id) = 16),
  environment_id  BLOB NOT NULL REFERENCES environments(id),
  host            TEXT NOT NULL,
  issuer          TEXT,
  not_before      TEXT,
  not_after       TEXT,
  observed_at     TEXT NOT NULL
) STRICT;
CREATE INDEX certificates_host ON certificates (environment_id, host, observed_at);

-- ---------------------------------------------------------------- notifications and audit
CREATE TABLE notifications (                        -- prunable
  id          BLOB PRIMARY KEY CHECK (length(id) = 16),
  project_id  BLOB REFERENCES projects(id),
  kind        TEXT NOT NULL,
  severity    TEXT NOT NULL CHECK (severity IN ('info', 'success', 'warning', 'error', 'critical')),
  title       TEXT NOT NULL,
  body        TEXT,
  link        TEXT CHECK (link IS NULL OR json_valid(link)),
  created_at  TEXT NOT NULL,
  read_at     TEXT
) STRICT;
CREATE INDEX notifications_unread ON notifications (created_at) WHERE read_at IS NULL;

CREATE TABLE audit_logs (                           -- hash-chained, append-only (Engine Spec §14)
  seq             INTEGER PRIMARY KEY,               -- monotonic
  id              BLOB NOT NULL UNIQUE CHECK (length(id) = 16),
  ts              TEXT NOT NULL,
  actor           TEXT NOT NULL,
  action          TEXT NOT NULL,
  subject_type    TEXT,
  subject_id      BLOB,
  project_id      BLOB,
  correlation_id  BLOB,
  data            TEXT NOT NULL CHECK (json_valid(data)),
  prev_hash       BLOB NOT NULL CHECK (length(prev_hash) = 32),
  hash            BLOB NOT NULL CHECK (length(hash) = 32)
) STRICT;
CREATE INDEX audit_project ON audit_logs (project_id, seq);
CREATE INDEX audit_action ON audit_logs (action, seq);

CREATE TABLE audit_checkpoints (                    -- written before audit pruning; chain verifies from here
  id                  BLOB PRIMARY KEY CHECK (length(id) = 16),
  pruned_through_seq  INTEGER NOT NULL,
  last_hash           BLOB NOT NULL CHECK (length(last_hash) = 32),
  created_at          TEXT NOT NULL
) STRICT;

-- ---------------------------------------------------------------- append-only and immutability guards
-- Fully append-only tables: no UPDATE ever; DELETE only during retention.
CREATE TRIGGER state_transitions_no_update BEFORE UPDATE ON state_transitions
BEGIN SELECT RAISE(ABORT, 'append-only: state_transitions'); END;
CREATE TRIGGER state_transitions_no_delete BEFORE DELETE ON state_transitions
WHEN (SELECT active FROM engine_flags WHERE name = 'retention') = 0
BEGIN SELECT RAISE(ABORT, 'append-only: state_transitions'); END;

CREATE TRIGGER audit_logs_no_update BEFORE UPDATE ON audit_logs
BEGIN SELECT RAISE(ABORT, 'append-only: audit_logs'); END;
CREATE TRIGGER audit_logs_no_delete BEFORE DELETE ON audit_logs
WHEN (SELECT active FROM engine_flags WHERE name = 'retention') = 0
BEGIN SELECT RAISE(ABORT, 'append-only: audit_logs'); END;

CREATE TRIGGER audit_checkpoints_no_change BEFORE UPDATE ON audit_checkpoints
BEGIN SELECT RAISE(ABORT, 'append-only: audit_checkpoints'); END;
CREATE TRIGGER audit_checkpoints_no_delete BEFORE DELETE ON audit_checkpoints
BEGIN SELECT RAISE(ABORT, 'append-only: audit_checkpoints'); END;

CREATE TRIGGER deployment_steps_no_update BEFORE UPDATE ON deployment_steps
BEGIN SELECT RAISE(ABORT, 'append-only: deployment_steps'); END;
CREATE TRIGGER deployment_steps_no_delete BEFORE DELETE ON deployment_steps
BEGIN SELECT RAISE(ABORT, 'append-only: deployment_steps'); END;

CREATE TRIGGER change_plan_steps_no_update BEFORE UPDATE ON change_plan_steps
BEGIN SELECT RAISE(ABORT, 'immutable: change_plan_steps'); END;
CREATE TRIGGER change_plan_steps_no_delete BEFORE DELETE ON change_plan_steps
BEGIN SELECT RAISE(ABORT, 'immutable: change_plan_steps'); END;
CREATE TRIGGER change_plan_step_runs_no_update BEFORE UPDATE ON change_plan_step_runs
BEGIN SELECT RAISE(ABORT, 'append-only: change_plan_step_runs'); END;
CREATE TRIGGER change_plan_step_runs_no_delete BEFORE DELETE ON change_plan_step_runs
BEGIN SELECT RAISE(ABORT, 'append-only: change_plan_step_runs'); END;

CREATE TRIGGER migration_records_no_update BEFORE UPDATE ON migration_records
BEGIN SELECT RAISE(ABORT, 'append-only: migration_records'); END;
CREATE TRIGGER migration_records_no_delete BEFORE DELETE ON migration_records
BEGIN SELECT RAISE(ABORT, 'append-only: migration_records'); END;

CREATE TRIGGER config_approvals_no_update BEFORE UPDATE ON config_approvals
BEGIN SELECT RAISE(ABORT, 'append-only: config_approvals'); END;
CREATE TRIGGER config_approvals_no_delete BEFORE DELETE ON config_approvals
BEGIN SELECT RAISE(ABORT, 'append-only: config_approvals'); END;

-- Compatibility reports are pruned by retention (last 20 per project and level, SQLite spec §9).
CREATE TRIGGER compatibility_checks_no_update BEFORE UPDATE ON compatibility_checks
BEGIN SELECT RAISE(ABORT, 'append-only: compatibility_checks'); END;
CREATE TRIGGER compatibility_checks_no_delete BEFORE DELETE ON compatibility_checks
WHEN (SELECT active FROM engine_flags WHERE name = 'retention') = 0
BEGIN SELECT RAISE(ABORT, 'append-only: compatibility_checks'); END;
CREATE TRIGGER compatibility_reports_no_update BEFORE UPDATE ON compatibility_reports
BEGIN SELECT RAISE(ABORT, 'append-only: compatibility_reports'); END;
CREATE TRIGGER compatibility_reports_no_delete BEFORE DELETE ON compatibility_reports
WHEN (SELECT active FROM engine_flags WHERE name = 'retention') = 0
BEGIN SELECT RAISE(ABORT, 'append-only: compatibility_reports'); END;

CREATE TRIGGER readiness_reports_no_update BEFORE UPDATE ON readiness_reports
BEGIN SELECT RAISE(ABORT, 'immutable: readiness_reports'); END;
CREATE TRIGGER readiness_reports_no_delete BEFORE DELETE ON readiness_reports
BEGIN SELECT RAISE(ABORT, 'immutable: readiness_reports'); END;
CREATE TRIGGER deployment_diffs_no_update BEFORE UPDATE ON deployment_diffs
BEGIN SELECT RAISE(ABORT, 'immutable: deployment_diffs'); END;
CREATE TRIGGER deployment_diffs_no_delete BEFORE DELETE ON deployment_diffs
BEGIN SELECT RAISE(ABORT, 'immutable: deployment_diffs'); END;

-- Releases: immutable, never deleted (kept indefinitely, PRD §14.5).
CREATE TRIGGER releases_no_update BEFORE UPDATE ON releases
BEGIN SELECT RAISE(ABORT, 'immutable: releases'); END;
CREATE TRIGGER releases_no_delete BEFORE DELETE ON releases
BEGIN SELECT RAISE(ABORT, 'immutable: releases'); END;

-- Records with a mutable current-state section: identity/input columns frozen, finish fields set once.
CREATE TRIGGER jobs_frozen BEFORE UPDATE ON jobs
WHEN NEW.id IS NOT OLD.id OR NEW.kind IS NOT OLD.kind OR NEW.parent_id IS NOT OLD.parent_id
  OR NEW.project_id IS NOT OLD.project_id OR NEW.environment_id IS NOT OLD.environment_id
  OR NEW.input_hash IS NOT OLD.input_hash OR NEW.input IS NOT OLD.input
  OR NEW.commit_sha IS NOT OLD.commit_sha OR NEW.config_hash IS NOT OLD.config_hash
  OR NEW.correlation_id IS NOT OLD.correlation_id OR NEW.created_at IS NOT OLD.created_at
  OR (OLD.finished_at IS NOT NULL AND (NEW.finished_at IS NOT OLD.finished_at
      OR NEW.result IS NOT OLD.result OR NEW.error IS NOT OLD.error))
BEGIN SELECT RAISE(ABORT, 'frozen columns: jobs'); END;
CREATE TRIGGER jobs_no_delete BEFORE DELETE ON jobs
BEGIN SELECT RAISE(ABORT, 'history: jobs'); END;

CREATE TRIGGER pipeline_runs_frozen BEFORE UPDATE ON pipeline_runs
WHEN NEW.id IS NOT OLD.id OR NEW.project_id IS NOT OLD.project_id OR NEW.number IS NOT OLD.number
  OR NEW.trigger_type IS NOT OLD.trigger_type OR NEW.commit_sha IS NOT OLD.commit_sha
  OR NEW.config_hash IS NOT OLD.config_hash OR NEW.created_at IS NOT OLD.created_at
  OR (OLD.release_id IS NOT NULL AND NEW.release_id IS NOT OLD.release_id)
  OR (OLD.finished_at IS NOT NULL AND NEW.finished_at IS NOT OLD.finished_at)
BEGIN SELECT RAISE(ABORT, 'frozen columns: pipeline_runs'); END;
CREATE TRIGGER pipeline_runs_no_delete BEFORE DELETE ON pipeline_runs
BEGIN SELECT RAISE(ABORT, 'history: pipeline_runs'); END;

CREATE TRIGGER deployments_frozen BEFORE UPDATE ON deployments
WHEN NEW.id IS NOT OLD.id OR NEW.project_id IS NOT OLD.project_id OR NEW.environment_id IS NOT OLD.environment_id
  OR NEW.server_id IS NOT OLD.server_id OR NEW.release_id IS NOT OLD.release_id
  OR NEW.kind IS NOT OLD.kind OR NEW.method IS NOT OLD.method OR NEW.created_at IS NOT OLD.created_at
  OR (OLD.approval_id IS NOT NULL AND NEW.approval_id IS NOT OLD.approval_id)
  OR (OLD.finished_at IS NOT NULL AND NEW.finished_at IS NOT OLD.finished_at)
BEGIN SELECT RAISE(ABORT, 'frozen columns: deployments'); END;
CREATE TRIGGER deployments_no_delete BEFORE DELETE ON deployments
BEGIN SELECT RAISE(ABORT, 'history: deployments'); END;

CREATE TRIGGER approvals_frozen BEFORE UPDATE ON approvals
WHEN NEW.id IS NOT OLD.id OR NEW.subject_type IS NOT OLD.subject_type OR NEW.subject_id IS NOT OLD.subject_id
  OR NEW.bindings IS NOT OLD.bindings OR NEW.binding_hash IS NOT OLD.binding_hash
  OR NEW.requested_at IS NOT OLD.requested_at
  OR (OLD.decided_at IS NOT NULL AND (NEW.decided_at IS NOT OLD.decided_at OR NEW.decided_by IS NOT OLD.decided_by))
  OR OLD.state IN ('rejected', 'expired', 'invalidated', 'consumed')
BEGIN SELECT RAISE(ABORT, 'frozen columns or terminal state: approvals'); END;
CREATE TRIGGER approvals_no_delete BEFORE DELETE ON approvals
BEGIN SELECT RAISE(ABORT, 'history: approvals'); END;

CREATE TRIGGER profile_versions_frozen BEFORE UPDATE ON project_profile_versions
WHEN NEW.facts IS NOT OLD.facts OR NEW.proposal IS NOT OLD.proposal OR NEW.project_id IS NOT OLD.project_id
  OR (OLD.confirmed_at IS NOT NULL AND (NEW.confirmed_at IS NOT OLD.confirmed_at
      OR NEW.confirmed_config_hash IS NOT OLD.confirmed_config_hash))
BEGIN SELECT RAISE(ABORT, 'frozen columns: project_profile_versions'); END;
CREATE TRIGGER profile_versions_no_delete BEFORE DELETE ON project_profile_versions
BEGIN SELECT RAISE(ABORT, 'history: project_profile_versions'); END;

CREATE TRIGGER host_keys_frozen BEFORE UPDATE ON server_host_keys
WHEN NEW.fingerprint_sha256 IS NOT OLD.fingerprint_sha256 OR NEW.public_key IS NOT OLD.public_key
  OR NEW.trusted_at IS NOT OLD.trusted_at OR NEW.server_id IS NOT OLD.server_id
  OR (OLD.superseded_at IS NOT NULL AND NEW.superseded_at IS NOT OLD.superseded_at)
BEGIN SELECT RAISE(ABORT, 'frozen columns: server_host_keys'); END;
CREATE TRIGGER host_keys_no_delete BEFORE DELETE ON server_host_keys
BEGIN SELECT RAISE(ABORT, 'history: server_host_keys'); END;

CREATE TRIGGER change_plans_frozen BEFORE UPDATE ON change_plans
WHEN NEW.plan_hash IS NOT OLD.plan_hash OR NEW.server_id IS NOT OLD.server_id
  OR NEW.based_on_inspection_hash IS NOT OLD.based_on_inspection_hash OR NEW.created_at IS NOT OLD.created_at
BEGIN SELECT RAISE(ABORT, 'frozen columns: change_plans'); END;
CREATE TRIGGER change_plans_no_delete BEFORE DELETE ON change_plans
BEGIN SELECT RAISE(ABORT, 'history: change_plans'); END;
