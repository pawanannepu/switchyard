//! Agent managed workspaces (spec 0028): an agent creates, checks, follows
//! up and closes workspaces through `sy-mcp`, identified by its run's
//! signal token, inside its own project, within the limits below.

use std::sync::Arc;

use serde_json::Value;
use sy_core::app_store::BoardQuery;
use sy_core::model::{JsonValue, Project, Workspace, WorkspaceState};
use sy_core::ports::EventFilter;
use sy_core::tasks::{CreateTask, Stores};
use sy_protocol::{
    AgentCtlCreateParams, AgentCtlFollowUp, AgentCtlList, AgentCtlToken, AgentCtlWorkspace,
    AgentCtlWorkspaceInfo, ErrorCode, RpcError, WorkspaceFollowUpResult,
};

use super::workspaces::workspace_id;
use super::{convert, invalid, stores, task_error};
use crate::dispatch::{ok, params, store_error};
use crate::engine::Engine;
use crate::wire;

/// Open agent created workspaces one caller may have.
const MAX_CREATED: usize = 5;

fn refused(message: impl Into<String>) -> RpcError {
    RpcError::new(ErrorCode::NotAllowedForClient, message.into())
}

/// The calling agent's workspace and project, once the token and the
/// project setting allow it.
async fn caller(
    engine: &Arc<Engine>,
    token: &str,
) -> Result<(Stores, Workspace, Project), RpcError> {
    let run = engine.agents.run_for_token(token).ok_or_else(|| {
        RpcError::new(ErrorCode::SignalTokenUnknown, "the token names no live run")
    })?;
    let stores = stores(engine)?;
    let row = stores
        .store
        .get_run(&run)
        .await
        .map_err(|e| store_error(&e))?;
    let (ws, _, project) = engine
        .tasks
        .workspace(&stores, &row.workspace_id)
        .await
        .map_err(task_error)?;
    let settings = stores
        .store
        .project_settings(&project.id)
        .await
        .map_err(|e| store_error(&e))?;
    if !matches!(
        settings.values.get("agent.workspace_control"),
        Some(JsonValue::Bool(true))
    ) {
        return Err(refused(
            "workspace control is off for this project; turn it on in switchyard's project settings",
        ));
    }
    Ok((stores, ws, project))
}

/// A workspace the caller created, or a refusal.
async fn owned(
    engine: &Arc<Engine>,
    stores: &Stores,
    caller: &Workspace,
    id: &sy_protocol::WorkspaceId,
) -> Result<Workspace, RpcError> {
    let id = workspace_id(id)?;
    let (ws, task, _) = engine
        .tasks
        .workspace(stores, &id)
        .await
        .map_err(task_error)?;
    let creator = stores
        .app
        .task_creator(&task.id)
        .await
        .map_err(|e| store_error(&e))?;
    if creator.as_ref() != Some(&caller.id) {
        return Err(refused("you can only manage workspaces you created"));
    }
    Ok(ws)
}

async fn info(
    engine: &Arc<Engine>,
    stores: &Stores,
    ws: &Workspace,
) -> Result<AgentCtlWorkspaceInfo, RpcError> {
    let row = stores
        .app
        .board_row(&ws.id)
        .await
        .map_err(|e| store_error(&e))?;
    let dto = convert::workspace(engine, &row);
    let files_changed = if ws.state == WorkspaceState::Ready {
        engine
            .tasks
            .diff(stores, &ws.id)
            .await
            .ok()
            .map(|d| u32::try_from(d.files.len()).unwrap_or(u32::MAX))
    } else {
        None
    };
    let events = stores
        .store
        .events_since(
            0,
            500,
            EventFilter {
                project_id: None,
                task_id: None,
                workspace_id: Some(ws.id.clone()),
                run_id: None,
                // The newest ones: the last message is what matters.
                before: Some(i64::MAX),
            },
        )
        .await
        .map_err(|e| store_error(&e))?;
    let last_message = events.events.iter().rev().find_map(|e| match &e.kind {
        sy_core::model::EventKind::Message { role, text }
            if *role == sy_core::model::MessageRole::Agent =>
        {
            Some(text.chars().take(4000).collect())
        }
        _ => None,
    });
    Ok(AgentCtlWorkspaceInfo {
        workspace_id: dto.id,
        title: dto.title,
        agent_id: dto.agent_id,
        branch: dto.branch,
        status: dto.status,
        files_changed,
        last_message,
    })
}

async fn created_by(
    stores: &Stores,
    caller: &Workspace,
    project: &Project,
    open_only: bool,
) -> Result<Vec<Workspace>, RpcError> {
    let rows = stores
        .app
        .board(BoardQuery {
            project_id: Some(project.id.clone()),
            task_id: None,
            include_closed: !open_only,
            limit: 500,
        })
        .await
        .map_err(|e| store_error(&e))?;
    let mut out = Vec::new();
    for row in rows {
        if stores
            .app
            .task_creator(&row.task.id)
            .await
            .ok()
            .flatten()
            .as_ref()
            == Some(&caller.id)
        {
            out.push(row.workspace);
        }
    }
    Ok(out)
}

pub async fn create(engine: &Arc<Engine>, raw: Value) -> Result<Value, RpcError> {
    let p: AgentCtlCreateParams = params(raw)?;
    let (stores, caller_ws, project) = caller(engine, &p.token).await?;
    let caller_task = stores
        .store
        .get_task(&caller_ws.task_id)
        .await
        .map_err(|e| store_error(&e))?;
    if stores
        .app
        .task_creator(&caller_task.id)
        .await
        .map_err(|e| store_error(&e))?
        .is_some()
    {
        return Err(refused("a workspace created by an agent can't create more"));
    }
    let open = created_by(&stores, &caller_ws, &project, true)
        .await?
        .into_iter()
        .filter(|w| matches!(w.state, WorkspaceState::Ready | WorkspaceState::Preparing))
        .count();
    if open >= MAX_CREATED {
        return Err(refused(format!(
            "you already have {MAX_CREATED} open workspaces; close one first"
        )));
    }
    let agent = p.agent_id.unwrap_or_else(|| caller_ws.agent_id.clone());
    let (task, workspaces) = engine
        .tasks
        .create_task(
            &stores,
            CreateTask {
                project_id: project.id.clone(),
                prompt: p.prompt,
                title: p.title,
                base_ref: p.base_ref,
                agents: vec![(agent, "{}".to_owned())],
                parent_task_id: Some(caller_task.id.clone()),
            },
        )
        .await
        .map_err(task_error)?;
    stores
        .app
        .set_task_creator(&task.id, &caller_ws.id)
        .await
        .map_err(|e| store_error(&e))?;
    tracing::info!(task_id = %task.id, by_workspace = %caller_ws.id, "an agent created a workspace");
    let ws = workspaces
        .into_iter()
        .next()
        .ok_or_else(|| invalid("no workspace was created"))?;
    ok(&info(engine, &stores, &ws).await?)
}

pub async fn list(engine: &Arc<Engine>, raw: Value) -> Result<Value, RpcError> {
    let p: AgentCtlToken = params(raw)?;
    let (stores, caller_ws, project) = caller(engine, &p.token).await?;
    let mut workspaces = Vec::new();
    for ws in created_by(&stores, &caller_ws, &project, false).await? {
        workspaces.push(info(engine, &stores, &ws).await?);
    }
    ok(&AgentCtlList { workspaces })
}

pub async fn status(engine: &Arc<Engine>, raw: Value) -> Result<Value, RpcError> {
    let p: AgentCtlWorkspace = params(raw)?;
    let (stores, caller_ws, _) = caller(engine, &p.token).await?;
    let ws = owned(engine, &stores, &caller_ws, &p.workspace_id).await?;
    ok(&info(engine, &stores, &ws).await?)
}

pub async fn follow_up(engine: &Arc<Engine>, raw: Value) -> Result<Value, RpcError> {
    let p: AgentCtlFollowUp = params(raw)?;
    let (stores, caller_ws, _) = caller(engine, &p.token).await?;
    let ws = owned(engine, &stores, &caller_ws, &p.workspace_id).await?;
    let (run, started) = engine
        .tasks
        .follow_up(&stores, &ws.id, p.text)
        .await
        .map_err(task_error)?;
    ok(&WorkspaceFollowUpResult {
        run_id: wire::run_id(&run),
        started,
    })
}

pub async fn close(engine: &Arc<Engine>, raw: Value) -> Result<Value, RpcError> {
    let p: AgentCtlWorkspace = params(raw)?;
    let (stores, caller_ws, _) = caller(engine, &p.token).await?;
    let ws = owned(engine, &stores, &caller_ws, &p.workspace_id).await?;
    let closed = engine
        .tasks
        .discard(&stores, &ws.id, true)
        .await
        .map_err(task_error)?;
    tracing::info!(workspace_id = %ws.id, by_workspace = %caller_ws.id, "an agent closed a workspace");
    ok(&info(engine, &stores, &closed).await?)
}
