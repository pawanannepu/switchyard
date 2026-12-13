//! The host's one engine connection: find or start the engine, say hello,
//! relay frames for the webview, and report the connection state.

use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use serde_json::json;
use sy_client::relay::{FrontendSlot, Relay, Tap};
use sy_client::{CallError, Connection, EnginePaths, HelloError};
use sy_protocol::{
    ClientKind, EngineInfo, ErrorCode, HostConnection, HostConnectionState, LogSetDetailedResult,
    methods,
};
use tauri::ipc::{Channel, InvokeResponseBody};
use tauri::{AppHandle, State};

use crate::{launcher, menu, tray};

/// How long to keep retrying after spawning the engine.
const START_TIMEOUT: Duration = Duration::from_secs(5);
/// A connection that drops sooner than this is retried only after
/// [`RECONNECT_WAIT`], so a fault that repeats can't spin.
const STEADY_CONNECTION: Duration = Duration::from_secs(10);
const RECONNECT_WAIT: Duration = Duration::from_secs(2);
/// How often the menu bar item refreshes its counts.
const STATUS_POLL: Duration = Duration::from_secs(3);
const STATUS_SETTLE: Duration = Duration::from_millis(250);
/// How long `diagnostics.snapshot` gets before the bundle goes without it (AC-12).
const SNAPSHOT_TIMEOUT: Duration = Duration::from_secs(3);

struct LinkState {
    relay: Option<Relay>,
    status: HostConnection,
}

pub struct EngineLink {
    paths: EnginePaths,
    /// Sees engine notifications as they pass (OS notifications, spec 0009).
    tap: Mutex<Option<Tap>>,
    slot: Arc<FrontendSlot>,
    state: Mutex<LinkState>,
    connecting: AtomicBool,
    running_agents: AtomicU32,
    needs_you: AtomicU32,
    /// A workspace changed, so the counts may have.
    changed: tokio::sync::Notify,
}

impl EngineLink {
    pub fn new(paths: EnginePaths) -> Self {
        let status = HostConnection {
            state: HostConnectionState::Connecting,
            hello: None,
            message: None,
            logs_dir: Some(paths.logs_dir.display().to_string()),
        };
        Self {
            paths,
            tap: Mutex::new(None),
            slot: FrontendSlot::new(),
            state: Mutex::new(LinkState {
                relay: None,
                status,
            }),
            connecting: AtomicBool::new(false),
            running_agents: AtomicU32::new(0),
            needs_you: AtomicU32::new(0),
            changed: tokio::sync::Notify::new(),
        }
    }

    /// Watch every engine notification the relay forwards.
    pub fn set_tap(&self, tap: Tap) {
        *self.tap.lock().unwrap_or_else(PoisonError::into_inner) = Some(tap);
    }

    /// Send a host notification frame to the UI.
    pub fn send_to_ui(&self, line: String) {
        self.slot.send(line);
    }

    fn lock(&self) -> MutexGuard<'_, LinkState> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn relay(&self) -> Option<Relay> {
        self.lock().relay.clone()
    }

    pub fn status(&self) -> HostConnection {
        self.lock().status.clone()
    }

    pub fn paths(&self) -> &EnginePaths {
        &self.paths
    }

    /// The engine's `diagnostics.snapshot`, or why the bundle goes without
    /// it (spec 0005, AC-12).
    pub async fn diagnostics_snapshot(&self) -> Result<serde_json::Value, String> {
        let status = self.status();
        match status.state {
            HostConnectionState::Stopped | HostConnectionState::Failed => {
                return Err("not running".into());
            }
            HostConnectionState::Connecting => return Err("reconnecting".into()),
            HostConnectionState::Incompatible => {
                return Err("error: the running engine speaks another protocol".into());
            }
            HostConnectionState::Connected => {}
        }
        let Some(relay) = self.relay() else {
            return Err("not running".into());
        };
        let params = json!({});
        let call = relay
            .connection()
            .call::<_, serde_json::Value>(methods::DIAGNOSTICS_SNAPSHOT, &params);
        match tokio::time::timeout(SNAPSHOT_TIMEOUT, call).await {
            Err(_) => Err("timed out after 3 s".into()),
            Ok(Ok(snapshot)) => Ok(snapshot),
            Ok(Err(CallError::Rpc(e))) if e.code == ErrorCode::MethodNotFound.code() => {
                Err("engine too old for diagnostics".into())
            }
            Ok(Err(CallError::Rpc(e))) => Err(format!("error: {}", e.message)),
            Ok(Err(other)) => Err(format!("error: {other}")),
        }
    }

    /// Set Detailed logging in the engine, when connected. Returns the
    /// engine's answer, or `None` while it's down (spec 0005, AC-4).
    pub async fn set_engine_detailed(&self, on: bool) -> Option<bool> {
        let relay = self.relay()?;
        relay
            .connection()
            .call::<_, LogSetDetailedResult>(methods::LOG_SET_DETAILED, &json!({ "on": on }))
            .await
            .ok()
            .map(|r| r.detailed)
    }

    /// `engine.info.log_detailed`, when connected.
    async fn engine_detailed(&self) -> Option<bool> {
        let relay = self.relay()?;
        relay
            .connection()
            .call::<_, EngineInfo>(methods::ENGINE_INFO, &json!({}))
            .await
            .ok()?
            .log_detailed
    }

    /// Look at one engine notification line on its way to the UI: a changed
    /// workspace refreshes the menu bar's counts.
    pub fn on_line(&self, line: &str) {
        if line.contains(methods::WORKSPACE_CHANGED) || line.contains(methods::WORKSPACE_ATTENTION)
        {
            self.changed.notify_one();
        }
    }

    fn counts(&self) -> tray::Counts {
        tray::Counts {
            running: self.running_agents(),
            needs_you: self.needs_you.load(Ordering::Relaxed),
        }
    }

    pub fn running_agents(&self) -> u32 {
        self.running_agents.load(Ordering::Relaxed)
    }

    /// Ask the engine for the current count (falls back to the last one seen).
    /// Also follows the engine's Detailed logging, so a change another
    /// client made shows in the Help menu.
    pub async fn refresh_running_agents(&self, app: &AppHandle) -> u32 {
        if let Some(relay) = self.relay()
            && let Ok(info) = relay
                .connection()
                .call::<_, EngineInfo>(methods::ENGINE_INFO, &json!({}))
                .await
        {
            self.running_agents
                .store(info.running_agents, Ordering::Relaxed);
            self.needs_you
                .store(info.needs_you.unwrap_or(0), Ordering::Relaxed);
            if let Some(on) = info.log_detailed {
                follow_detailed(app, on);
            }
        }
        self.running_agents()
    }

    fn set_status(&self, app: &AppHandle, state: HostConnectionState, message: Option<String>) {
        let status = {
            let mut s = self.lock();
            s.status = HostConnection {
                state,
                hello: s
                    .relay
                    .as_ref()
                    .map(|r| r.hello().clone())
                    .or_else(|| s.status.hello.clone()),
                message,
                logs_dir: Some(self.paths.logs_dir.display().to_string()),
            };
            if state != HostConnectionState::Connected && state != HostConnectionState::Incompatible
            {
                s.status.hello = None;
            }
            s.status.clone()
        };
        tracing::info!(state = ?status.state, reason = status.message.as_deref(), "engine connection");
        self.slot.send_connection(&status);
        tray::show_status(app, &status, self.counts());
    }

    /// Connect to the engine, starting it if nothing answers. Ignored while an attempt is running.
    pub fn connect(self: &Arc<Self>, app: AppHandle) {
        if self.connecting.swap(true, Ordering::AcqRel) {
            return;
        }
        let this = Arc::clone(self);
        tauri::async_runtime::spawn(async move {
            this.connect_or_launch(&app).await;
            this.connecting.store(false, Ordering::Release);
        });
    }

    async fn connect_or_launch(self: &Arc<Self>, app: &AppHandle) {
        self.set_status(app, HostConnectionState::Connecting, None);
        let mut spawned = false;
        let started = Instant::now();
        let mut delay = Duration::from_millis(50);
        loop {
            match self.try_hello().await {
                Ok(()) => {
                    self.on_connected(app);
                    return;
                }
                Err(HelloError::Incompatible { engine }) => {
                    let message = format!(
                        "The running engine speaks protocol {}.{}; this app needs {}.{}.",
                        engine.protocol.major,
                        engine.protocol.minor,
                        sy_protocol::PROTOCOL.major,
                        sy_protocol::PROTOCOL.minor
                    );
                    self.lock().status.hello = Some(engine);
                    self.set_status(app, HostConnectionState::Incompatible, Some(message));
                    return;
                }
                Err(err) => {
                    if !spawned {
                        spawned = true;
                        if let Err(spawn_err) = launcher::spawn(&self.paths) {
                            self.set_status(
                                app,
                                HostConnectionState::Failed,
                                Some(format!("Could not start the engine: {spawn_err}")),
                            );
                            return;
                        }
                    } else if started.elapsed() >= START_TIMEOUT {
                        self.set_status(
                            app,
                            HostConnectionState::Failed,
                            Some(format!("The engine didn't start: {err}")),
                        );
                        return;
                    }
                    tokio::time::sleep(delay).await;
                    delay = (delay * 2).min(Duration::from_millis(500));
                }
            }
        }
    }

    async fn try_hello(&self) -> Result<(), HelloError> {
        let (conn, notifications) = Connection::connect(&self.paths.socket)
            .await
            .map_err(|_| HelloError::Call(sy_client::CallError::Closed))?;
        let hello = conn
            .hello(ClientKind::Desktop, env!("CARGO_PKG_VERSION"))
            .await?;
        let tap = self
            .tap
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone();
        let relay = Relay::start_with_tap(conn, hello, notifications, Arc::clone(&self.slot), tap);
        self.lock().relay = Some(relay);
        Ok(())
    }

    fn on_connected(self: &Arc<Self>, app: &AppHandle) {
        let Some(relay) = self.relay() else { return };
        self.set_status(app, HostConnectionState::Connected, None);
        crate::update::on_healthy(self);

        // A new engine: take its Detailed logging (always off at its start).
        let (this, app1) = (Arc::clone(self), app.clone());
        tauri::async_runtime::spawn(async move {
            if let Some(on) = this.engine_detailed().await {
                follow_detailed(&app1, on);
            }
        });

        let conn = relay.connection().clone();
        let (this, app2, watched) = (Arc::clone(self), app.clone(), conn.clone());
        let since = Instant::now();
        tauri::async_runtime::spawn(async move {
            watched.closed().await;
            let still_current = this
                .relay()
                .is_some_and(|r| r.hello().pid == relay.hello().pid);
            if still_current {
                this.lock().relay = None;
                this.reconnect(&app2, since.elapsed()).await;
            }
        });

        let (this, app3) = (Arc::clone(self), app.clone());
        tauri::async_runtime::spawn(async move {
            let mut tick = tokio::time::interval(STATUS_POLL);
            loop {
                tokio::select! {
                    _ = tick.tick() => {}
                    // Changes come in bursts; one look covers them.
                    () = this.changed.notified() => tokio::time::sleep(STATUS_SETTLE).await,
                }
                // This connection's own loop: a reconnect starts its own.
                if conn.is_closed() {
                    break;
                }
                this.refresh_running_agents(&app3).await;
                tray::show_status(&app3, &this.status(), this.counts());
            }
        });
    }

    /// The connection dropped after `lasted`. An engine that still answers
    /// keeps its agents, so connect to it again; only one that doesn't has
    /// stopped. Never starts an engine: after a crash that's your choice.
    async fn reconnect(self: &Arc<Self>, app: &AppHandle, lasted: Duration) {
        if self.connecting.swap(true, Ordering::AcqRel) {
            return;
        }
        tracing::warn!("lost the engine connection");
        self.set_status(app, HostConnectionState::Connecting, None);
        if lasted < STEADY_CONNECTION {
            tokio::time::sleep(RECONNECT_WAIT).await;
        }
        let answered = tokio::time::timeout(START_TIMEOUT, self.try_hello()).await;
        if matches!(answered, Ok(Ok(()))) {
            self.on_connected(app);
        } else {
            self.running_agents.store(0, Ordering::Relaxed);
            self.needs_you.store(0, Ordering::Relaxed);
            self.set_status(
                app,
                HostConnectionState::Stopped,
                Some("The engine stopped.".into()),
            );
        }
        self.connecting.store(false, Ordering::Release);
    }
}

/// Match the host's filter and the Help menu checkmark to the engine's.
fn follow_detailed(app: &AppHandle, on: bool) {
    if sy_log::detailed() != on {
        sy_log::set_detailed(on);
    }
    menu::show_detailed(app, sy_log::detailed());
}

/// The webview subscribes once per page load; a reload replaces the old channel.
#[tauri::command]
pub async fn engine_subscribe(
    link: State<'_, Arc<EngineLink>>,
    on_message: Channel,
) -> Result<(), String> {
    link.slot.attach(Arc::new(move |frame: String| {
        let _ = on_message.send(InvokeResponseBody::Json(frame));
    }));
    link.slot.send_connection(&link.status());
    Ok(())
}

/// One JSON-RPC frame from the webview. The answer comes back on the channel.
#[tauri::command]
pub async fn engine_send(link: State<'_, Arc<EngineLink>>, frame: String) -> Result<(), String> {
    let generation = link.slot.generation();
    match link.relay() {
        Some(relay) => relay.handle_frame(generation, &frame),
        None => link.slot.reject(
            generation,
            &frame,
            ErrorCode::EngineUnavailable,
            "The engine is not connected.",
        ),
    }
    Ok(())
}

/// Start (or reconnect to) the engine after it stopped or failed to start.
#[tauri::command]
pub async fn engine_restart(
    app: AppHandle,
    link: State<'_, Arc<EngineLink>>,
) -> Result<(), String> {
    if link.relay().is_none() {
        link.inner().connect(app);
    }
    Ok(())
}
