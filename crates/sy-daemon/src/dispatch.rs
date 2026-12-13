//! Turns one request into one response.

use std::sync::Arc;
use std::time::Duration;

use base64::Engine as _;
use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::{Value, json};
use sy_adapter_api::{HookCall, PtySize};
use sy_core::agents::{Answer, HookError, RespondError, StopError, StoreWrites};
use sy_core::ids::ApprovalId;
use sy_core::model::{APPROVAL_MESSAGE_BYTES, ApprovalStatus};
use sy_core::ports::{ApprovalFilter, Keyset, ListQuery};
use sy_core::ports::{Store, StoreError};
use sy_core::run_logs::{LogReadError, read_run_log, replay_frame};
use sy_core::runs::{RunControl, RunError, RunId};
use sy_core::terminal::Frame;
use sy_protocol::{
    AgentDetectParams, AgentListResult, ApprovalListParams, ApprovalListResult,
    ApprovalRespondParams, ApprovalRespondResult, ApprovalVerdict, ClientKind, DiagnosticsSetting,
    DiagnosticsSnapshot, Empty, EngineInfo, EnvRefreshResult, ErrorCode, EventSinceParams,
    EventSinceResult, HelloParams, HelloResult, LogSetDetailedParams, LogSetDetailedResult,
    MAX_ENGINE_LINE_BYTES, MAX_INPUT_BYTES, MAX_LOG_READ_BYTES, MAX_SIGNAL_PAYLOAD_BYTES, Message,
    OpenFileLimit, PROTOCOL, RpcError, RunAttachParams, RunAttachResult, RunDetachParams,
    RunInputParams, RunLogReadParams, RunLogReadResult, RunResizeParams, RunScreenParams,
    RunScreenResult, RunStopParams, SignalHookParams, SignalHookResult, StorageRecoverParams,
    StorageRecoverResult, StorageStatus, envelope::ParseFailure, methods, response_line,
};
use tokio::sync::Semaphore;
use tokio::task::JoinHandle;
use tracing::Instrument;

use crate::ENGINE_VERSION;
use crate::engine::{ClientSink, ClientSinkHandle, Engine};
use crate::lifecycle::ExitReason;
use crate::outbox::Outbox;
use crate::storage::RecoverError;
use crate::wire;

/// Where a connection stands with `session.hello`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Session {
    NoHello,
    Compatible,
    Incompatible,
}

pub struct ConnectionCtx {
    pub id: u64,
    pub session: Session,
    /// Said hello as a `signal` client (`sy-signal`): only the stable
    /// methods and `signal.hook`, and no notifications. Sticky.
    pub signal: bool,
    /// Said hello as an `agent` client (`sy-mcp`, spec 0028): only the
    /// stable methods and `agentctl.*`, and no notifications. Sticky.
    pub agent: bool,
    pub sink: Arc<ClientSink>,
    /// Where responses answered later (`signal.hook`) are queued.
    pub outbox: Arc<Outbox>,
    /// The `signal.hook` call under way, answered by its own task.
    pub hook: Option<JoinHandle<()>>,
    /// Places for slow requests that run side by side.
    pub slots: Arc<Semaphore>,
}

impl ConnectionCtx {
    /// A `signal.hook` call is still waiting for its answer.
    pub fn hook_open(&self) -> bool {
        self.hook.as_ref().is_some_and(|h| !h.is_finished())
    }

    /// An answered call's task ends a moment after its answer went out, and
    /// the next call can be here by then.
    async fn settle_hook(&mut self) {
        if let Some(hook) = self.hook.as_mut().filter(|h| !h.is_finished()) {
            let _ = tokio::time::timeout(Duration::from_millis(50), hook).await;
        }
    }
}

/// Handle one line. Returns the response line, if the message wants one.
pub async fn line(engine: &Arc<Engine>, ctx: &mut ConnectionCtx, text: &str) -> Option<String> {
    match Message::parse(text) {
        Err(ParseFailure::Json(msg)) => Some(response_line(
            &Value::Null,
            &Err(RpcError::new(ErrorCode::ParseError, msg)),
        )),
        Err(ParseFailure::Shape { id, reason }) => Some(response_line(
            &id,
            &Err(RpcError::new(ErrorCode::InvalidRequest, reason)),
        )),
        Ok(Message::Request { id, method, params }) if method == methods::SIGNAL_HOOK => {
            ctx.settle_hook().await;
            let span = rpc_span(ctx.id, Some(&id), &method);
            let _entered = span.enter();
            signal_hook(engine, ctx, &id, params)
                .err()
                .map(|err| response_line(&id, &Err(err)))
        }
        Ok(Message::Request { id, method, params }) if SLOW.contains(&method.as_str()) => {
            let span = rpc_span(ctx.id, Some(&id), &method);
            let _entered = span.enter();
            answer_later(engine, ctx, &id, method, params)
                .err()
                .map(|err| response_line(&id, &Err(err)))
        }
        Ok(Message::Request { id, method, params }) => {
            let span = rpc_span(ctx.id, Some(&id), &method);
            let started = std::time::Instant::now();
            let result = request(engine, ctx, &method, params)
                .instrument(span.clone())
                .await;
            span.in_scope(|| {
                let duration_ms = u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX);
                tracing::debug!(duration_ms, ok = result.is_ok(), "handled");
            });
            Some(answer_line(&id, &result))
        }
        Ok(Message::Notification { method, .. }) => {
            rpc_span(ctx.id, None, &method).in_scope(|| {
                tracing::debug!("ignoring client notification");
            });
            None
        }
        Ok(Message::Response { .. }) => None,
    }
}

/// The answer to one request. One over the limit every client reads up to
/// becomes an error, so it fails alone instead of costing the client its
/// connection.
fn answer_line(id: &Value, result: &Result<Value, RpcError>) -> String {
    let line = response_line(id, result);
    if line.len() <= MAX_ENGINE_LINE_BYTES {
        return line;
    }
    tracing::error!(bytes = line.len(), "answer over the line limit");
    response_line(
        id,
        &Err(RpcError::new(
            ErrorCode::MessageTooLarge,
            format!(
                "the answer is {} bytes, over the {MAX_ENGINE_LINE_BYTES} byte limit",
                line.len()
            ),
        )),
    )
}

/// The `rpc` span every request runs in (spec 0005, AC-8). `request_id` is
/// absent for a notification.
fn rpc_span(connection_id: u64, request_id: Option<&Value>, method: &str) -> tracing::Span {
    match request_id {
        // `method` as a plain `&str`, so it prints quoted as AC-1 shows.
        Some(id) => tracing::info_span!("rpc", connection_id, request_id = %id, method),
        None => tracing::info_span!("rpc", connection_id, method),
    }
}

pub(crate) fn params<T: DeserializeOwned>(params: Value) -> Result<T, RpcError> {
    let params = if params.is_null() { json!({}) } else { params };
    serde_json::from_value(params)
        .map_err(|e| RpcError::new(ErrorCode::InvalidParams, e.to_string()))
}

pub(crate) fn ok<T: Serialize>(value: &T) -> Result<Value, RpcError> {
    serde_json::to_value(value).map_err(|e| RpcError::new(ErrorCode::InternalError, e.to_string()))
}

fn run_error(err: RunError, run: &RunId) -> RpcError {
    match err {
        RunError::NotFound | RunError::Exists => {
            RpcError::new(ErrorCode::RunNotFound, format!("no live run {run}"))
        }
        RunError::Busy => RpcError::new(
            ErrorCode::InputBusy,
            format!("run {run} is not taking input right now"),
        ),
    }
}

fn storage_unavailable() -> RpcError {
    RpcError::new(
        ErrorCode::StorageUnavailable,
        "storage is unavailable; see engine.info storage, and storage.recover",
    )
}

/// A store failure. Feature 8 gives the write side's variants their own codes.
pub fn store_error(err: &StoreError) -> RpcError {
    match err {
        StoreError::Unavailable => storage_unavailable(),
        other => RpcError::new(ErrorCode::InternalError, other.to_string()),
    }
}

/// The store, or `StorageUnavailable` in degraded storage mode.
pub fn store(engine: &Engine) -> Result<Arc<dyn Store>, RpcError> {
    engine.store().ok_or_else(storage_unavailable)
}

/// `storage.recover` (AC-4).
async fn storage_recover(engine: &Arc<Engine>, p: StorageRecoverParams) -> Result<Value, RpcError> {
    if !p.confirm {
        return Err(RpcError::new(
            ErrorCode::InvalidParams,
            "storage.recover sets your database aside; pass confirm: true",
        ));
    }
    let storage = engine
        .storage
        .recover(p.action)
        .await
        .map_err(|err| match err {
            RecoverError::NotNeeded => RpcError::new(
                ErrorCode::StorageRecoverNotNeeded,
                "storage is working; there is nothing to recover",
            ),
            RecoverError::BackupMissing => RpcError::new(
                ErrorCode::BackupMissing,
                "no backup passes its integrity check; nothing was changed",
            ),
            RecoverError::Io(message) => RpcError::new(ErrorCode::InternalError, message),
        })?;
    engine.broadcast_storage_status();
    ok(&StorageRecoverResult { storage })
}

fn log_unavailable(run: &RunId) -> RpcError {
    RpcError::new(
        ErrorCode::RunLogUnavailable,
        format!("the log of run {run} is no longer available"),
    )
}

/// `run.log_read`: a page of a run's saved output (AC-12).
async fn log_read(engine: &Arc<Engine>, p: RunLogReadParams) -> Result<Value, RpcError> {
    let run = core_run_id(&p.run_id)?;
    let row = store(engine)?
        .get_run(&run)
        .await
        .map_err(|err| match err {
            StoreError::NotFound => RpcError::new(ErrorCode::RunNotFound, format!("no run {run}")),
            other => store_error(&other),
        })?;
    let max = match p.max_bytes {
        None | Some(0) => MAX_LOG_READ_BYTES,
        Some(n) => usize::try_from(n).map_or(MAX_LOG_READ_BYTES, |n| n.min(MAX_LOG_READ_BYTES)),
    };
    let hub = Arc::clone(&engine.hub);
    let log = Arc::clone(&engine.run_log);
    let chunk = tokio::task::spawn_blocking(move || {
        read_run_log(log.as_ref(), &row, hub.log_len(&row.id), p.offset, max)
    })
    .await
    .map_err(|e| RpcError::new(ErrorCode::InternalError, e.to_string()))?
    .map_err(|err| match err {
        LogReadError::Unavailable => log_unavailable(&run),
        LogReadError::Io(e) => RpcError::new(ErrorCode::InternalError, e.to_string()),
    })?;
    ok(&RunLogReadResult {
        offset: chunk.offset,
        data_b64: base64::engine::general_purpose::STANDARD.encode(&chunk.data),
        eof: chunk.eof,
        log_bytes: chunk.log_bytes,
    })
}

/// `run.screen` (spec 0032, AC-9): what a run's terminal showed last. A run
/// whose engine ended before it did is drawn again from its log, once.
async fn run_screen(engine: &Arc<Engine>, p: RunScreenParams) -> Result<Value, RpcError> {
    let run = core_run_id(&p.run_id)?;
    let hub = Arc::clone(&engine.hub);
    let id = run.clone();
    let live = tokio::task::spawn_blocking(move || hub.frame(&id))
        .await
        .map_err(|e| RpcError::new(ErrorCode::InternalError, e.to_string()))?;
    let frame = match live {
        Some(frame) => frame,
        None => ended_frame(engine, &run).await?,
    };
    ok(&RunScreenResult {
        cols: frame.size.cols,
        rows: frame.size.rows,
        full_screen: frame.full_screen,
        data_b64: base64::engine::general_purpose::STANDARD.encode(&frame.data),
    })
}

async fn ended_frame(engine: &Arc<Engine>, run: &RunId) -> Result<Frame, RpcError> {
    let store = store(engine)?;
    let row = store.get_run(run).await.map_err(|err| match err {
        StoreError::NotFound => RpcError::new(ErrorCode::RunNotFound, format!("no run {run}")),
        other => store_error(&other),
    })?;
    let kept = store.run_frame(run).await.map_err(|e| store_error(&e))?;
    if let Some(frame) = kept.as_ref().filter(|f| !f.data.is_empty()) {
        return Ok(frame.clone());
    }
    let hub = Arc::clone(&engine.hub);
    let log = Arc::clone(&engine.run_log);
    let frame = tokio::task::spawn_blocking(move || {
        replay_frame(
            log.as_ref(),
            &row,
            hub.terminals().as_ref(),
            kept.map(|f| f.size),
        )
    })
    .await
    .map_err(|e| RpcError::new(ErrorCode::InternalError, e.to_string()))?
    .map_err(|err| match err {
        LogReadError::Unavailable => log_unavailable(run),
        LogReadError::Io(e) => RpcError::new(ErrorCode::InternalError, e.to_string()),
    })?;
    if let Err(err) = store.save_run_frame(run, frame.clone()).await {
        tracing::debug!(run_id = %run, err = %sy_log::chain(&err), "could not keep a run's last frame");
    }
    Ok(frame)
}

/// Keep a live run's terminal size, so it can be drawn again at that size if
/// this engine dies before the run ends.
fn remember_size(engine: &Arc<Engine>, run: RunId, size: PtySize) {
    let Some(store) = engine.store() else { return };
    tokio::spawn(async move {
        let frame = Frame {
            size,
            full_screen: false,
            data: Vec::new(),
        };
        if let Err(err) = store.save_run_frame(&run, frame).await {
            tracing::debug!(run_id = %run, err = %sy_log::chain(&err), "could not keep a run's terminal size");
        }
    });
}

/// `event.since`: journal events after a cursor (AC-11).
async fn event_since(engine: &Arc<Engine>, p: EventSinceParams) -> Result<Value, RpcError> {
    if p.cursor < 0 {
        return Err(RpcError::new(
            ErrorCode::InvalidParams,
            "cursor must be 0 or more",
        ));
    }
    let filter = wire::event_filter(&p)?;
    let page = store(engine)?
        .events_since(p.cursor, p.limit.unwrap_or(0), filter)
        .await
        .map_err(|e| store_error(&e))?;
    ok(&EventSinceResult {
        events: page.events.iter().map(wire::event).collect(),
        next_cursor: page.next_cursor,
        has_more: page.has_more,
    })
}

/// `approval.list` (AC-11).
async fn approval_list(engine: &Arc<Engine>, p: ApprovalListParams) -> Result<Value, RpcError> {
    let invalid = |m: &str| RpcError::new(ErrorCode::InvalidParams, m.to_owned());
    let after = p
        .after
        .map(|cursor| {
            ApprovalId::parse(&cursor.id.0)
                .map(|id| Keyset {
                    at: cursor.requested_at,
                    id: id.to_string(),
                })
                .map_err(|_| invalid("after.id is not an approval id"))
        })
        .transpose()?;
    // A run id that isn't one names no run, so nothing matches.
    let run_id = match p.run_id {
        Some(run) => Some(RunId::parse(&run.0).map_err(|_| invalid("run_id is not a run id"))?),
        None => None,
    };
    let filter = ApprovalFilter {
        status: p
            .status
            .map_or(ApprovalStatus::Pending, wire::core_approval_status),
        run_id,
    };
    let page = store(engine)?
        .list_approvals(
            filter,
            ListQuery {
                after,
                limit: p.limit.unwrap_or(0),
            },
        )
        .await
        .map_err(|e| store_error(&e))?;
    ok(&ApprovalListResult {
        next: page.items.last().map(|a| sy_protocol::ApprovalCursor {
            requested_at: a.requested_at,
            id: wire::approval_id(&a.id),
        }),
        has_more: page.next.is_some(),
        approvals: page.items.iter().map(wire::approval).collect(),
    })
}

/// `approval.respond` (AC-10): decided on the run's driver, first change wins.
async fn approval_respond(
    engine: &Arc<Engine>,
    p: ApprovalRespondParams,
) -> Result<Value, RpcError> {
    if p.message
        .as_ref()
        .is_some_and(|m| m.len() > APPROVAL_MESSAGE_BYTES)
    {
        return Err(RpcError::new(
            ErrorCode::InvalidParams,
            format!("message is over {APPROVAL_MESSAGE_BYTES} bytes"),
        ));
    }
    let not_found = || {
        RpcError::new(
            ErrorCode::ApprovalNotFound,
            format!("no approval {}", p.approval_id.0),
        )
    };
    let id = ApprovalId::parse(&p.approval_id.0).map_err(|_| not_found())?;
    let writes = StoreWrites(store(engine)?);
    let approval = engine
        .agents
        .respond(
            &writes,
            &id,
            Answer {
                approve: p.decision == ApprovalVerdict::Approve,
                always: p.always,
                answers: p.answers.clone(),
                message: p.message.clone(),
            },
        )
        .await
        .map_err(|err| match err {
            RespondError::NotFound => not_found(),
            RespondError::Invalid(why) => RpcError::new(ErrorCode::InvalidParams, why),
            RespondError::NotPending => RpcError::new(
                ErrorCode::ApprovalNotPending,
                format!(
                    "approval {} is no longer pending (answered, expired or cancelled)",
                    p.approval_id.0
                ),
            ),
            RespondError::Store(e) => store_error(&e),
        })?;
    ok(&ApprovalRespondResult {
        approval: wire::approval(&approval),
    })
}

/// Every global setting the snapshot carries, and the bytes each value keeps.
const SNAPSHOT_SETTINGS: usize = 500;
const SNAPSHOT_SETTING_BYTES: usize = 1024;

/// `diagnostics.snapshot` (spec 0005, AC-19): facts for a bundle, in every
/// storage state. No fresh detection: the agents are what `agent.list` returns.
async fn diagnostics_snapshot(engine: &Arc<Engine>) -> DiagnosticsSnapshot {
    let storage = engine.storage.info();
    let store = (storage.status == StorageStatus::Ok)
        .then(|| engine.store())
        .flatten();
    let (counts, settings) = match store {
        Some(store) => {
            let counts = match store.diagnostics_counts().await {
                Ok(c) => Some(wire::diagnostics_counts(&c)),
                Err(err) => {
                    tracing::warn!(err = %sy_log::chain(&err), "diagnostics counts failed");
                    None
                }
            };
            let settings = match store.list_settings(SNAPSHOT_SETTINGS).await {
                Ok(rows) => Some(
                    rows.into_iter()
                        .map(|(key, value)| DiagnosticsSetting {
                            key,
                            value: cut_setting(wire::json(&value)),
                        })
                        .collect(),
                ),
                Err(err) => {
                    tracing::warn!(err = %sy_log::chain(&err), "diagnostics settings failed");
                    None
                }
            };
            (counts, settings)
        }
        None => (None, None),
    };
    DiagnosticsSnapshot {
        engine_version: ENGINE_VERSION.into(),
        pid: engine.pid,
        protocol: PROTOCOL,
        started_at: engine.start.at_ms,
        uptime_ms: u64::try_from(engine.start.instant.elapsed().as_millis()).unwrap_or(u64::MAX),
        storage,
        login_env: engine.login.current().as_deref().map(wire::login_env),
        log_detailed: sy_log::detailed(),
        open_file_limit: engine.start.open_file_limit.map(|n| {
            if n == u64::MAX {
                OpenFileLimit::Unlimited(sy_protocol::Unlimited::Unlimited)
            } else {
                OpenFileLimit::Count(n)
            }
        }),
        agents: engine.detector.list().iter().map(wire::agent).collect(),
        counts,
        live_runs: u32::try_from(engine.hub.len()).unwrap_or(u32::MAX),
        settings,
    }
}

/// A setting value over 1024 bytes (as JSON text) becomes that text, cut and marked.
fn cut_setting(value: Value) -> Value {
    let text = value.to_string();
    if text.len() <= SNAPSHOT_SETTING_BYTES {
        return value;
    }
    Value::String(sy_log::truncate_marked(&text, SNAPSHOT_SETTING_BYTES).into_owned())
}

/// A wire run id as a typed id. Text that isn't a run id names no run.
fn core_run_id(id: &sy_protocol::RunId) -> Result<RunId, RpcError> {
    RunId::parse(&id.0)
        .map_err(|_| RpcError::new(ErrorCode::RunNotFound, format!("no run {}", id.0)))
}

fn hook_error(err: HookError) -> RpcError {
    match err {
        HookError::TokenUnknown => RpcError::new(
            ErrorCode::SignalTokenUnknown,
            "the signal token names no live run",
        ),
        HookError::RateLimited => RpcError::new(
            ErrorCode::SignalRateLimited,
            "too many hook calls for this run; its reports were dropped",
        ),
        HookError::Fallback(message) => RpcError::new(ErrorCode::InternalError, message),
    }
}

/// `signal.hook` (AC-7). Checked here, then answered by a task, so the
/// connection keeps reading while the call is open and notices at once when
/// the helper goes away (the server then aborts the task). `Ok` means the
/// answer comes later.
fn signal_hook(
    engine: &Arc<Engine>,
    ctx: &mut ConnectionCtx,
    id: &Value,
    raw: Value,
) -> Result<(), RpcError> {
    gate(engine, ctx, methods::SIGNAL_HOOK)?;
    if !ctx.signal {
        return Err(RpcError::new(
            ErrorCode::NotAllowedForClient,
            "signal.hook is only for signal connections (sy-signal)",
        ));
    }
    if ctx.hook_open() {
        return Err(RpcError::new(
            ErrorCode::InvalidRequest,
            "a signal connection carries one signal.hook at a time",
        ));
    }
    let p: SignalHookParams = params(raw)?;
    let stdin = base64::engine::general_purpose::STANDARD
        .decode(p.stdin_b64.as_bytes())
        .map_err(|e| RpcError::new(ErrorCode::InvalidParams, format!("stdin_b64: {e}")))?;
    let size = stdin.len() + p.args.iter().map(String::len).sum::<usize>();
    if size > MAX_SIGNAL_PAYLOAD_BYTES {
        return Err(RpcError::new(
            ErrorCode::SignalPayloadTooLarge,
            format!("a {size} byte hook payload is over the {MAX_SIGNAL_PAYLOAD_BYTES} byte limit"),
        ));
    }
    let agents = Arc::clone(&engine.agents);
    let outbox = Arc::clone(&ctx.outbox);
    let id = id.clone();
    ctx.hook = Some(tokio::spawn(
        async move {
            let call = HookCall {
                hook: p.hook,
                args: p.args,
                stdin,
            };
            let outcome = match agents.hook(&p.token, call).await {
                Ok(reply) => ok(&SignalHookResult {
                    stdout_b64: base64::engine::general_purpose::STANDARD.encode(&reply.stdout),
                    exit_code: reply.exit_code,
                }),
                Err(err) => Err(hook_error(err)),
            };
            outbox.push(answer_line(&id, &outcome));
        }
        .in_current_span(),
    ));
    Ok(())
}

/// Methods that run git, another program, an agent or the network, or read a
/// lot. Each is answered from its own task, so that this connection's next
/// requests, typing in a terminal and answering an agent above all, never
/// wait for a push. Their answers can come in any order; all other methods
/// are quick and keep theirs.
const SLOW: &[&str] = &[
    methods::AGENT_ADD,
    methods::AGENT_DETECT,
    methods::AGENT_MODELS,
    methods::AGENT_UPDATE,
    methods::DIAGNOSTICS_SNAPSHOT,
    methods::ENV_DELETE,
    methods::ENV_LIST,
    methods::ENV_REFRESH,
    methods::ENV_SET,
    methods::HANDOFF_APPS,
    methods::PR_CREATE,
    methods::PR_DRAFT,
    methods::PR_FIX_CHECK,
    methods::PR_GET,
    methods::PR_PUSH,
    methods::PR_REFRESH,
    methods::PROJECT_ADD,
    methods::PROJECT_BRANCHES,
    methods::PROJECT_INSPECT,
    methods::PROJECT_SCRIPTS,
    methods::REVIEW_SEND,
    methods::RUN_LOG_READ,
    methods::RUN_SCREEN,
    methods::SYSTEM_CHECK,
    methods::TASK_CREATE,
    methods::TASK_DELETE,
    methods::WORKSPACE_COMMIT,
    methods::WORKSPACE_DIFF,
    methods::WORKSPACE_DISCARD,
    methods::WORKSPACE_FILE_READ,
    methods::WORKSPACE_FILE_WRITE,
    methods::WORKSPACE_FOLLOW_UP,
    methods::WORKSPACE_HUNK,
    methods::WORKSPACE_MERGE,
    methods::WORKSPACE_OPEN,
    methods::WORKSPACE_PICK_WINNER,
    methods::WORKSPACE_RESTART,
    methods::WORKSPACE_RESUME,
    methods::WORKSPACE_RESUME_ALL,
    methods::WORKSPACE_RUN_SCRIPT,
    methods::WORKSPACE_SCRIPTS,
];

/// How many slow requests of one connection run at once.
pub const SLOW_AT_ONCE: usize = 16;

/// Answer a [`SLOW`] request from its own task. The engine stays up until it
/// is done, even when the client leaves.
fn answer_later(
    engine: &Arc<Engine>,
    ctx: &ConnectionCtx,
    id: &Value,
    method: String,
    raw: Value,
) -> Result<(), RpcError> {
    gate(engine, ctx, &method)?;
    let (engine, outbox) = (Arc::clone(engine), Arc::clone(&ctx.outbox));
    let (id, slots) = (id.clone(), Arc::clone(&ctx.slots));
    engine.lifecycle.client_connected();
    tokio::spawn(
        async move {
            // Only a closed semaphore gives none, and nobody closes it.
            let slot = slots.acquire_owned().await;
            let started = std::time::Instant::now();
            let work = Arc::clone(&engine);
            // In a task of its own: a panic must not cost the answer, or the
            // count below.
            let result =
                tokio::spawn(async move { answer(&work, &method, raw).await }.in_current_span())
                    .await
                    .unwrap_or_else(|err| {
                        Err(RpcError::new(ErrorCode::InternalError, err.to_string()))
                    });
            drop(slot);
            let duration_ms = u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX);
            tracing::debug!(duration_ms, ok = result.is_ok(), "handled");
            outbox.push(answer_line(&id, &result));
            engine.lifecycle.client_disconnected();
        }
        .in_current_span(),
    );
    Ok(())
}

/// The checks every request passes before its method runs: shutdown, hello,
/// the client kind, and degraded storage.
fn gate(engine: &Engine, ctx: &ConnectionCtx, method: &str) -> Result<(), RpcError> {
    if engine.lifecycle.is_exiting() && method != methods::ENGINE_INFO {
        return Err(RpcError::new(
            ErrorCode::EngineShuttingDown,
            "the engine is shutting down",
        ));
    }
    if !methods::is_stable(method) {
        match ctx.session {
            Session::Compatible => {}
            Session::NoHello => {
                return Err(RpcError::new(
                    ErrorCode::HelloRequired,
                    "call session.hello first",
                ));
            }
            Session::Incompatible => {
                return Err(RpcError::new(
                    ErrorCode::IncompatibleProtocol,
                    "protocol major differs; only stable methods work",
                ));
            }
        }
        // A signal connection relays hook calls and nothing else (AC-7).
        if ctx.signal && method != methods::SIGNAL_HOOK {
            return Err(RpcError::new(
                ErrorCode::NotAllowedForClient,
                format!("a signal connection may not call {method}"),
            ));
        }
        // An agent connection manages workspaces and nothing else (spec 0028).
        let agentctl = method.starts_with("agentctl.");
        if ctx.agent != agentctl {
            return Err(RpcError::new(
                ErrorCode::NotAllowedForClient,
                if ctx.agent {
                    format!("an agent connection may not call {method}")
                } else {
                    "agentctl methods are for agent connections (sy-mcp)".to_owned()
                },
            ));
        }
        // Degraded storage mode (AC-3): only the stable methods, the way out,
        // and the diagnostics methods, which work in every storage state (spec 0005, AC-19).
        let any_storage = [
            methods::STORAGE_RECOVER,
            methods::DIAGNOSTICS_SNAPSHOT,
            methods::LOG_SET_DETAILED,
        ];
        if !any_storage.contains(&method) && engine.storage.is_failed() {
            return Err(storage_unavailable());
        }
    }
    Ok(())
}

async fn request(
    engine: &Arc<Engine>,
    ctx: &mut ConnectionCtx,
    method: &str,
    raw: Value,
) -> Result<Value, RpcError> {
    gate(engine, ctx, method)?;
    match method {
        methods::SESSION_HELLO => {
            let hello: HelloParams = params(raw)?;
            let compatible = hello.protocol.is_compatible_with(PROTOCOL);
            ctx.session = if compatible {
                Session::Compatible
            } else {
                Session::Incompatible
            };
            ctx.signal |= hello.client == ClientKind::Signal;
            ctx.agent |= hello.client == ClientKind::Agent;
            // Signal and agent connections get no notifications.
            engine.set_hello(ctx.id, compatible && !ctx.signal && !ctx.agent);
            tracing::info!(
                connection_id = ctx.id,
                client = ?hello.client,
                client_version = %hello.client_version,
                protocol = ?hello.protocol,
                compatible,
                "hello"
            );
            ok(&HelloResult {
                engine_version: ENGINE_VERSION.into(),
                pid: engine.pid,
                protocol: PROTOCOL,
            })
        }
        methods::ENGINE_INFO => {
            let _: Empty = params(raw)?;
            ok(&EngineInfo {
                engine_version: ENGINE_VERSION.into(),
                pid: engine.pid,
                protocol: PROTOCOL,
                running_agents: u32::try_from(engine.hub.len()).unwrap_or(u32::MAX),
                needs_you: crate::api::workspaces::needs_you(engine).await,
                storage: Some(engine.storage.info()),
                login_env: engine.login.current().as_deref().map(wire::login_env),
                log_detailed: Some(sy_log::detailed()),
                sandbox: Some(sy_protocol::SandboxInfo {
                    available: engine.agents.has_sandbox(),
                    kind: engine.agents.sandbox_kind().map(str::to_owned),
                }),
            })
        }
        methods::LOG_SET_DETAILED => {
            let p: LogSetDetailedParams = params(raw)?;
            ok(&LogSetDetailedResult {
                detailed: sy_log::set_detailed(p.on),
            })
        }
        #[cfg(feature = "devtools")]
        methods::DEV_LOG => {
            let p: sy_protocol::DevLogParams = params(raw)?;
            match p.level {
                sy_protocol::DevLogLevel::Error => tracing::error!("{}", p.message),
                sy_protocol::DevLogLevel::Warn => tracing::warn!("{}", p.message),
                sy_protocol::DevLogLevel::Info => tracing::info!("{}", p.message),
            }
            ok(&Empty {})
        }
        methods::ENGINE_DRAIN => {
            let _: Empty = params(raw)?;
            engine.lifecycle.drain(engine.agents.watch_live());
            ok(&Empty {})
        }
        methods::ENGINE_SHUTDOWN => {
            let _: Empty = params(raw)?;
            tracing::info!(connection_id = ctx.id, "shutdown requested");
            engine.lifecycle.request_exit(ExitReason::Shutdown);
            ok(&Empty {})
        }
        methods::RUN_ATTACH => {
            let p: RunAttachParams = params(raw)?;
            let run = core_run_id(&p.run_id)?;
            let sink = Arc::new(ClientSinkHandle(Arc::clone(&ctx.sink)));
            let attached = engine
                .hub
                .attach(&run, ctx.id, sink)
                .map_err(|e| run_error(e, &run))?;
            ok(&RunAttachResult {
                replay_b64: base64::engine::general_purpose::STANDARD.encode(attached.redraw),
                end_offset: attached.end_offset,
                cols: Some(attached.size.cols),
                rows: Some(attached.size.rows),
            })
        }
        methods::RUN_DETACH => {
            let p: RunDetachParams = params(raw)?;
            engine.hub.detach(&core_run_id(&p.run_id)?, ctx.id);
            ok(&Empty {})
        }
        methods::RUN_INPUT => {
            let p: RunInputParams = params(raw)?;
            let run = core_run_id(&p.run_id)?;
            let data = base64::engine::general_purpose::STANDARD
                .decode(p.data_b64.as_bytes())
                .map_err(|e| RpcError::new(ErrorCode::InvalidParams, format!("data_b64: {e}")))?;
            if data.len() > MAX_INPUT_BYTES {
                return Err(RpcError::new(
                    ErrorCode::InputTooLarge,
                    format!(
                        "{} bytes is over the {MAX_INPUT_BYTES} byte limit; split it",
                        data.len()
                    ),
                ));
            }
            engine
                .hub
                .control(&run, RunControl::Input(data))
                .map_err(|e| run_error(e, &run))?;
            ok(&Empty {})
        }
        methods::RUN_RESIZE => {
            let p: RunResizeParams = params(raw)?;
            let run = core_run_id(&p.run_id)?;
            engine
                .hub
                .control(
                    &run,
                    RunControl::Resize {
                        cols: p.cols,
                        rows: p.rows,
                    },
                )
                .map_err(|e| run_error(e, &run))?;
            if p.cols > 0 && p.rows > 0 {
                let size = PtySize {
                    cols: p.cols,
                    rows: p.rows,
                };
                remember_size(engine, run, size);
            }
            ok(&Empty {})
        }
        methods::RUN_STOP => {
            let p: RunStopParams = params(raw)?;
            let run = core_run_id(&p.run_id)?;
            let writes = StoreWrites(store(engine)?);
            // A paused run continues first, so its graceful stop works (spec 0025).
            let pgid = writes.0.get_run(&run).await.ok().and_then(|r| r.pgid);
            crate::pause::release(&engine.agents, &run, pgid);
            engine
                .agents
                .stop(&writes, &run)
                .await
                .map_err(|err| match err {
                    StopError::NotFound => {
                        RpcError::new(ErrorCode::RunNotFound, format!("no run {run}"))
                    }
                    StopError::NotLive => {
                        RpcError::new(ErrorCode::RunNotLive, format!("run {run} already ended"))
                    }
                    StopError::Store(e) => store_error(&e),
                })?;
            ok(&Empty {})
        }
        methods::EVENT_SINCE => event_since(engine, params(raw)?).await,
        methods::AGENT_LIST => {
            let _: Empty = params(raw)?;
            ok(&AgentListResult {
                agents: engine.detector.list().iter().map(wire::agent).collect(),
            })
        }
        methods::APPROVAL_LIST => approval_list(engine, params(raw)?).await,
        methods::APPROVAL_RESPOND => approval_respond(engine, params(raw)?).await,
        methods::STORAGE_RECOVER => storage_recover(engine, params(raw)?).await,
        #[cfg(feature = "devtools")]
        methods::DEV_AGENT_RUN => {
            if engine.lifecycle.is_draining() {
                return Err(RpcError::new(
                    ErrorCode::EngineDraining,
                    "the engine is draining and takes no new runs",
                ));
            }
            ok(&crate::dev::agent_run(engine, params(raw)?).await?)
        }
        other => answer(engine, other, raw).await,
    }
}

/// The methods that need nothing from the connection, so they can be
/// answered from anywhere.
async fn answer(engine: &Arc<Engine>, method: &str, raw: Value) -> Result<Value, RpcError> {
    match method {
        methods::RUN_SCREEN => run_screen(engine, params(raw)?).await,
        methods::RUN_LOG_READ => log_read(engine, params(raw)?).await,
        methods::AGENT_MODELS => ok(&crate::api::agents::models(engine, params(raw)?).await?),
        methods::DIAGNOSTICS_SNAPSHOT => {
            let _: Empty = params(raw)?;
            ok(&diagnostics_snapshot(engine).await)
        }
        methods::AGENT_DETECT => {
            let p: AgentDetectParams = params(raw)?;
            if let Some(id) = &p.agent_id
                && engine.agents.adapters().get(id).is_none()
            {
                return Err(RpcError::new(
                    ErrorCode::AgentNotFound,
                    format!("no agent adapter {id}"),
                ));
            }
            engine.detector.detect().await;
            ok(&AgentListResult {
                agents: engine
                    .detector
                    .list()
                    .iter()
                    .filter(|a| p.agent_id.as_ref().is_none_or(|id| &a.id == id))
                    .map(wire::agent)
                    .collect(),
            })
        }
        methods::ENV_REFRESH => {
            let _: Empty = params(raw)?;
            let captured = engine.login.refresh().await;
            engine.detector.spawn();
            ok(&EnvRefreshResult {
                login_env: wire::login_env(&captured),
            })
        }
        other => crate::api::route(engine, other, raw).await,
    }
}

#[cfg(test)]
mod answer_tests {
    use super::*;

    #[test]
    fn an_answer_over_the_limit_should_become_an_error_with_the_same_id() {
        let big = json!("x".repeat(MAX_ENGINE_LINE_BYTES));
        let line = answer_line(&json!(7), &Ok(big));
        let msg: Value = serde_json::from_str(&line).unwrap();
        assert_eq!(msg["id"], json!(7));
        assert_eq!(
            msg["error"]["code"],
            json!(ErrorCode::MessageTooLarge.code())
        );
    }

    #[test]
    fn an_answer_within_the_limit_should_go_out_unchanged() {
        let line = answer_line(&json!(7), &Ok(json!({ "a": 1 })));
        assert_eq!(line, response_line(&json!(7), &Ok(json!({ "a": 1 }))));
    }
}
