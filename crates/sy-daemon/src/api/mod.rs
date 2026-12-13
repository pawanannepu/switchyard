//! Handlers for the product methods (features 7 and later). `dispatch`
//! runs the shared gate first, then hands any method it doesn't own here.

pub mod agentctl;
pub mod agents;
mod approvals;
pub mod attention;
mod convert;
mod handoff;
mod history;
mod pr;
pub(crate) mod projects;
mod review;
mod scripts;
mod settings;
mod templates;
pub mod usage;
pub(crate) mod workspaces;

use std::sync::Arc;

use serde_json::{Value, json};
use sy_core::tasks::{Stores, TaskError, TaskNotice};
use sy_protocol::{ErrorCode, RpcError, methods, notification_line};
use tokio::sync::mpsc;

use crate::dispatch::store_error;
use crate::engine::Engine;

/// Answer one product method, or `MethodNotFound`.
pub async fn route(engine: &Arc<Engine>, method: &str, raw: Value) -> Result<Value, RpcError> {
    match method {
        methods::SETTING_GET => settings::get(engine, raw).await,
        methods::SETTING_SET => settings::set(engine, raw).await,
        methods::PROJECT_ADD => projects::add(engine, raw).await,
        methods::PROJECT_INSPECT => projects::inspect(engine, raw).await,
        methods::PROJECT_LIST => projects::list(engine, raw).await,
        methods::PROJECT_ARCHIVE => projects::archive(engine, raw).await,
        methods::PROJECT_BRANCHES => projects::branches(engine, raw).await,
        methods::TASK_CREATE => workspaces::create_task(engine, raw).await,
        methods::WORKSPACE_LIST => workspaces::list(engine, raw).await,
        methods::WORKSPACE_GET => workspaces::get(engine, raw).await,
        methods::WORKSPACE_DIFF => workspaces::diff(engine, raw).await,
        methods::WORKSPACE_MERGE => workspaces::merge(engine, raw).await,
        methods::WORKSPACE_DISCARD => workspaces::discard(engine, raw).await,
        methods::WORKSPACE_FOLLOW_UP => workspaces::follow_up(engine, raw).await,
        methods::WORKSPACE_MARK_SEEN => workspaces::mark_seen(engine, raw).await,
        methods::WORKSPACE_INTERRUPT => workspaces::interrupt(engine, raw).await,
        methods::APPROVAL_HISTORY => approvals::history(engine, raw).await,
        methods::PROJECT_SETTINGS => projects::settings(engine, raw).await,
        methods::WORKSPACE_HUNK => review::hunk(engine, raw).await,
        methods::WORKSPACE_FILE_READ => review::file_read(engine, raw).await,
        methods::WORKSPACE_FILE_WRITE => review::file_write(engine, raw).await,
        methods::REVIEW_COMMENTS => review::comments(engine, raw).await,
        methods::REVIEW_COMMENT_ADD => review::comment_add(engine, raw).await,
        methods::REVIEW_COMMENT_UPDATE => review::comment_update(engine, raw).await,
        methods::REVIEW_COMMENT_DELETE => review::comment_delete(engine, raw).await,
        methods::REVIEW_SEND => review::send(engine, raw).await,
        methods::WORKSPACE_PICK_WINNER => workspaces::pick_winner(engine, raw).await,
        methods::WORKSPACE_RESUME => workspaces::resume(engine, raw).await,
        methods::WORKSPACE_RESTART => workspaces::restart(engine, raw).await,
        methods::WORKSPACE_RESUME_ALL => workspaces::resume_all(engine, raw).await,
        methods::QUEUE_LIST => queue_list(),
        methods::AGENTCTL_CREATE => agentctl::create(engine, raw).await,
        methods::AGENTCTL_LIST => agentctl::list(engine, raw).await,
        methods::AGENTCTL_STATUS => agentctl::status(engine, raw).await,
        methods::AGENTCTL_FOLLOW_UP => agentctl::follow_up(engine, raw).await,
        methods::AGENTCTL_CLOSE => agentctl::close(engine, raw).await,
        methods::EXTENSION_LIST => crate::extensions::list(engine, raw).await,
        methods::EXTENSION_SAVE => crate::extensions::save(engine, raw).await,
        methods::EXTENSION_DELETE => crate::extensions::delete(engine, raw).await,
        methods::TEMPLATE_LIST => templates::list(engine, raw).await,
        methods::TEMPLATE_SAVE => templates::save(engine, raw).await,
        methods::TEMPLATE_DELETE => templates::delete(engine, raw).await,
        methods::HISTORY_SEARCH => history::search(engine, raw).await,
        methods::TASK_ARCHIVE => history::archive(engine, raw).await,
        methods::TASK_UNARCHIVE => history::unarchive(engine, raw).await,
        methods::TASK_DELETE => history::delete(engine, raw).await,
        methods::WORKSPACE_PAUSE => history::pause(engine, raw).await,
        methods::WORKSPACE_UNPAUSE => history::unpause(engine, raw).await,
        methods::WORKSPACE_COMMIT => pr::commit(engine, raw).await,
        methods::PR_GET => pr::get(engine, raw).await,
        methods::PR_DRAFT => pr::draft(engine, raw).await,
        methods::PR_PUSH => pr::push(engine, raw).await,
        methods::PR_CREATE => pr::create(engine, raw).await,
        methods::PR_REFRESH => pr::refresh(engine, raw).await,
        methods::PR_FIX_CHECK => pr::fix_check(engine, raw).await,
        methods::USAGE_SUMMARY => usage::summary(engine, raw).await,
        methods::HANDOFF_APPS => handoff::apps(engine, raw).await,
        methods::WORKSPACE_OPEN => handoff::open(engine, raw).await,
        methods::SYSTEM_CHECK => system_check(engine).await,
        methods::AGENT_ADD => agents::add(engine, raw).await,
        methods::AGENT_UPDATE => agents::update(engine, raw).await,
        methods::AGENT_REMOVE => agents::remove(engine, raw).await,
        methods::AGENT_CONFIG => agents::config(engine, raw).await,
        methods::ENV_LIST => crate::envvars::list(engine, raw).await,
        methods::ENV_SET => crate::envvars::set(engine, raw).await,
        methods::ENV_DELETE => crate::envvars::delete(engine, raw).await,
        methods::WORKSPACE_SCRIPTS => scripts::workspace_scripts(engine, raw).await,
        methods::WORKSPACE_RUN_SCRIPT => scripts::run_script(engine, raw).await,
        methods::PROJECT_SCRIPTS => scripts::project_scripts(engine, raw).await,
        methods::PROJECT_SETTING_SET => projects::setting_set(engine, raw).await,
        other => Err(RpcError::new(
            ErrorCode::MethodNotFound,
            format!("no method {other}"),
        )),
    }
}

/// `system.check` (spec 0016, AC-1).
async fn system_check(engine: &Arc<Engine>) -> Result<Value, RpcError> {
    let git = Arc::clone(engine.tasks.git());
    let version = tokio::task::spawn_blocking(move || git.version())
        .await
        .map_err(|e| RpcError::new(ErrorCode::InternalError, e.to_string()))?;
    let git = match version {
        Ok(v) => {
            let mut parts = v.split('.').map(|p| p.parse::<u32>().unwrap_or(0));
            let (major, minor) = (parts.next().unwrap_or(0), parts.next().unwrap_or(0));
            let ok = (major, minor) >= (2, 38);
            sy_protocol::GitCheck {
                ok,
                message: (!ok).then(|| {
                    format!("git {v} is too old; switchyard needs 2.38 or newer (brew install git)")
                }),
                version: Some(v),
            }
        }
        Err(e) => sy_protocol::GitCheck {
            ok: false,
            version: None,
            message: Some(e.message),
        },
    };
    crate::dispatch::ok(&sy_protocol::SystemCheck {
        git,
        login_env: engine
            .login
            .current()
            .as_deref()
            .map(crate::wire::login_env),
        sandbox: sy_protocol::SandboxInfo {
            available: engine.agents.has_sandbox(),
            kind: engine.agents.sandbox_kind().map(str::to_owned),
        },
    })
}

/// `queue.list` (spec 0022, AC-4).
fn queue_list() -> Result<Value, RpcError> {
    crate::dispatch::ok(&sy_protocol::QueueListResult {
        queued: crate::queue::list()
            .into_iter()
            .enumerate()
            .map(|(i, (run, ws))| sy_protocol::QueuedRun {
                run_id: crate::wire::run_id(&run),
                workspace_id: sy_protocol::WorkspaceId(ws.to_string()),
                position: u32::try_from(i + 1).unwrap_or(u32::MAX),
            })
            .collect(),
    })
}

/// React to a committed journal event: attention (spec 0009) and the
/// features that follow it.
pub fn observe(engine: &Arc<Engine>, kind: &sy_core::model::EventKind) {
    attention::observe_event(engine, kind);
    if let sy_core::model::EventKind::RunStatusChanged { status, .. } = kind
        && *status != sy_core::model::RunStatus::Starting
        && *status != sy_core::model::RunStatus::Running
    {
        crate::queue::pump(engine);
    }
}

pub use pr::spawn_poller as spawn_pr_poller;
pub(crate) use projects::project_id;

/// An `InvalidParams` error.
pub(crate) fn invalid(message: impl Into<String>) -> RpcError {
    RpcError::new(ErrorCode::InvalidParams, message.into())
}

/// Both stores, or `StorageUnavailable`.
pub(crate) fn stores(engine: &Engine) -> Result<Stores, RpcError> {
    engine.stores().ok_or_else(|| {
        RpcError::new(
            ErrorCode::StorageUnavailable,
            "storage is unavailable; see engine.info storage, and storage.recover",
        )
    })
}

/// Refuse a destructive call without `confirm: true` (spec 0007, AC-11).
pub(crate) fn require_confirm(confirm: bool) -> Result<(), RpcError> {
    if confirm {
        Ok(())
    } else {
        Err(RpcError::new(
            ErrorCode::ConfirmRequired,
            "this changes your repository; pass confirm: true",
        ))
    }
}

/// A task use case error as a protocol error.
pub(crate) fn task_error(err: TaskError) -> RpcError {
    let message = err.to_string();
    match err {
        TaskError::NotARepo(_) => RpcError::new(ErrorCode::NotAGitRepo, message),
        TaskError::ProjectExists(project) => RpcError::new(ErrorCode::ProjectExists, message)
            .with_data(json!({ "project": convert::project(&project) })),
        TaskError::ProjectNotFound => RpcError::new(ErrorCode::ProjectNotFound, message),
        TaskError::TaskNotFound => RpcError::new(ErrorCode::TaskNotFound, message),
        TaskError::WorkspaceNotFound => RpcError::new(ErrorCode::WorkspaceNotFound, message),
        TaskError::WorkspaceClosed(_) => RpcError::new(ErrorCode::WorkspaceClosed, message),
        TaskError::NotReady => RpcError::new(ErrorCode::WorkspaceNotReady, message),
        TaskError::Invalid(_) => RpcError::new(ErrorCode::InvalidParams, message),
        TaskError::UnknownAgent(_) => RpcError::new(ErrorCode::AgentNotFound, message),
        TaskError::MergeConflict(paths) => {
            RpcError::new(ErrorCode::MergeConflict, message).with_data(json!({ "paths": paths }))
        }
        TaskError::BaseDirty { paths, .. } => {
            RpcError::new(ErrorCode::BaseDirty, message).with_data(json!({ "paths": paths }))
        }
        TaskError::BaseMoved => RpcError::new(ErrorCode::BaseMoved, message),
        TaskError::Git(_) => RpcError::new(ErrorCode::GitFailed, message),
        TaskError::Store(e) => store_error(&e),
        TaskError::Start(e) => RpcError::new(ErrorCode::InternalError, e.to_string()),
    }
}

/// Turn task notices into `workspace.changed` and `project.changed`.
pub fn spawn_task_notices(engine: &Arc<Engine>, mut rx: mpsc::UnboundedReceiver<TaskNotice>) {
    let weak = Arc::downgrade(engine);
    tokio::spawn(async move {
        let mut waiting = std::collections::VecDeque::new();
        loop {
            // A busy agent can change many times in one go: each workspace
            // is sent once, as it is now.
            if waiting.is_empty() {
                let Some(first) = rx.recv().await else {
                    return;
                };
                waiting.push_back(first);
            }
            while let Ok(next) = rx.try_recv() {
                if !waiting.contains(&next) {
                    waiting.push_back(next);
                }
            }
            let Some(notice) = waiting.pop_front() else {
                continue;
            };
            let Some(engine) = weak.upgrade() else {
                return;
            };
            let Some(stores) = engine.stores() else {
                continue;
            };
            match notice {
                TaskNotice::Workspace(id) => match stores.app.board_row(&id).await {
                    Ok(row) => engine.broadcast(&notification_line(
                        methods::WORKSPACE_CHANGED,
                        &sy_protocol::WorkspaceResult {
                            workspace: convert::workspace(&engine, &row),
                        },
                    )),
                    Err(err) => {
                        tracing::debug!(err = %sy_log::chain(&err), "workspace notice skipped")
                    }
                },
                TaskNotice::Project(id) => match stores.store.get_project(&id).await {
                    Ok(project) => engine.broadcast(&notification_line(
                        methods::PROJECT_CHANGED,
                        &sy_protocol::ProjectChanged {
                            project: convert::project(&project),
                        },
                    )),
                    Err(err) => {
                        tracing::debug!(err = %sy_log::chain(&err), "project notice skipped")
                    }
                },
            }
        }
    });
}
