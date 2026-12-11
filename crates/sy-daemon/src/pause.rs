//! Pausing an agent (spec 0025, AC-5): SIGSTOP and SIGCONT to its process
//! group. Kept in memory: an engine restart ends every run anyway.

use std::collections::HashSet;
use std::sync::{LazyLock, Mutex, PoisonError};

use sy_core::ids::RunId;

static PAUSED: LazyLock<Mutex<HashSet<RunId>>> = LazyLock::new(|| Mutex::new(HashSet::new()));

fn set() -> std::sync::MutexGuard<'static, HashSet<RunId>> {
    PAUSED.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Whether a run is paused.
pub fn is_paused(run: &RunId) -> bool {
    set().contains(run)
}

/// Pause or continue a run's process group.
pub fn apply(run: &RunId, pgid: i64, pause: bool) -> Result<(), String> {
    sy_infra::signals::pause_group(pgid, pause).map_err(|e| e.to_string())?;
    if pause {
        set().insert(run.clone());
    } else {
        set().remove(run);
    }
    Ok(())
}

/// Continue a paused run before it is stopped, so its graceful stop works.
pub fn release(run: &RunId, pgid: Option<i64>) {
    if set().remove(run)
        && let Some(pgid) = pgid
    {
        let _ = sy_infra::signals::pause_group(pgid, false);
    }
}

/// Forget a run that ended.
pub fn forget(run: &RunId) {
    set().remove(run);
}
