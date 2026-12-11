-- Migration 6 (spec 0015): generic CLI agents' configs (spec 0002's `agent`
-- table). Built in adapters register in code and need no row. Additive.
CREATE TABLE agent (
  id          TEXT    PRIMARY KEY,
  kind        TEXT    NOT NULL CHECK (kind IN ('builtin', 'generic')),
  config      TEXT    CHECK (config IS NULL OR json_valid(config)),
  detection   TEXT    CHECK (detection IS NULL OR json_valid(detection)),
  detected_at INTEGER,
  created_at  INTEGER NOT NULL DEFAULT 0
) STRICT;
