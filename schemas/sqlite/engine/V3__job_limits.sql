-- VELTRIX engine.db, migration 3 (SQLite spec §4; Engine Spec §6.3; backlog E06-03).
-- What a job was submitted with, so restart recovery (E06-04) can run it again the same way:
-- how many attempts it may make (1 + declared retries, at most 3 retries) and its time limit
-- per attempt. Both are frozen, like the rest of the job's input.
ALTER TABLE jobs ADD COLUMN max_attempts INTEGER NOT NULL DEFAULT 1 CHECK (max_attempts BETWEEN 1 AND 4);
ALTER TABLE jobs ADD COLUMN timeout_ms INTEGER CHECK (timeout_ms IS NULL OR timeout_ms > 0);

DROP TRIGGER jobs_frozen;
CREATE TRIGGER jobs_frozen BEFORE UPDATE ON jobs
WHEN NEW.id IS NOT OLD.id OR NEW.kind IS NOT OLD.kind OR NEW.parent_id IS NOT OLD.parent_id
  OR NEW.project_id IS NOT OLD.project_id OR NEW.environment_id IS NOT OLD.environment_id
  OR NEW.input_hash IS NOT OLD.input_hash OR NEW.input IS NOT OLD.input
  OR NEW.commit_sha IS NOT OLD.commit_sha OR NEW.config_hash IS NOT OLD.config_hash
  OR NEW.correlation_id IS NOT OLD.correlation_id OR NEW.created_at IS NOT OLD.created_at
  OR NEW.max_attempts IS NOT OLD.max_attempts OR NEW.timeout_ms IS NOT OLD.timeout_ms
  OR (OLD.finished_at IS NOT NULL AND (NEW.finished_at IS NOT OLD.finished_at
      OR NEW.result IS NOT OLD.result OR NEW.error IS NOT OLD.error))
BEGIN SELECT RAISE(ABORT, 'frozen columns: jobs'); END;
