-- Migration 5 (spec 0013): project environment variables. A secret's value
-- lives only in the OS keychain; the row keeps its account name. Additive.
CREATE TABLE env_var (
  id         TEXT    PRIMARY KEY,
  project_id TEXT    NOT NULL REFERENCES project (id) ON DELETE CASCADE,
  name       TEXT    NOT NULL,
  value      TEXT,
  secret_ref TEXT,
  targets    TEXT    NOT NULL CHECK (targets IN ('scripts', 'agents', 'all')),
  created_at INTEGER NOT NULL,
  updated_at INTEGER NOT NULL,
  CHECK ((value IS NULL) <> (secret_ref IS NULL))
) STRICT;
CREATE UNIQUE INDEX uq_env_var_name ON env_var (project_id, name);
