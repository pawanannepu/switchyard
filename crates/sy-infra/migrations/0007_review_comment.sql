-- Migration 7 (spec 0017): line comments on a workspace's diff, sent back
-- to the agent as a follow up (spec 0002's `review_comment`). Additive.
CREATE TABLE review_comment (
  id             TEXT    PRIMARY KEY,
  workspace_id   TEXT    NOT NULL REFERENCES workspace (id) ON DELETE CASCADE,
  path           TEXT    NOT NULL,
  line_start     INTEGER NOT NULL,
  line_end       INTEGER NOT NULL,
  side           TEXT    NOT NULL CHECK (side IN ('old', 'new')),
  commit_ref     TEXT    NOT NULL,
  body           TEXT    NOT NULL,
  state          TEXT    NOT NULL CHECK (state IN ('draft', 'sent', 'resolved')),
  sent_in_run_id TEXT    REFERENCES run (id) ON DELETE SET NULL,
  created_at     INTEGER NOT NULL,
  updated_at     INTEGER NOT NULL
) STRICT;
CREATE INDEX ix_review_comment_workspace ON review_comment (workspace_id, created_at);
