-- Migration 4 (specs 0007 and 0008): why a workspace's preparation failed,
-- and its attention marks for the board and notifications. Additive only.
ALTER TABLE workspace ADD COLUMN error TEXT;
ALTER TABLE workspace ADD COLUMN attention_at INTEGER;
ALTER TABLE workspace ADD COLUMN seen_at INTEGER;
CREATE INDEX ix_workspace_project_created ON workspace (project_id, created_at);
CREATE INDEX ix_run_workspace_kind ON run (workspace_id, kind, queued_at);
