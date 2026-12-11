//! `workspace.scripts`, `workspace.run_script`, `project.scripts` (spec 0012).

use std::sync::Arc;

use serde_json::Value;
use sy_core::model::RunKind;
use sy_core::scripts::{ProjectScripts, ScriptSource};
use sy_protocol::{
    ErrorCode, ProjectRef, RpcError, RunStarted, ScriptInfo, ScriptsResult, WorkspaceRef,
    WorkspaceRunScriptParams,
};

use super::projects::project_id;
use super::workspaces::workspace_id;
use super::{invalid, stores, task_error};
use crate::dispatch::{ok, params};
use crate::engine::Engine;
use crate::wire;

fn info(scripts: &ProjectScripts, running: &[(String, sy_core::ids::RunId)]) -> ScriptsResult {
    let one = |s: &sy_core::scripts::ScriptDef, live: bool| ScriptInfo {
        name: s.name.clone(),
        command: s.command.clone(),
        source: match s.source {
            ScriptSource::Settings => sy_protocol::ScriptSource::Settings,
            ScriptSource::Repo => sy_protocol::ScriptSource::Repo,
        },
        run_id: live
            .then(|| {
                running
                    .iter()
                    .find(|(n, _)| *n == s.name)
                    .map(|(_, id)| wire::run_id(id))
            })
            .flatten(),
    };
    ScriptsResult {
        setup: scripts.setup.iter().map(|s| one(s, false)).collect(),
        run: scripts.run.iter().map(|s| one(s, true)).collect(),
    }
}

pub async fn workspace_scripts(engine: &Arc<Engine>, raw: Value) -> Result<Value, RpcError> {
    let p: WorkspaceRef = params(raw)?;
    let id = workspace_id(&p.workspace_id)?;
    let stores = stores(engine)?;
    let (ws, _, project) = engine
        .tasks
        .workspace(&stores, &id)
        .await
        .map_err(task_error)?;
    let dir = if std::path::Path::new(&ws.worktree_path).is_dir() {
        ws.worktree_path.clone()
    } else {
        project.repo_path.clone()
    };
    let scripts = engine
        .launch
        .scripts(&stores, &project, &dir)
        .await
        .map_err(invalid)?;
    let mut running = Vec::new();
    for s in &scripts.run {
        if let Some(run) = engine.launch.live_script_run(&stores, &ws, &s.name).await {
            running.push((s.name.clone(), run));
        }
    }
    ok(&info(&scripts, &running))
}

pub async fn project_scripts(engine: &Arc<Engine>, raw: Value) -> Result<Value, RpcError> {
    let p: ProjectRef = params(raw)?;
    let id = project_id(&p.project_id)?;
    let stores = stores(engine)?;
    let project = engine
        .tasks
        .project(&stores, &id)
        .await
        .map_err(task_error)?;
    let scripts = engine
        .launch
        .scripts(&stores, &project, &project.repo_path)
        .await
        .map_err(invalid)?;
    ok(&info(&scripts, &[]))
}

pub async fn run_script(engine: &Arc<Engine>, raw: Value) -> Result<Value, RpcError> {
    if engine.lifecycle.is_draining() {
        return Err(RpcError::new(
            ErrorCode::EngineDraining,
            "the engine is draining and takes no new runs",
        ));
    }
    let p: WorkspaceRunScriptParams = params(raw)?;
    let id = workspace_id(&p.workspace_id)?;
    let stores = stores(engine)?;
    let (ws, _, _) = engine
        .tasks
        .workspace(&stores, &id)
        .await
        .map_err(task_error)?;
    if ws.state != sy_core::model::WorkspaceState::Ready {
        return Err(RpcError::new(
            ErrorCode::WorkspaceNotReady,
            "the workspace isn't ready for scripts",
        ));
    }
    if let Some(run) = engine.launch.live_script_run(&stores, &ws, &p.name).await {
        return ok(&RunStarted {
            run_id: wire::run_id(&run),
        });
    }
    let scripts = engine
        .launch
        .scripts(
            &stores,
            &engine
                .tasks
                .project(&stores, &ws.project_id)
                .await
                .map_err(task_error)?,
            &ws.worktree_path,
        )
        .await
        .map_err(invalid)?;
    let script = scripts
        .run
        .iter()
        .find(|s| s.name == p.name)
        .ok_or_else(|| invalid(format!("no run script named {}", p.name)))?;
    let run = engine
        .launch
        .start_script(&stores, &ws, RunKind::RunScript, script)
        .await
        .map_err(|e| RpcError::new(ErrorCode::InternalError, e))?;
    engine.tasks.notify_workspace(&id);
    ok(&RunStarted {
        run_id: wire::run_id(&run),
    })
}
