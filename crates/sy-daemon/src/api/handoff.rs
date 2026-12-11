//! Editor and terminal handoff (spec 0018).

use std::sync::Arc;

use serde_json::Value;
use sy_core::model::{JsonValue, WorkspaceState};
use sy_infra::handoff::{self, App, AppKind};
use sy_protocol::{
    Empty, ErrorCode, HandoffApp, HandoffApps, HandoffTarget, RpcError, WorkspaceOpenParams,
};

use super::workspaces::workspace_id;
use super::{invalid, stores, task_error};
use crate::dispatch::{ok, params};
use crate::engine::Engine;

fn dto(a: &App) -> HandoffApp {
    HandoffApp {
        id: a.id.to_owned(),
        name: a.name.to_owned(),
        path: a.path.clone(),
    }
}

async fn detected() -> Result<Vec<App>, RpcError> {
    tokio::task::spawn_blocking(handoff::detect)
        .await
        .map_err(|e| RpcError::new(ErrorCode::InternalError, e.to_string()))
}

async fn chosen(engine: &Engine, key: &str) -> Option<String> {
    let store = engine.store()?;
    match store.get_setting(key).await.ok().flatten() {
        Some(JsonValue::String(s)) if !s.is_empty() => Some(s),
        _ => None,
    }
}

pub async fn apps(engine: &Arc<Engine>, _raw: Value) -> Result<Value, RpcError> {
    let apps = detected().await?;
    let editors: Vec<&App> = apps.iter().filter(|a| a.kind == AppKind::Editor).collect();
    let terminals: Vec<&App> = apps
        .iter()
        .filter(|a| a.kind == AppKind::Terminal)
        .collect();
    let editor = chosen(engine, "editor.app")
        .await
        .filter(|id| editors.iter().any(|a| a.id == id))
        .or_else(|| editors.first().map(|a| a.id.to_owned()));
    let terminal = chosen(engine, "editor.terminal")
        .await
        .filter(|id| terminals.iter().any(|a| a.id == id))
        .or_else(|| {
            terminals
                .iter()
                .find(|a| a.id == "terminal")
                .or(terminals.first())
                .map(|a| a.id.to_owned())
        });
    ok(&HandoffApps {
        editors: editors.into_iter().map(dto).collect(),
        terminals: terminals.into_iter().map(dto).collect(),
        editor,
        terminal,
    })
}

pub async fn open(engine: &Arc<Engine>, raw: Value) -> Result<Value, RpcError> {
    let p: WorkspaceOpenParams = params(raw)?;
    let id = workspace_id(&p.workspace_id)?;
    let stores = stores(engine)?;
    let (ws, _, _) = engine
        .tasks
        .workspace(&stores, &id)
        .await
        .map_err(task_error)?;
    if ws.state != WorkspaceState::Ready {
        return Err(RpcError::new(
            ErrorCode::WorkspaceClosed,
            "this workspace has no worktree to open",
        ));
    }
    let apps = detected().await?;
    let (kind, key) = match p.target {
        HandoffTarget::Editor => (AppKind::Editor, "editor.app"),
        HandoffTarget::Terminal => (AppKind::Terminal, "editor.terminal"),
    };
    let want = match p.app {
        Some(app) => Some(app),
        None => chosen(engine, key).await,
    };
    let app = want
        .and_then(|id| apps.iter().find(|a| a.id == id && a.kind == kind))
        .or_else(|| match kind {
            AppKind::Terminal => apps.iter().find(|a| a.id == "terminal"),
            AppKind::Editor => apps.iter().find(|a| a.kind == AppKind::Editor),
        })
        .ok_or_else(|| invalid("no app of that kind is installed; pick one in Settings"))?;
    let (app_id, dir) = (app.id, ws.worktree_path.clone());
    tokio::task::spawn_blocking(move || handoff::open(app_id, &dir))
        .await
        .map_err(|e| RpcError::new(ErrorCode::InternalError, e.to_string()))?
        .map_err(|e| RpcError::new(ErrorCode::InternalError, e))?;
    ok(&Empty {})
}
