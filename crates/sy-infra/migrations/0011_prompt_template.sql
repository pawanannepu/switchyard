-- Migration 11 (spec 0026): saved prompts per project, and the template a
-- task started from (spec 0002's plan). Additive.
CREATE TABLE prompt_template (
  id         TEXT    PRIMARY KEY,
  project_id TEXT    NOT NULL REFERENCES project (id) ON DELETE CASCADE,
  name       TEXT    NOT NULL,
  body       TEXT    NOT NULL,
  variables  TEXT    NOT NULL CHECK (json_valid(variables)),
  created_at INTEGER NOT NULL,
  updated_at INTEGER NOT NULL,
  UNIQUE (project_id, name)
) STRICT;
ALTER TABLE task ADD COLUMN template_id TEXT REFERENCES prompt_template (id) ON DELETE SET NULL;
