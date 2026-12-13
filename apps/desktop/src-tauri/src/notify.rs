//! OS notifications for attention (spec 0009, AC-3, AC-4). The engine
//! decides what needs you; the host only turns `workspace.attention` into a
//! notification, and opens that workspace when you activate the app soon after.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use serde_json::Value;
use sy_protocol::{
    AttentionReason, HostNavigate, WorkspaceAttention, WorkspaceId, methods, notification_line,
};
use tauri::{AppHandle, State};
use tauri_plugin_notification::NotificationExt;

/// At most one notification per workspace and reason in this window.
const THROTTLE: Duration = Duration::from_secs(10);
/// Activating the app this soon after a notification opens its workspace.
const NAVIGATE_WINDOW: Duration = Duration::from_secs(60);

#[derive(Default)]
struct State_ {
    last: HashMap<(String, &'static str), Instant>,
    window_focused: bool,
    viewing: Option<String>,
    pending: Option<(String, Instant)>,
}

/// The host's notification state.
#[derive(Default)]
pub struct Notifier {
    state: Mutex<State_>,
}

fn lock(m: &Mutex<State_>) -> MutexGuard<'_, State_> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

fn heading(reason: AttentionReason) -> &'static str {
    match reason {
        AttentionReason::WaitingInput => "An agent needs you",
        AttentionReason::Approval => "An agent asks for permission",
        AttentionReason::Question => "An agent has a question",
        AttentionReason::TurnDone => "An agent is done, your turn",
        AttentionReason::AgentError => "An agent hit an error",
        AttentionReason::Finished => "An agent finished",
        AttentionReason::Failed => "An agent failed",
    }
}

impl Notifier {
    /// A new notifier, shared by the relay tap and the window events.
    pub fn new() -> Arc<Self> {
        Arc::new(Self::default())
    }

    /// Look at one engine notification line on its way to the UI.
    pub fn on_line(&self, app: &AppHandle, line: &str) {
        if !line.contains(methods::WORKSPACE_ATTENTION) {
            return;
        }
        let Ok(value) = serde_json::from_str::<Value>(line) else {
            return;
        };
        if value.get("method").and_then(Value::as_str) != Some(methods::WORKSPACE_ATTENTION) {
            return;
        }
        let Some(Ok(attention)) = value
            .get("params")
            .cloned()
            .map(serde_json::from_value::<WorkspaceAttention>)
        else {
            return;
        };
        let id = attention.workspace_id.0.clone();
        {
            let mut s = lock(&self.state);
            if s.window_focused && s.viewing.as_deref() == Some(id.as_str()) {
                return;
            }
            let now = Instant::now();
            let key = (id.clone(), heading(attention.reason));
            if s.last
                .get(&key)
                .is_some_and(|at| now.duration_since(*at) < THROTTLE)
            {
                return;
            }
            s.last.insert(key, now);
            s.last
                .retain(|_, at| now.duration_since(*at) < THROTTLE * 6);
            s.pending = Some((id, now));
        }
        let mut body = format!("{} · {}", attention.title, attention.project_name);
        if let Some(detail) = attention.detail.filter(|d| !d.is_empty()) {
            body = format!("{detail}\n{body}");
        }
        if let Err(err) = app
            .notification()
            .builder()
            .title(heading(attention.reason))
            .body(body)
            .show()
        {
            tracing::warn!(err = %sy_log::chain(&err), "could not post a notification");
        }
    }

    /// The window gained or lost focus.
    pub fn set_window_focused(&self, focused: bool) {
        lock(&self.state).window_focused = focused;
    }

    /// The workspace to open after an activation, if a notification was recent.
    pub fn take_navigation(&self) -> Option<String> {
        let mut s = lock(&self.state);
        match s.pending.take() {
            Some((id, at)) if at.elapsed() < NAVIGATE_WINDOW => Some(id),
            _ => None,
        }
    }

    /// The `host.navigate` line for a workspace.
    pub fn navigate_line(workspace_id: String) -> String {
        notification_line(
            methods::HOST_NAVIGATE,
            &HostNavigate {
                workspace_id: WorkspaceId(workspace_id),
            },
        )
        .trim_end()
        .to_owned()
    }
}

/// The UI tells the host which workspace it shows, so the host doesn't
/// notify about the one you are looking at.
#[tauri::command]
pub fn focus_workspace(notifier: State<'_, Arc<Notifier>>, workspace_id: Option<String>) {
    lock(&notifier.state).viewing = workspace_id;
}

/// Ask for notification permission once, at startup.
pub fn request_permission(app: &AppHandle) {
    use tauri::plugin::PermissionState;
    match app.notification().permission_state() {
        Ok(PermissionState::Prompt | PermissionState::PromptWithRationale) => {
            if let Err(err) = app.notification().request_permission() {
                tracing::warn!(err = %sy_log::chain(&err), "notification permission request failed");
            }
        }
        Ok(_) => {}
        Err(err) => tracing::debug!(err = %sy_log::chain(&err), "notification permission unknown"),
    }
}
