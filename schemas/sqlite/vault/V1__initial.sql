-- VELTRIX vault database (vault.db), schema version 1
-- Separate file from engine.db (PRD §14.4, Engine Spec §10.4). Values are AEAD ciphertext only.
-- AEAD: XChaCha20-Poly1305; associated data = id || scope || version (see the SQLite Schema Specification §6).

PRAGMA foreign_keys = ON;

CREATE TABLE vault_meta (
  key   TEXT PRIMARY KEY,      -- 'format_version', 'kdf' ('keychain' | 'argon2id'), 'kdf_params', 'dek_check'
  value TEXT NOT NULL
) STRICT;

CREATE TABLE secrets (
  id                    BLOB NOT NULL CHECK (length(id) = 16),    -- = engine.db secret_refs.id or credentials.vault_id
  version               INTEGER NOT NULL CHECK (version >= 1),
  scope                 TEXT NOT NULL,      -- 'project:<hex>/pipeline', 'project:<hex>/env/<name>', 'credential'
  nonce                 BLOB NOT NULL CHECK (length(nonce) = 24),
  ciphertext            BLOB NOT NULL,
  created_at            TEXT NOT NULL,
  created_by_operation  BLOB NOT NULL CHECK (length(created_by_operation) = 16),
  PRIMARY KEY (id, version)
) STRICT;

-- Versions are append-only; old versions are removed only by explicit secret deletion or rotation clean-up (R2).
CREATE TRIGGER secrets_no_update BEFORE UPDATE ON secrets
BEGIN SELECT RAISE(ABORT, 'append-only: secrets'); END;
