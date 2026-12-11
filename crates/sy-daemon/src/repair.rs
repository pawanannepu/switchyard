//! The startup repair pass (spec 0020, AC-1): after storage recovery, no
//! worktree or branch is left half made, and missing worktrees are named.

use std::sync::Arc;

use sy_core::app_store::BoardQuery;
use sy_core::model::WorkspaceState;

use crate::engine::Engine;

/// Stale git locks older than this are cleared (spec 0010, AC-6).
const STALE_LOCK_MS: u64 = 10_000;

/// Repair workspaces after an engine restart. Runs in the background.
pub fn spawn(engine: &Arc<Engine>, started_at: i64) {
    let engine = Arc::clone(engine);
    tokio::spawn(async move {
        let Some(stores) = engine.stores() else {
            return;
        };
        let rows = match stores
            .app
            .board(BoardQuery {
                project_id: None,
                task_id: None,
                include_closed: true,
                limit: 500,
            })
            .await
        {
            Ok(rows) => rows,
            Err(err) => {
                tracing::warn!(err = %sy_log::chain(&err), "repair: could not list workspaces");
                return;
            }
        };
        let git = Arc::clone(engine.tasks.git());
        let mut repaired = 0_u32;
        for row in rows {
            let ws = &row.workspace;
            let Ok(project) = stores.store.get_project(&ws.project_id).await else {
                continue;
            };
            let interrupted = ws.state == WorkspaceState::Discarded
                && row.error.is_none()
                && ws.closed_at.is_some_and(|at| at >= started_at);
            if interrupted {
                let (g, repo, path, branch) = (
                    Arc::clone(&git),
                    project.repo_path.clone(),
                    ws.worktree_path.clone(),
                    ws.branch.clone(),
                );
                let _ = tokio::task::spawn_blocking(move || {
                    let _ = g.worktree_remove(&repo, &path);
                    let _ = g.branch_delete(&repo, &branch);
                })
                .await;
                let _ = stores
                    .app
                    .set_workspace_error(
                        &ws.id,
                        Some("Interrupted while preparing: the engine restarted".into()),
                    )
                    .await;
                engine.tasks.notify_workspace(&ws.id);
                repaired += 1;
            } else if ws.state == WorkspaceState::Ready {
                if std::path::Path::new(&ws.worktree_path).is_dir() {
                    let (g, path) = (Arc::clone(&git), ws.worktree_path.clone());
                    let _ = tokio::task::spawn_blocking(move || {
                        g.clear_stale_lock(&path, STALE_LOCK_MS)
                    })
                    .await;
                } else if row.error.is_none() {
                    let _ = stores
                        .app
                        .set_workspace_error(&ws.id, Some("The worktree folder is missing".into()))
                        .await;
                    engine.tasks.notify_workspace(&ws.id);
                    repaired += 1;
                }
            }
        }
        if repaired > 0 {
            tracing::info!(repaired, "repaired workspaces after the restart");
        }
    });
}
