-- VELTRIX engine.db, migration 5 (SQLite spec §4, §9.1; owner decisions 2026-12-26).
-- Deleting a project (project.delete) removes the history VELTRIX keeps only for that project:
-- its jobs, runs, discovery results and configuration approvals. Those tables refuse every
-- delete; this adds a second flag, 'erasure', that the project deletion sets inside its own
-- write transaction (as the retention task sets 'retention'), and lets their delete guards pass
-- while it is on. Releases, deployments and the audit log stay undeletable: a project with
-- releases or deployments can't be deleted, and the audit log keeps the deletion.

-- engine_flags allowed only 'retention': rebuild it with 'erasure'. No foreign keys point at
-- it, but four triggers read it, and SQLite refuses the rename while they name a missing table:
-- they're dropped first and recreated below. The two audit-trail ones come back unchanged
-- (the audit log and state transitions are never erased); the compatibility ones also allow
-- erasure.
DROP TRIGGER state_transitions_no_delete;
DROP TRIGGER audit_logs_no_delete;
DROP TRIGGER compatibility_reports_no_delete;
DROP TRIGGER compatibility_checks_no_delete;

CREATE TABLE engine_flags_v5 (
  name   TEXT PRIMARY KEY CHECK (name IN ('retention', 'erasure')),
  active INTEGER NOT NULL DEFAULT 0 CHECK (active IN (0, 1))
) STRICT;
INSERT INTO engine_flags_v5 (name, active) SELECT name, active FROM engine_flags;
INSERT INTO engine_flags_v5 (name, active) VALUES ('erasure', 0);
DROP TABLE engine_flags;
ALTER TABLE engine_flags_v5 RENAME TO engine_flags;

CREATE TRIGGER state_transitions_no_delete BEFORE DELETE ON state_transitions
WHEN (SELECT active FROM engine_flags WHERE name = 'retention') = 0
BEGIN SELECT RAISE(ABORT, 'append-only: state_transitions'); END;
CREATE TRIGGER audit_logs_no_delete BEFORE DELETE ON audit_logs
WHEN (SELECT active FROM engine_flags WHERE name = 'retention') = 0
BEGIN SELECT RAISE(ABORT, 'append-only: audit_logs'); END;

DROP TRIGGER jobs_no_delete;
CREATE TRIGGER jobs_no_delete BEFORE DELETE ON jobs
WHEN (SELECT active FROM engine_flags WHERE name = 'erasure') = 0
BEGIN SELECT RAISE(ABORT, 'history: jobs'); END;

DROP TRIGGER pipeline_runs_no_delete;
CREATE TRIGGER pipeline_runs_no_delete BEFORE DELETE ON pipeline_runs
WHEN (SELECT active FROM engine_flags WHERE name = 'erasure') = 0
BEGIN SELECT RAISE(ABORT, 'history: pipeline_runs'); END;

DROP TRIGGER profile_versions_no_delete;
CREATE TRIGGER profile_versions_no_delete BEFORE DELETE ON project_profile_versions
WHEN (SELECT active FROM engine_flags WHERE name = 'erasure') = 0
BEGIN SELECT RAISE(ABORT, 'history: project_profile_versions'); END;

DROP TRIGGER config_approvals_no_delete;
CREATE TRIGGER config_approvals_no_delete BEFORE DELETE ON config_approvals
WHEN (SELECT active FROM engine_flags WHERE name = 'erasure') = 0
BEGIN SELECT RAISE(ABORT, 'append-only: config_approvals'); END;

DROP TRIGGER approvals_no_delete;
CREATE TRIGGER approvals_no_delete BEFORE DELETE ON approvals
WHEN (SELECT active FROM engine_flags WHERE name = 'erasure') = 0
BEGIN SELECT RAISE(ABORT, 'history: approvals'); END;

CREATE TRIGGER compatibility_reports_no_delete BEFORE DELETE ON compatibility_reports
WHEN (SELECT active FROM engine_flags WHERE name = 'retention') = 0
 AND (SELECT active FROM engine_flags WHERE name = 'erasure') = 0
BEGIN SELECT RAISE(ABORT, 'append-only: compatibility_reports'); END;

CREATE TRIGGER compatibility_checks_no_delete BEFORE DELETE ON compatibility_checks
WHEN (SELECT active FROM engine_flags WHERE name = 'retention') = 0
 AND (SELECT active FROM engine_flags WHERE name = 'erasure') = 0
BEGIN SELECT RAISE(ABORT, 'append-only: compatibility_checks'); END;
