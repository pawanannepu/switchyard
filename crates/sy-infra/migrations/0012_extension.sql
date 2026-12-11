-- Migration 12 (spec 0027): MCP servers and agent plugins per project
-- (spec 0002's `extension`). Secrets appear only as references. Additive.
CREATE TABLE extension (
  id         TEXT    PRIMARY KEY,
  project_id TEXT    NOT NULL REFERENCES project (id) ON DELETE CASCADE,
  kind       TEXT    NOT NULL CHECK (kind IN ('mcp_server', 'plugin')),
  name       TEXT    NOT NULL,
  config     TEXT    NOT NULL CHECK (json_valid(config)),
  enabled    INTEGER NOT NULL DEFAULT 1 CHECK (enabled IN (0, 1)),
  created_at INTEGER NOT NULL,
  updated_at INTEGER NOT NULL,
  UNIQUE (project_id, kind, name)
) STRICT;
