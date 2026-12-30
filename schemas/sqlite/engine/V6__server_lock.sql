-- VELTRIX engine.db, migration 6 (Deployment Spec §9; backlog E29-02).
-- While a deployment waits in `locking` for the server lock: the lock it found held by
-- another deployment (the lock file's content, without secrets), and whether taking over a
-- stale one was asked for and then approved (`deployment.lock.takeover`, a native
-- confirmation). Both are cleared once the server lock is taken.
ALTER TABLE locks ADD COLUMN server_lock_holder TEXT
  CHECK (server_lock_holder IS NULL OR json_valid(server_lock_holder));
ALTER TABLE locks ADD COLUMN takeover TEXT
  CHECK (takeover IS NULL OR takeover IN ('asked', 'approved'));
