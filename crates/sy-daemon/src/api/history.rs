//! History, archive, delete, pause (spec 0025).

use std::sync::Arc;

use serde_json::Value;
use sy_core::ids::TaskId;
use sy_core::model::{Actor, RunKind, WorkspaceState};
use sy_core::ports::{ListQuery, StoreError};
use sy_protocol::{
    Empty, ErrorCode, HistorySearchParams, HistorySearchResult, RpcError, TaskDeleteParams,
    TaskHitInfo, TaskRef, WorkspaceRef, WorkspaceResult,
};

use super::projects::project_id;
use super::workspaces::{workspace_dto, workspace_id};
use super::{convert, invalid, require_confirm, stores, task_error};
use crate::dispatch::{ok, params, store_error};
use crate::engine::Engine;

fn task_id(id: &sy_protocol::TaskId) -> Result<TaskId, RpcError> {
    TaskId::parse(&id.0)
        .map_err(|_| RpcError::new(ErrorCode::TaskNotFound, format!("no task {}", id.0)))
}

fn task_store_error(e: StoreError) -> RpcError {
    match e {
        StoreError::NotFound => RpcError::new(ErrorCode::TaskNotFound, "no such task"),
        StoreError::HasLiveRuns => invalid("stop its agents first"),
        other => store_error(&other),
    }
}

/// Words as an FTS5 query: each quoted, as a prefix, all required.
pub fn fts_query(text: &str) -> Option<String> {
    let words: Vec<String> = text
        .split_whitespace()
        .map(|w| {
            w.chars()
                .filter(|c| c.is_alphanumeric() || matches!(c, '_' | '-' | '.' | '/'))
                .collect::<String>()
        })
        .filter(|w| !w.is_empty())
        .take(12)
        .map(|w| format!("\"{}\"*", w.replace('"', "")))
        .collect();
    (!words.is_empty()).then(|| words.join(" "))
}

pub async fn search(engine: &Arc<Engine>, raw: Value) -> Result<Value, RpcError> {
    let p: HistorySearchParams = params(raw)?;
    let stores = stores(engine)?;
    let hits = stores
        .app
        .search_tasks(
            p.query.as_deref().and_then(fts_query),
            p.project_id.as_ref().map(project_id).transpose()?,
            p.include_archived,
            p.limit.unwrap_or(50),
        )
        .await
        .map_err(|e| store_error(&e))?;
    ok(&HistorySearchResult {
        hits: hits
            .into_iter()
            .map(|h| TaskHitInfo {
                task: convert::task(&h.task, None),
                project_name: h.project_name,
                snippet: h.snippet,
                workspaces: h.workspaces,
                open_workspaces: h.open_workspaces,
                merged_workspaces: h.merged_workspaces,
            })
            .collect(),
    })
}

pub async fn archive(engine: &Arc<Engine>, raw: Value) -> Result<Value, RpcError> {
    let p: TaskRef = params(raw)?;
    let id = task_id(&p.task_id)?;
    let stores = stores(engine)?;
    stores
        .store
        .archive_task(Actor::User, &id)
        .await
        .map_err(task_store_error)?;
    ok(&Empty {})
}

pub async fn unarchive(engine: &Arc<Engine>, raw: Value) -> Result<Value, RpcError> {
    let p: TaskRef = params(raw)?;
    let id = task_id(&p.task_id)?;
    let stores = stores(engine)?;
    stores
        .app
        .unarchive_task(&id)
        .await
        .map_err(task_store_error)?;
    ok(&Empty {})
}

pub async fn delete(engine: &Arc<Engine>, raw: Value) -> Result<Value, RpcError> {
    let p: TaskDeleteParams = params(raw)?;
    require_confirm(p.confirm)?;
    let id = task_id(&p.task_id)?;
    let stores = stores(engine)?;
    let workspaces = stores
        .store
        .list_workspaces(
            &id,
            ListQuery {
                after: None,
                limit: 500,
            },
        )
        .await
        .map_err(task_store_error)?
        .items;
    for ws in workspaces
        .iter()
        .filter(|w| matches!(w.state, WorkspaceState::Ready | WorkspaceState::Preparing))
    {
        engine
            .tasks
            .discard(&stores, &ws.id, true)
            .await
            .map_err(task_error)?;
    }
    stores
        .store
        .archive_task(Actor::User, &id)
        .await
        .map_err(task_store_error)?;
    let runs = stores
        .store
        .delete_task(&id)
        .await
        .map_err(task_store_error)?;
    let log = Arc::clone(&engine.run_log);
    let _ = tokio::task::spawn_blocking(move || {
        for run in runs {
            let _ = log.delete(&run);
        }
    })
    .await;
    tracing::info!(task_id = %id, "task deleted");
    ok(&Empty {})
}

async fn pause_or_continue(
    engine: &Arc<Engine>,
    raw: Value,
    pause: bool,
) -> Result<Value, RpcError> {
    let p: WorkspaceRef = params(raw)?;
    let id = workspace_id(&p.workspace_id)?;
    let stores = stores(engine)?;
    let runs = stores
        .store
        .list_runs(
            sy_core::ports::RunFilter::Workspace(id.clone()),
            ListQuery {
                after: None,
                limit: 500,
            },
        )
        .await
        .map_err(|e| store_error(&e))?
        .items;
    let run = runs
        .iter()
        .rev()
        .find(|r| r.kind == RunKind::Agent && r.status.is_live())
        .ok_or_else(|| invalid("the agent isn't running"))?;
    let pgid = run
        .pgid
        .ok_or_else(|| invalid("the agent's process isn't known yet"))?;
    crate::pause::apply(&engine.agents, &run.id, pgid, pause)
        .map_err(|e| RpcError::new(ErrorCode::InternalError, e))?;
    engine.tasks.notify_workspace(&id);
    ok(&WorkspaceResult {
        workspace: workspace_dto(engine, &stores, &id).await?,
    })
}

pub async fn pause(engine: &Arc<Engine>, raw: Value) -> Result<Value, RpcError> {
    pause_or_continue(engine, raw, true).await
}

pub async fn unpause(engine: &Arc<Engine>, raw: Value) -> Result<Value, RpcError> {
    pause_or_continue(engine, raw, false).await
}
