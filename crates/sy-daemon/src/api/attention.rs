//! Attention (spec 0009): mark the workspace, tell clients, and unless
//! muted, ask the app host to post an OS notification.

use std::sync::Arc;

use sy_core::agents::ApprovalNotice;
use sy_core::ids::WorkspaceId;
use sy_core::model::{EventKind, JsonValue, RunKind, RunStatus};
use sy_core::tasks::Stores;
use sy_protocol::{AttentionReason, WorkspaceAttention, methods, notification_line};

use crate::engine::Engine;

/// React to a committed journal event (called by the broadcaster, in order).
pub fn observe_event(engine: &Arc<Engine>, kind: &EventKind) {
    let EventKind::RunStatusChanged {
        run_id,
        workspace_id,
        status,
        ..
    } = kind
    else {
        return;
    };
    let reason = match status {
        RunStatus::WaitingInput => AttentionReason::WaitingInput,
        RunStatus::Finished => AttentionReason::Finished,
        RunStatus::Failed => AttentionReason::Failed,
        _ => return,
    };
    let (engine, run_id, workspace_id) = (Arc::clone(engine), run_id.clone(), workspace_id.clone());
    tokio::spawn(async move {
        let Some(stores) = engine.stores() else {
            return;
        };
        match stores.store.get_run(&run_id).await {
            Ok(run) if run.kind == RunKind::Agent => {
                raise(&engine, &stores, &workspace_id, reason, None).await;
            }
            Ok(_) => {}
            Err(err) => tracing::debug!(err = %sy_log::chain(&err), "attention: run not readable"),
        }
    });
}

/// React to an approval notice (a request raises attention).
pub fn observe_approval(engine: &Arc<Engine>, notice: &ApprovalNotice) {
    let ApprovalNotice::Requested { approval, .. } = notice else {
        return;
    };
    let (engine, workspace_id, summary) = (
        Arc::clone(engine),
        approval.workspace_id.clone(),
        approval.summary.clone(),
    );
    tokio::spawn(async move {
        let Some(stores) = engine.stores() else {
            return;
        };
        raise(
            &engine,
            &stores,
            &workspace_id,
            AttentionReason::Approval,
            Some(summary),
        )
        .await;
    });
}

fn setting_on(value: Option<&JsonValue>) -> bool {
    !matches!(value, Some(JsonValue::Bool(false)))
}

fn reason_key(reason: AttentionReason) -> &'static str {
    match reason {
        AttentionReason::WaitingInput => "notifications.waiting_input",
        AttentionReason::Approval => "notifications.approval",
        AttentionReason::Finished => "notifications.finished",
        AttentionReason::Failed => "notifications.failed",
    }
}

async fn muted(
    stores: &Stores,
    project: &sy_core::ids::ProjectId,
    reason: AttentionReason,
) -> bool {
    let global =
        |key: &'static str| async move { stores.store.get_setting(key).await.ok().flatten() };
    if !setting_on(global("notifications.enabled").await.as_ref()) {
        return true;
    }
    if !setting_on(global(reason_key(reason)).await.as_ref()) {
        return true;
    }
    match stores.store.project_settings(project).await {
        Ok(settings) => matches!(
            settings.values.get("notifications.muted"),
            Some(JsonValue::Bool(true))
        ),
        Err(_) => false,
    }
}

async fn raise(
    engine: &Arc<Engine>,
    stores: &Stores,
    workspace_id: &WorkspaceId,
    reason: AttentionReason,
    detail: Option<String>,
) {
    let now = engine.tasks.now_ms();
    if let Err(err) = stores.app.set_attention(workspace_id, now).await {
        tracing::warn!(err = %sy_log::chain(&err), "could not mark attention");
        return;
    }
    engine.tasks.notify_workspace(workspace_id);
    let Ok((ws, task, project)) = engine.tasks.workspace(stores, workspace_id).await else {
        return;
    };
    if muted(stores, &project.id, reason).await {
        return;
    }
    engine.broadcast(&notification_line(
        methods::WORKSPACE_ATTENTION,
        &WorkspaceAttention {
            workspace_id: sy_protocol::WorkspaceId(ws.id.to_string()),
            project_id: sy_protocol::ProjectId(project.id.to_string()),
            title: task.title,
            project_name: project.name,
            agent_id: ws.agent_id,
            reason,
            detail,
        },
    ));
}
