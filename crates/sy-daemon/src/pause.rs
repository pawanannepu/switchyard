//! Pausing an agent (spec 0025, AC-5): SIGSTOP and SIGCONT to its process
//! group. The run's live activity remembers it: an engine restart ends every
//! run anyway.

use sy_core::agents::AgentRuns;
use sy_core::ids::RunId;

/// Pause or continue a live run's process group.
pub fn apply(agents: &AgentRuns, run: &RunId, pgid: i64, pause: bool) -> Result<(), String> {
    sy_infra::signals::pause_group(pgid, pause).map_err(|e| e.to_string())?;
    agents.set_paused(run, pause);
    Ok(())
}

/// Continue a paused run before it is stopped, so its graceful stop works.
pub fn release(agents: &AgentRuns, run: &RunId, pgid: Option<i64>) {
    if agents.activity(run).is_some_and(|a| a.paused)
        && let Some(pgid) = pgid
    {
        let _ = apply(agents, run, pgid, false);
    }
}
