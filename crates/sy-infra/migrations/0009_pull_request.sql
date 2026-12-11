-- Migration 9 (spec 0024): a workspace's pull requests and their CI checks
-- (spec 0002's `pull_request` and `ci_check`). Additive.
CREATE TABLE pull_request (
  id           TEXT    PRIMARY KEY,
  workspace_id TEXT    NOT NULL REFERENCES workspace (id) ON DELETE CASCADE,
  remote       TEXT    NOT NULL,
  number       INTEGER NOT NULL,
  url          TEXT    NOT NULL,
  title        TEXT    NOT NULL,
  body         TEXT    NOT NULL,
  state        TEXT    NOT NULL CHECK (state IN ('open', 'merged', 'closed')),
  created_at   INTEGER NOT NULL,
  updated_at   INTEGER NOT NULL,
  UNIQUE (workspace_id, remote, number)
) STRICT;
CREATE INDEX ix_pull_request_state ON pull_request (state);

CREATE TABLE ci_check (
  id              TEXT    PRIMARY KEY,
  pull_request_id TEXT    NOT NULL REFERENCES pull_request (id) ON DELETE CASCADE,
  name            TEXT    NOT NULL,
  status          TEXT    NOT NULL,
  conclusion      TEXT,
  details_url     TEXT,
  updated_at      INTEGER NOT NULL,
  UNIQUE (pull_request_id, name)
) STRICT;
