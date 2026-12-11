-- Migration 13 (spec 0028): the workspace whose agent created a task, for
-- agent managed workspaces. Additive.
ALTER TABLE task ADD COLUMN created_by_workspace TEXT;
