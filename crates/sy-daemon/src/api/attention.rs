//! Attention (spec 0009, spec 0032): when an agent needs you or is done, mark
//! its workspace, tell clients, and unless muted, ask the app host to post an
//! OS notification. When it works again, the mark goes.

use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;

use sy_core::agents::activity::{ActivityNotice, Phase};
use sy_core::ids::{RunId, WorkspaceId};
use sy_core::model::{EventKind, JsonValue, RunKind, RunStatus};
use sy_core::tasks::Stores;
use sy_protocol::{AttentionReason, WorkspaceAttention, methods, notification_line};
use tokio::sync::mpsc;
use tokio::time::Instant;

use crate::engine::Engine;

/// How long a phase must last before it is worth your attention: agents pass
/// through some in an instant, such as a turn that goes on by itself.
const HOLD: Duration = Duration::from_millis(500);

/// A phase that may become worth your attention.
struct Due {
    at: Instant,
    workspace: WorkspaceId,
    phase: Phase,
}

/// Follow what live runs do: every change reaches the board at once, and a
/// phase that lasts raises or clears attention. Handled in order, one at a time.
pub fn spawn(engine: &Arc<Engine>, mut notices: mpsc::UnboundedReceiver<ActivityNotice>) {
    let weak = Arc::downgrade(engine);
    tokio::spawn(async move {
        let mut due: HashMap<RunId, Due> = HashMap::new();
        loop {
            let next = due.values().map(|d| d.at).min();
            let held = async {
                match next {
                    Some(at) => tokio::time::sleep_until(at).await,
                    None => std::future::pending().await,
                }
            };
            tokio::select! {
                notice = notices.recv() => {
                    let (Some(notice), Some(engine)) = (notice, weak.upgrade()) else {
                        return;
                    };
                    follow(&engine, &mut due, notice).await;
                }
                () = held => {
                    let Some(engine) = weak.upgrade() else { return };
                    let now = Instant::now();
                    let ready: Vec<_> = due.extract_if(|_, d| d.at <= now).collect();
                    for (run, held) in ready {
                        settle(&engine, &run, &held).await;
                    }
                }
            }
        }
    });
}

async fn follow(engine: &Arc<Engine>, due: &mut HashMap<RunId, Due>, notice: ActivityNotice) {
    let ActivityNotice {
        run,
        workspace,
        from,
        activity,
    } = notice;
    engine.tasks.notify_workspace(&workspace);
    if from == activity.phase {
        return;
    }
    let Some(stores) = engine.stores() else {
        return;
    };
    // A dev server or setup script works too, but nobody waits for it.
    match stores.store.get_run(&run).await {
        Ok(row) if row.kind == RunKind::Agent => {}
        _ => return,
    }
    engine.changes.refresh(&workspace);
    if matches!(activity.phase, Phase::Starting | Phase::Working) {
        due.remove(&run);
        if let Err(err) = stores.app.clear_attention(&workspace).await {
            tracing::warn!(err = %sy_log::chain(&err), "could not clear attention");
        }
        engine.tasks.notify_workspace(&workspace);
    } else {
        let held = Due {
            at: Instant::now() + HOLD,
            workspace,
            phase: activity.phase,
        };
        due.insert(run, held);
    }
}

/// The phase lasted, so it is news. A run that ended meanwhile has its own.
async fn settle(engine: &Arc<Engine>, run: &RunId, due: &Due) {
    let now = engine.agents.activity(run);
    let Some(activity) = now.filter(|a| a.phase == due.phase) else {
        return;
    };
    let reason = match activity.phase {
        Phase::Starting | Phase::Working => return,
        Phase::Approval => AttentionReason::Approval,
        Phase::Question => AttentionReason::Question,
        Phase::Error => AttentionReason::AgentError,
        Phase::TurnDone => AttentionReason::TurnDone,
        Phase::Waiting => AttentionReason::WaitingInput,
    };
    let Some(stores) = engine.stores() else {
        return;
    };
    raise(engine, &stores, &due.workspace, reason, activity.detail).await;
}

/// React to a committed journal event (called by the broadcaster, in order):
/// an agent's end, and a new one's start.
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
        RunStatus::Finished => Some(AttentionReason::Finished),
        RunStatus::Failed => Some(AttentionReason::Failed),
        RunStatus::Starting | RunStatus::Stopped => None,
        _ => return,
    };
    let (engine, run_id, workspace_id) = (Arc::clone(engine), run_id.clone(), workspace_id.clone());
    tokio::spawn(async move {
        let Some(stores) = engine.stores() else {
            return;
        };
        match stores.store.get_run(&run_id).await {
            Ok(run) if run.kind == RunKind::Agent => {}
            Ok(_) => return,
            Err(err) => {
                tracing::debug!(err = %sy_log::chain(&err), "attention: run not readable");
                return;
            }
        }
        engine.changes.refresh(&workspace_id);
        match reason {
            Some(reason) => raise(&engine, &stores, &workspace_id, reason, None).await,
            // You stopped it, or a new run took over: nothing to look at.
            None => {
                let _ = stores.app.clear_attention(&workspace_id).await;
                engine.tasks.notify_workspace(&workspace_id);
            }
        }
    });
}

fn setting_on(value: Option<&JsonValue>) -> bool {
    !matches!(value, Some(JsonValue::Bool(false)))
}

/// The switch in Settings that covers a reason.
fn reason_key(reason: AttentionReason) -> &'static str {
    match reason {
        AttentionReason::WaitingInput | AttentionReason::Question => "notifications.waiting_input",
        AttentionReason::Approval => "notifications.approval",
        AttentionReason::Finished | AttentionReason::TurnDone => "notifications.finished",
        AttentionReason::Failed | AttentionReason::AgentError => "notifications.failed",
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
