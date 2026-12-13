-- Usage of a run alone (spec 0023, AC-1). Claude Code's rows before this held
-- what its status line said, which was neither: the cost was the whole
-- session's, so a resumed session counted again with every run, and the
-- tokens were the size of the context and of the last answer, not totals.
-- Those rows are the ones without cache counts. Only their cost can be put
-- right, as what each run added; their tokens are unknown now.
WITH seen AS (
  SELECT u.run_id, u.cost_micros AS total,
    LAG(u.cost_micros) OVER (PARTITION BY r.agent_session_ref ORDER BY r.queued_at, r.id) AS before
  FROM run_usage u
  JOIN run r ON r.id = u.run_id
  JOIN workspace w ON w.id = r.workspace_id
  WHERE w.agent_id = 'claude' AND r.agent_session_ref IS NOT NULL
    AND u.cache_read_tokens IS NULL AND u.cost_micros IS NOT NULL
)
UPDATE run_usage SET cost_micros = (
  -- A count that went down began again.
  SELECT CASE WHEN total >= before THEN total - before ELSE total END FROM seen WHERE seen.run_id = run_usage.run_id)
WHERE run_id IN (SELECT run_id FROM seen WHERE before IS NOT NULL);

UPDATE run_usage SET input_tokens = NULL, output_tokens = NULL
WHERE cache_read_tokens IS NULL
  AND run_id IN (SELECT r.id FROM run r JOIN workspace w ON w.id = r.workspace_id WHERE w.agent_id = 'claude');
