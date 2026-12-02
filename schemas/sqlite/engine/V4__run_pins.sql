-- VELTRIX engine.db, migration 4 (SQLite spec §5.5; Engine Spec §6.4; backlog E07-07).
-- A run the user pinned for debugging keeps its worktree until this time (24 h after
-- pinning). NULL: removed when the run finishes. Not frozen: pins are set and cleared.
ALTER TABLE pipeline_runs ADD COLUMN pinned_until TEXT;
