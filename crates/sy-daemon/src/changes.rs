//! How much each open workspace changed (spec 0032): files and lines against
//! its base, for the board. Counted in the background when an agent stops to
//! wait or ends, every few seconds while it works, and when somebody looks at
//! the workspace, so no screen ever waits for git.

use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use sy_core::app_store::BoardQuery;
use sy_core::git::DiffStat;
use sy_core::ids::WorkspaceId;
use sy_core::model::WorkspaceState;
use tokio::sync::Notify;

use crate::engine::Engine;

/// How often a working agent's changes are counted again.
const WHILE_WORKING: Duration = Duration::from_secs(5);

/// The counts so far, and the workspaces to count next.
#[derive(Default)]
pub struct Changes {
    known: Mutex<HashMap<WorkspaceId, DiffStat>>,
    due: Mutex<HashSet<WorkspaceId>>,
    wake: Notify,
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Changes {
    /// A workspace's last count.
    pub fn get(&self, workspace: &WorkspaceId) -> Option<DiffStat> {
        lock(&self.known).get(workspace).copied()
    }

    /// Count a workspace soon.
    pub fn refresh(&self, workspace: &WorkspaceId) {
        lock(&self.due).insert(workspace.clone());
        self.wake.notify_one();
    }

    /// A workspace closed.
    pub fn forget(&self, workspace: &WorkspaceId) {
        lock(&self.known).remove(workspace);
        lock(&self.due).remove(workspace);
    }
}

/// Count what is due until the engine goes away, one workspace at a time.
pub fn spawn(engine: &Arc<Engine>) {
    let weak = Arc::downgrade(engine);
    tokio::spawn(async move {
        if let Some(engine) = weak.upgrade() {
            for id in open(&engine).await {
                engine.changes.refresh(&id);
            }
        }
        loop {
            let Some(engine) = weak.upgrade() else { return };
            let due: Vec<_> = lock(&engine.changes.due).drain().collect();
            for id in due {
                count(&engine, &id).await;
            }
            let changes = Arc::clone(&engine.changes);
            drop(engine);
            let _ = tokio::time::timeout(WHILE_WORKING, changes.wake.notified()).await;
            let Some(engine) = weak.upgrade() else { return };
            for id in engine.agents.working() {
                lock(&engine.changes.due).insert(id);
            }
        }
    });
}

/// Every workspace with a worktree.
async fn open(engine: &Engine) -> Vec<WorkspaceId> {
    let Some(stores) = engine.stores() else {
        return Vec::new();
    };
    let query = BoardQuery {
        limit: 500,
        ..BoardQuery::default()
    };
    let rows = stores.app.board(query).await.unwrap_or_default();
    rows.into_iter()
        .filter(|r| r.workspace.state == WorkspaceState::Ready)
        .map(|r| r.workspace.id)
        .collect()
}

async fn count(engine: &Arc<Engine>, id: &WorkspaceId) {
    let Some(stores) = engine.stores() else {
        return;
    };
    let Ok(ws) = stores.store.get_workspace(id).await else {
        return;
    };
    if ws.state != WorkspaceState::Ready {
        engine.changes.forget(id);
        return;
    }
    let git = Arc::clone(engine.tasks.git());
    let stat =
        tokio::task::spawn_blocking(move || git.diff_stat(&ws.worktree_path, &ws.base_commit))
            .await;
    match stat {
        Ok(Ok(stat)) => {
            let before = lock(&engine.changes.known).insert(id.clone(), stat);
            if before != Some(stat) {
                engine.tasks.notify_workspace(id);
            }
        }
        Ok(Err(err)) => tracing::debug!(err = %err.message, "could not count a worktree's changes"),
        Err(err) => tracing::debug!(err = %err, "could not count a worktree's changes"),
    }
}
