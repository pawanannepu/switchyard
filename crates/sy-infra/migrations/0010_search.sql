-- Migration 10 (spec 0025): full text search over tasks and the agents'
-- and your messages (spec 0002's planned FTS5 table). Additive.
CREATE VIRTUAL TABLE search_index USING fts5(
  text,
  task_id UNINDEXED,
  workspace_id UNINDEXED,
  kind UNINDEXED,
  at UNINDEXED,
  tokenize = 'unicode61 remove_diacritics 2'
);
INSERT INTO search_index (text, task_id, workspace_id, kind, at)
  SELECT title || char(10) || prompt, id, NULL, 'task', created_at FROM task;
INSERT INTO search_index (text, task_id, workspace_id, kind, at)
  SELECT json_extract(payload, '$.text'), task_id, workspace_id, 'message', at
  FROM event WHERE kind = 'message' AND json_extract(payload, '$.text') IS NOT NULL AND task_id IS NOT NULL;
CREATE TRIGGER search_task_insert AFTER INSERT ON task BEGIN
  INSERT INTO search_index (text, task_id, workspace_id, kind, at)
  VALUES (new.title || char(10) || new.prompt, new.id, NULL, 'task', new.created_at);
END;
CREATE TRIGGER search_message_insert AFTER INSERT ON event
  WHEN new.kind = 'message' AND new.task_id IS NOT NULL AND json_extract(new.payload, '$.text') IS NOT NULL
BEGIN
  INSERT INTO search_index (text, task_id, workspace_id, kind, at)
  VALUES (json_extract(new.payload, '$.text'), new.task_id, new.workspace_id, 'message', new.at);
END;
CREATE TRIGGER search_task_delete AFTER DELETE ON task BEGIN
  DELETE FROM search_index WHERE task_id = old.id;
END;
