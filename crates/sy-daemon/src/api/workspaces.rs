//! `task.create` and `workspace.*` (spec 0007).

use std::sync::Arc;

use serde_json::Value;
use sy_core::app_store::BoardQuery;
use sy_core::ids::{TaskId, WorkspaceId};
use sy_core::ports::{ListQuery, RunFilter};
use sy_core::tasks::CreateTask;
use sy_protocol::{
    ErrorCode, MergeStrategy, RpcError, TaskCreateParams, TaskCreateResult, WorkspaceDetail,
    WorkspaceDiscardParams, WorkspaceFollowUpParams, WorkspaceFollowUpResult, WorkspaceListParams,
    WorkspaceListResult, WorkspaceMergeParams, WorkspaceMergeResult, WorkspaceRef, WorkspaceResult,
};

use super::projects::project_id;
use super::{convert, invalid, require_confirm, stores, task_error};
use crate::dispatch::{ok, params, store_error};
use crate::engine::Engine;
use crate::wire;

/// A wire workspace id as a typed id. Text that isn't one names no workspace.
pub(crate) fn workspace_id(id: &sy_protocol::WorkspaceId) -> Result<WorkspaceId, RpcError> {
    WorkspaceId::parse(&id.0).map_err(|_| {
        RpcError::new(
            ErrorCode::WorkspaceNotFound,
            format!("no workspace {}", id.0),
        )
    })
}

fn task_id(id: &sy_protocol::TaskId) -> Result<TaskId, RpcError> {
    TaskId::parse(&id.0)
        .map_err(|_| RpcError::new(ErrorCode::TaskNotFound, format!("no task {}", id.0)))
}

/// The board row of a workspace, as a wire workspace.
pub(crate) async fn workspace_dto(
    engine: &Engine,
    stores: &sy_core::tasks::Stores,
    id: &WorkspaceId,
) -> Result<sy_protocol::Workspace, RpcError> {
    let row = stores.app.board_row(id).await.map_err(|e| match e {
        sy_core::ports::StoreError::NotFound => {
            RpcError::new(ErrorCode::WorkspaceNotFound, format!("no workspace {id}"))
        }
        other => store_error(&other),
    })?;
    Ok(convert::workspace(engine, &row))
}

pub async fn create_task(engine: &Arc<Engine>, raw: Value) -> Result<Value, RpcError> {
    if engine.lifecycle.is_draining() {
        return Err(RpcError::new(
            ErrorCode::EngineDraining,
            "the engine is draining and takes no new tasks",
        ));
    }
    let p: TaskCreateParams = params(raw)?;
    let project = project_id(&p.project_id)?;
    let parent = p.parent_task_id.as_ref().map(task_id).transpose()?;
    let agents = p
        .agents
        .iter()
        .map(|a| {
            let options = a.options.clone().unwrap_or_else(|| serde_json::json!({}));
            if !options.is_object() {
                return Err(invalid("agent options must be an object"));
            }
            Ok((a.agent_id.clone(), options.to_string()))
        })
        .collect::<Result<Vec<_>, _>>()?;
    let stores = stores(engine)?;
    let (task, workspaces) = engine
        .tasks
        .create_task(
            &stores,
            CreateTask {
                project_id: project,
                prompt: p.prompt,
                title: p.title,
                base_ref: p.base_ref,
                agents,
                parent_task_id: parent,
            },
        )
        .await
        .map_err(task_error)?;
    if let Some(template) = p.template_id.as_deref().filter(|t| t.starts_with("tpl_"))
        && let Err(err) = stores.app.set_task_template(&task.id, template).await
    {
        tracing::warn!(err = %sy_log::chain(&err), "could not record the task's template");
    }
    let mut dtos = Vec::with_capacity(workspaces.len());
    for ws in &workspaces {
        dtos.push(workspace_dto(engine, &stores, &ws.id).await?);
    }
    ok(&TaskCreateResult {
        task: convert::task(&task, p.template_id),
        workspaces: dtos,
    })
}

pub async fn list(engine: &Arc<Engine>, raw: Value) -> Result<Value, RpcError> {
    let p: WorkspaceListParams = params(raw)?;
    let stores = stores(engine)?;
    let rows = stores
        .app
        .board(BoardQuery {
            project_id: p.project_id.as_ref().map(project_id).transpose()?,
            task_id: p.task_id.as_ref().map(task_id).transpose()?,
            include_closed: p.include_closed,
            limit: p.limit.unwrap_or(500),
        })
        .await
        .map_err(|e| store_error(&e))?;
    ok(&WorkspaceListResult {
        workspaces: rows.iter().map(|r| convert::workspace(engine, r)).collect(),
    })
}

/// How many open workspaces need you; `None` while storage can't say.
pub async fn needs_you(engine: &Arc<Engine>) -> Option<u32> {
    let rows = stores(engine)
        .ok()?
        .app
        .board(BoardQuery {
            project_id: None,
            task_id: None,
            include_closed: false,
            limit: 500,
        })
        .await
        .ok()?;
    let count = rows
        .iter()
        .filter(|r| convert::workspace(engine, r).needs_you)
        .count();
    u32::try_from(count).ok()
}

pub async fn get(engine: &Arc<Engine>, raw: Value) -> Result<Value, RpcError> {
    let p: WorkspaceRef = params(raw)?;
    let id = workspace_id(&p.workspace_id)?;
    let stores = stores(engine)?;
    let (_, task, project) = engine
        .tasks
        .workspace(&stores, &id)
        .await
        .map_err(task_error)?;
    let row = stores
        .app
        .board_row(&id)
        .await
        .map_err(|e| store_error(&e))?;
    let runs = stores
        .store
        .list_runs(
            RunFilter::Workspace(id.clone()),
            ListQuery {
                after: None,
                limit: 500,
            },
        )
        .await
        .map_err(|e| store_error(&e))?;
    // You may have edited its files yourself since the last count.
    engine.changes.refresh(&id);
    ok(&WorkspaceDetail {
        workspace: convert::workspace(engine, &row),
        task: convert::task(&task, row.template_id.clone()),
        project: convert::project(&project),
        runs: runs.items.iter().map(convert::run).collect(),
    })
}

pub async fn diff(engine: &Arc<Engine>, raw: Value) -> Result<Value, RpcError> {
    let p: WorkspaceRef = params(raw)?;
    let id = workspace_id(&p.workspace_id)?;
    let stores = stores(engine)?;
    let diff = engine.tasks.diff(&stores, &id).await.map_err(task_error)?;
    engine.changes.refresh(&id);
    ok(&convert::diff(&diff))
}

pub async fn merge(engine: &Arc<Engine>, raw: Value) -> Result<Value, RpcError> {
    let p: WorkspaceMergeParams = params(raw)?;
    require_confirm(p.confirm)?;
    let id = workspace_id(&p.workspace_id)?;
    let stores = stores(engine)?;
    let (_, commit) = engine
        .tasks
        .merge(
            &stores,
            &id,
            p.strategy == MergeStrategy::Squash,
            p.message,
            p.delete_branch.unwrap_or(true),
        )
        .await
        .map_err(task_error)?;
    ok(&WorkspaceMergeResult {
        workspace: workspace_dto(engine, &stores, &id).await?,
        commit,
    })
}

pub async fn discard(engine: &Arc<Engine>, raw: Value) -> Result<Value, RpcError> {
    let p: WorkspaceDiscardParams = params(raw)?;
    require_confirm(p.confirm)?;
    let id = workspace_id(&p.workspace_id)?;
    let stores = stores(engine)?;
    engine
        .tasks
        .discard(&stores, &id, p.delete_branch.unwrap_or(true))
        .await
        .map_err(task_error)?;
    ok(&WorkspaceResult {
        workspace: workspace_dto(engine, &stores, &id).await?,
    })
}

pub async fn follow_up(engine: &Arc<Engine>, raw: Value) -> Result<Value, RpcError> {
    let p: WorkspaceFollowUpParams = params(raw)?;
    let id = workspace_id(&p.workspace_id)?;
    let stores = stores(engine)?;
    let (run, started) = engine
        .tasks
        .follow_up(&stores, &id, p.text)
        .await
        .map_err(task_error)?;
    ok(&WorkspaceFollowUpResult {
        run_id: wire::run_id(&run),
        started,
    })
}

pub async fn mark_seen(engine: &Arc<Engine>, raw: Value) -> Result<Value, RpcError> {
    let p: WorkspaceRef = params(raw)?;
    let id = workspace_id(&p.workspace_id)?;
    let stores = stores(engine)?;
    stores
        .app
        .mark_seen(&id, engine.tasks.now_ms())
        .await
        .map_err(|e| store_error(&e))?;
    engine.tasks.notify_workspace(&id);
    ok(&WorkspaceResult {
        workspace: workspace_dto(engine, &stores, &id).await?,
    })
}

/// `workspace.interrupt`: end the agent's turn, not the agent.
pub async fn interrupt(engine: &Arc<Engine>, raw: Value) -> Result<Value, RpcError> {
    let p: WorkspaceRef = params(raw)?;
    let id = workspace_id(&p.workspace_id)?;
    let stores = stores(engine)?;
    let row = stores
        .app
        .board_row(&id)
        .await
        .map_err(|e| store_error(&e))?;
    let live = row.latest_agent_run.filter(|r| r.status.is_live());
    if !live.is_some_and(|r| engine.agents.interrupt(&r.id)) {
        return Err(invalid("the agent isn't running"));
    }
    ok(&WorkspaceResult {
        workspace: workspace_dto(engine, &stores, &id).await?,
    })
}

pub async fn pick_winner(engine: &Arc<Engine>, raw: Value) -> Result<Value, RpcError> {
    let p: sy_protocol::WorkspacePickWinnerParams = params(raw)?;
    require_confirm(p.confirm)?;
    let id = workspace_id(&p.workspace_id)?;
    let stores = stores(engine)?;
    let (_, commit, discarded) = engine
        .tasks
        .pick_winner(&stores, &id, p.strategy == MergeStrategy::Squash)
        .await
        .map_err(task_error)?;
    ok(&sy_protocol::WorkspacePickWinnerResult {
        workspace: workspace_dto(engine, &stores, &id).await?,
        commit,
        discarded: u32::try_from(discarded).unwrap_or(u32::MAX),
    })
}

pub async fn resume(engine: &Arc<Engine>, raw: Value) -> Result<Value, RpcError> {
    let p: WorkspaceRef = params(raw)?;
    let id = workspace_id(&p.workspace_id)?;
    let stores = stores(engine)?;
    let run = engine
        .tasks
        .resume(&stores, &id)
        .await
        .map_err(task_error)?;
    ok(&sy_protocol::RunStarted {
        run_id: wire::run_id(&run),
    })
}

pub async fn restart(engine: &Arc<Engine>, raw: Value) -> Result<Value, RpcError> {
    let p: WorkspaceRef = params(raw)?;
    let id = workspace_id(&p.workspace_id)?;
    let stores = stores(engine)?;
    let run = engine
        .tasks
        .restart(&stores, &id)
        .await
        .map_err(task_error)?;
    ok(&sy_protocol::RunStarted {
        run_id: wire::run_id(&run),
    })
}

pub async fn resume_all(engine: &Arc<Engine>, _raw: Value) -> Result<Value, RpcError> {
    let stores = stores(engine)?;
    let rows = stores
        .app
        .board(BoardQuery {
            project_id: None,
            task_id: None,
            include_closed: false,
            limit: 500,
        })
        .await
        .map_err(|e| store_error(&e))?;
    let mut result = sy_protocol::ResumeAllResult {
        resumed: 0,
        restarted: 0,
        failed: Vec::new(),
    };
    for row in rows {
        let Some(run) = &row.latest_agent_run else {
            continue;
        };
        if row.workspace.state != sy_core::model::WorkspaceState::Ready
            || run.status != sy_core::model::RunStatus::Lost
        {
            continue;
        }
        let id = row.workspace.id.clone();
        let outcome = if run.agent_session_ref.is_some() {
            match engine.tasks.resume(&stores, &id).await {
                Ok(_) => {
                    result.resumed += 1;
                    continue;
                }
                Err(_) => engine.tasks.restart(&stores, &id).await,
            }
        } else {
            engine.tasks.restart(&stores, &id).await
        };
        match outcome {
            Ok(_) => result.restarted += 1,
            Err(e) => result.failed.push(format!("{}: {e}", row.task.title)),
        }
    }
    ok(&result)
}
