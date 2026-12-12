//! `project.*` (spec 0007, AC-1, AC-2).

use std::sync::Arc;

use serde_json::Value;
use sy_core::ids::ProjectId;
use sy_core::model::{Actor, JsonValue};
use sy_core::ports::StoreError;
use sy_core::tasks::InitProject;
use sy_protocol::{
    ErrorCode, IgnoreSuggestion, ProjectAddParams, ProjectBranchesResult, ProjectInitPreview,
    ProjectInspectParams, ProjectInspectResult, ProjectListParams, ProjectListResult, ProjectRef,
    ProjectResult, ProjectSettingSetParams, ProjectSettingsResult, RpcError,
    is_project_settable_key,
};

use super::{convert, stores, task_error};
use crate::dispatch::{ok, params, store_error};
use crate::engine::Engine;
use crate::wire;

/// A wire project id as a typed id. Text that isn't one names no project.
pub(crate) fn project_id(id: &sy_protocol::ProjectId) -> Result<ProjectId, RpcError> {
    ProjectId::parse(&id.0)
        .map_err(|_| RpcError::new(ErrorCode::ProjectNotFound, format!("no project {}", id.0)))
}

pub async fn add(engine: &Arc<Engine>, raw: Value) -> Result<Value, RpcError> {
    let p: ProjectAddParams = params(raw)?;
    let stores = stores(engine)?;
    let project = engine
        .tasks
        .add_project(
            &stores,
            &p.path,
            p.name,
            p.base_branch,
            p.init.map(|i| InitProject {
                message: i.message,
                ignore_suggested: i.ignore_suggested,
            }),
        )
        .await
        .map_err(task_error)?;
    ok(&ProjectResult {
        project: convert::project(&project),
    })
}

pub async fn inspect(engine: &Arc<Engine>, raw: Value) -> Result<Value, RpcError> {
    let p: ProjectInspectParams = params(raw)?;
    let found = engine
        .tasks
        .inspect_folder(&p.path)
        .await
        .map_err(task_error)?;
    let count = |n: usize| u32::try_from(n).unwrap_or(u32::MAX);
    ok(&ProjectInspectResult {
        path: found.path,
        base_branch: found.base_branch,
        init: found.init.map(|i| ProjectInitPreview {
            existing_repo: i.existing_repo,
            files: count(i.files),
            ignores: i
                .ignores
                .into_iter()
                .map(|s| IgnoreSuggestion {
                    pattern: s.pattern,
                    files: count(s.files),
                })
                .collect(),
            nested_repos: i.nested_repos,
        }),
    })
}

pub async fn list(engine: &Arc<Engine>, raw: Value) -> Result<Value, RpcError> {
    let p: ProjectListParams = params(raw)?;
    let stores = stores(engine)?;
    let projects = engine
        .tasks
        .projects(&stores, p.include_archived)
        .await
        .map_err(task_error)?;
    ok(&ProjectListResult {
        projects: projects.iter().map(convert::project).collect(),
    })
}

pub async fn archive(engine: &Arc<Engine>, raw: Value) -> Result<Value, RpcError> {
    let p: ProjectRef = params(raw)?;
    let id = project_id(&p.project_id)?;
    let stores = stores(engine)?;
    let project = engine
        .tasks
        .archive_project(&stores, &id)
        .await
        .map_err(task_error)?;
    ok(&ProjectResult {
        project: convert::project(&project),
    })
}

pub async fn branches(engine: &Arc<Engine>, raw: Value) -> Result<Value, RpcError> {
    let p: ProjectRef = params(raw)?;
    let id = project_id(&p.project_id)?;
    let stores = stores(engine)?;
    let (branches, current) = engine
        .tasks
        .branches(&stores, &id)
        .await
        .map_err(task_error)?;
    ok(&ProjectBranchesResult { branches, current })
}

async fn settings_result(
    stores: &sy_core::tasks::Stores,
    id: &ProjectId,
) -> Result<ProjectSettingsResult, RpcError> {
    let settings = stores
        .store
        .project_settings(id)
        .await
        .map_err(|e| match e {
            StoreError::NotFound => {
                RpcError::new(ErrorCode::ProjectNotFound, format!("no project {id}"))
            }
            other => store_error(&other),
        })?;
    Ok(ProjectSettingsResult {
        project_id: sy_protocol::ProjectId(id.to_string()),
        revision: settings.revision,
        values: settings
            .values
            .iter()
            .map(|(k, v)| (k.clone(), wire::json(v)))
            .collect(),
    })
}

pub async fn settings(engine: &Arc<Engine>, raw: Value) -> Result<Value, RpcError> {
    let p: ProjectRef = params(raw)?;
    let id = project_id(&p.project_id)?;
    let stores = stores(engine)?;
    ok(&settings_result(&stores, &id).await?)
}

pub async fn setting_set(engine: &Arc<Engine>, raw: Value) -> Result<Value, RpcError> {
    let p: ProjectSettingSetParams = params(raw)?;
    if !is_project_settable_key(&p.key) {
        return Err(super::invalid(format!(
            "{} is not a project setting clients may use",
            p.key
        )));
    }
    if p.value.to_string().len() > 256 * 1024 {
        return Err(super::invalid(
            "a project setting is limited to 256 KiB of JSON",
        ));
    }
    let id = project_id(&p.project_id)?;
    let pump = p.key.starts_with("limits.");
    let value: JsonValue =
        serde_json::from_value(p.value).map_err(|e| super::invalid(format!("value: {e}")))?;
    let stores = stores(engine)?;
    stores
        .store
        .set_project_setting(Actor::User, &id, &p.key, value)
        .await
        .map_err(|e| match e {
            StoreError::NotFound => {
                RpcError::new(ErrorCode::ProjectNotFound, format!("no project {id}"))
            }
            other => store_error(&other),
        })?;
    if pump {
        crate::queue::pump(engine);
    }
    ok(&settings_result(&stores, &id).await?)
}
