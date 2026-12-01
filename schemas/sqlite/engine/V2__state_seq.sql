-- VELTRIX engine.db, migration 2 (SQLite spec §4; Engine Spec §4.7, §7; backlog E06-02).
-- The event seq of each state transition on its topic (job/<id>, run/<id>, deployment/<id>),
-- so state events replay from the database with the seq clients already saw, across engine
-- restarts. 0 for machines without a topic (approvals, change plans).
ALTER TABLE state_transitions ADD COLUMN seq INTEGER NOT NULL DEFAULT 0 CHECK (seq >= 0);
CREATE INDEX state_transitions_seq ON state_transitions (entity_type, entity_id, seq);
