-- Migration 8 (spec 0023): token usage and cost an agent reported for each
-- run (spec 0002's `run_usage`). NULL means not reported: shown as unknown,
-- never guessed. Additive.
CREATE TABLE run_usage (
  run_id             TEXT    PRIMARY KEY REFERENCES run (id) ON DELETE CASCADE,
  input_tokens       INTEGER,
  output_tokens      INTEGER,
  cache_read_tokens  INTEGER,
  cache_write_tokens INTEGER,
  cost_micros        INTEGER,
  currency           TEXT,
  updated_at         INTEGER NOT NULL
) STRICT;
