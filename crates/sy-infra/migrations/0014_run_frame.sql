-- What a run's terminal showed last (spec 0032, AC-9), so an ended run still
-- shows where it stopped. `frame` holds escape codes that draw it on an empty
-- `cols` x `rows` terminal: a full screen program's last frame, or else
-- everything up to the last line. It is empty while the run lives, when only
-- the size is known.
CREATE TABLE run_frame (
  run_id      TEXT    PRIMARY KEY REFERENCES run (id) ON DELETE CASCADE,
  cols        INTEGER NOT NULL CHECK (cols > 0),
  rows        INTEGER NOT NULL CHECK (rows > 0),
  full_screen INTEGER NOT NULL CHECK (full_screen IN (0, 1)),
  frame       BLOB    NOT NULL,
  saved_at    INTEGER NOT NULL
) STRICT;

-- More about why a run ended, in a line: what kept it from starting, or the
-- last thing a failed one said (spec 0032, AC-9).
ALTER TABLE run ADD COLUMN end_detail TEXT;

-- Decided approvals, newest first (spec 0032, AC-15).
CREATE INDEX ix_approval_decided ON approval (decided_at DESC, id DESC) WHERE decided_at IS NOT NULL;
