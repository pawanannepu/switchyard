//! Agent runs (spec 0003): the use case that drives the adapter contract.
//!
//! [`AgentRuns::start`] creates a run and launches it in AC-4's order:
//! `create_run` (`queued`), the hub entry, `starting`, the signal token, the
//! launch dir, the adapter's `launch`, the plan's files, the program check,
//! the spawn in a new PTY, then `set_run_process`. Any failure after
//! `starting` ends the run `failed` with `spawn_failed`, its reason written
//! through the hub as the log's first line.
//!
//! Each launched run then has one driver task (see `driver`) that owns its
//! [`RunDecoder`](sy_adapter_api::RunDecoder), so every decoder call for a run
//! happens on one task, in order. It takes two lanes: a droppable copy of the
//! output (bounded, so the hub and the log never wait on the decoder) and a
//! lossless control lane (first output, hook calls, stop, exit). Threads
//! around it do the blocking work: one reads the PTY into the hub, one writes
//! input to it, and one waits for the process.
//!
//! Hook calls arrive through [`AgentRuns::hook`]: the run's signal token
//! names its driver's control lane, the driver asks the decoder, applies its
//! reports (status, journal events, the session ref) and answers. A token is
//! valid only while its run is live; the driver revokes it as the run's end
//! starts (AC-17).
//!
//! Approvals change only on the driver too (AC-10): a held hook, a decision
//! from [`AgentRuns::respond`], a closed hook, a stop and the run's end all
//! reach it on the control lane, so the first change wins and a held hook's
//! one reply always matches its row.

pub mod activity;
mod approvals;
pub mod detect;
mod driver;
mod fault;
pub mod launch;
mod limit;
pub mod ports;
mod scanner;
pub mod supervise;
mod sweep;
mod usage;

#[cfg(test)]
mod tests;

use std::collections::{BTreeMap, HashMap, HashSet};
use std::io::Read;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use sy_adapter_api::{
    AgentAdapter, HookCall, HookReply, LaunchRequest, PtySize, RunDecoder, SignalEndpoint,
    one_line, serde_json,
};
use tokio::sync::{mpsc, oneshot, watch};
use tracing::Instrument;

use crate::adapters::AdapterRegistry;
use crate::ids::{ApprovalId, ProjectId, RunId, WorkspaceId};
use crate::model::{
    Actor, AdapterEvent, Approval, ApprovalDecision, ApprovalStatus, EndReason, JsonValue,
    NewApproval, NewRun, Run, RunEnd, RunKind, RunStatus, RunTransition, Workspace,
};
use crate::ports::{Clock, Committed, RunProcess, Store, StoreError, TrackedProcess};
use crate::runs::{RunControl, RunError, RunHub, RunWriter};
use crate::terminal::Frame;
use activity::{Activity, ActivityNotice};
pub use approvals::{Answer, ApprovalNotice, RespondError, new_approval};
use driver::{Control, Driver, StopCause};
pub use fault::current_run_id;
use fault::{RunKit, set_thread_run, with_run_id};
use launch::{AllowedProgram, agent_env, allowed_program, valid_rel_path};
pub use limit::{SIGNAL_BURST, SIGNAL_RATE_PER_SEC};
use ports::{
    ChildProcess, GroupSignal, LoginEnv, ProcessTable, Pty, PtyChild, PtyIo, RuntimeDir,
    SessionRecords, SpawnRequest, TokenSource,
};
use supervise::{
    LIMIT_KEYS, LimitOverride, Limits, OutputMeter, ProcKey, SettingScope, Tracker, resolve_limits,
};

/// The PTY reader's largest read.
pub const READ_CHUNK: usize = 16 * 1024;
/// Most characters of a line about why a run ended.
const MAX_END_DETAIL: usize = 240;

/// What a run left behind in the hub.
#[derive(Default)]
struct LastSeen {
    log_bytes: u64,
    frame: Option<Frame>,
    /// The last line it printed, unless a full screen program drew it.
    last_line: Option<String>,
}
/// Chunks the decoder's output lane holds before chunks are dropped for it.
pub const DECODER_LANE: usize = 256;
/// The longest grace an adapter's stop plan may ask for.
pub const MAX_STOP_GRACE: Duration = Duration::from_millis(10_000);
/// The pause between two key presses the engine types.
const KEY_PAUSE: Duration = Duration::from_millis(150);
/// Input writes queued for the PTY writer thread.
const WRITER_QUEUE: usize = 64;
/// At most one "dropped decoder chunks" warning per run in this window.
const DROP_WARN_EVERY: Duration = Duration::from_secs(60);

/// The writes agent runs make. A narrow view of [`Store`] so the run logic
/// is tested without a database; [`StoreWrites`] is the real one.
#[async_trait::async_trait]
pub trait RunWrites: Send + Sync {
    /// `Store::create_run`.
    async fn create_run(&self, actor: Actor, new: NewRun) -> Result<Run, StoreError>;
    /// `Store::get_run`.
    async fn get_run(&self, run: &RunId) -> Result<Run, StoreError>;
    /// `Store::transition_run`.
    async fn transition_run(
        &self,
        actor: Actor,
        run: &RunId,
        change: RunTransition,
    ) -> Result<Run, StoreError>;
    /// `Store::set_run_process`.
    async fn set_run_process(&self, run: &RunId, process: RunProcess) -> Result<Run, StoreError>;
    /// `Store::set_agent_session_ref`.
    async fn set_agent_session_ref(&self, run: &RunId, session_ref: &str)
    -> Result<(), StoreError>;
    /// `Store::append_event`.
    async fn append_event(
        &self,
        actor: Actor,
        actor_ref: Option<String>,
        run: &RunId,
        event: AdapterEvent,
    ) -> Result<(), StoreError>;
    /// `Store::create_approval`.
    async fn create_approval(
        &self,
        actor: Actor,
        actor_ref: Option<String>,
        new: NewApproval,
    ) -> Result<Committed<Approval>, StoreError>;
    /// `Store::decide_approval`.
    async fn decide_approval(
        &self,
        actor: Actor,
        approval: &ApprovalId,
        decision: ApprovalDecision,
    ) -> Result<Committed<Approval>, StoreError>;
    /// `Store::get_approval`.
    async fn get_approval(&self, approval: &ApprovalId) -> Result<Approval, StoreError>;
    /// `Store::cancel_pending_approvals`.
    async fn cancel_pending_approvals(
        &self,
        actor: Actor,
        run: &RunId,
        message: Option<String>,
    ) -> Result<Committed<Vec<Approval>>, StoreError>;
    /// `Store::save_run_frame`.
    async fn save_run_frame(&self, run: &RunId, frame: Frame) -> Result<(), StoreError>;
    /// `Store::track_processes`.
    async fn track_processes(
        &self,
        run: &RunId,
        rows: &[TrackedProcess],
        main: bool,
    ) -> Result<(), StoreError>;
    /// `Store::untrack_processes`.
    async fn untrack_processes(&self, run: &RunId, keys: &[ProcKey]) -> Result<(), StoreError>;
    /// `Store::project_settings`, its values only.
    async fn project_settings(
        &self,
        project: &ProjectId,
    ) -> Result<BTreeMap<String, JsonValue>, StoreError>;
    /// `Store::get_setting`.
    async fn get_setting(&self, key: &str) -> Result<Option<JsonValue>, StoreError>;
}

/// [`RunWrites`] through the real [`Store`] (whose committed events the
/// engine broadcasts as `run.status`).
pub struct StoreWrites(pub Arc<dyn Store>);

#[async_trait::async_trait]
impl RunWrites for StoreWrites {
    async fn create_run(&self, actor: Actor, new: NewRun) -> Result<Run, StoreError> {
        Ok(self.0.create_run(actor, new).await?.value)
    }
    async fn get_run(&self, run: &RunId) -> Result<Run, StoreError> {
        self.0.get_run(run).await
    }
    async fn transition_run(
        &self,
        actor: Actor,
        run: &RunId,
        change: RunTransition,
    ) -> Result<Run, StoreError> {
        Ok(self.0.transition_run(actor, run, change).await?.value)
    }
    async fn set_run_process(&self, run: &RunId, process: RunProcess) -> Result<Run, StoreError> {
        self.0.set_run_process(run, process).await
    }
    async fn set_agent_session_ref(
        &self,
        run: &RunId,
        session_ref: &str,
    ) -> Result<(), StoreError> {
        self.0
            .set_agent_session_ref(run, session_ref)
            .await
            .map(|_| ())
    }
    async fn append_event(
        &self,
        actor: Actor,
        actor_ref: Option<String>,
        run: &RunId,
        event: AdapterEvent,
    ) -> Result<(), StoreError> {
        self.0
            .append_event(actor, actor_ref, run, event)
            .await
            .map(|_| ())
    }
    async fn create_approval(
        &self,
        actor: Actor,
        actor_ref: Option<String>,
        new: NewApproval,
    ) -> Result<Committed<Approval>, StoreError> {
        self.0.create_approval(actor, actor_ref, new).await
    }
    async fn decide_approval(
        &self,
        actor: Actor,
        approval: &ApprovalId,
        decision: ApprovalDecision,
    ) -> Result<Committed<Approval>, StoreError> {
        self.0.decide_approval(actor, approval, decision).await
    }
    async fn get_approval(&self, approval: &ApprovalId) -> Result<Approval, StoreError> {
        self.0.get_approval(approval).await
    }
    async fn cancel_pending_approvals(
        &self,
        actor: Actor,
        run: &RunId,
        message: Option<String>,
    ) -> Result<Committed<Vec<Approval>>, StoreError> {
        self.0.cancel_pending_approvals(actor, run, message).await
    }
    async fn save_run_frame(&self, run: &RunId, frame: Frame) -> Result<(), StoreError> {
        self.0.save_run_frame(run, frame).await
    }
    async fn track_processes(
        &self,
        run: &RunId,
        rows: &[TrackedProcess],
        main: bool,
    ) -> Result<(), StoreError> {
        self.0.track_processes(run, rows, main).await
    }
    async fn untrack_processes(&self, run: &RunId, keys: &[ProcKey]) -> Result<(), StoreError> {
        self.0.untrack_processes(run, keys).await
    }
    async fn project_settings(
        &self,
        project: &ProjectId,
    ) -> Result<BTreeMap<String, JsonValue>, StoreError> {
        Ok(self.0.project_settings(project).await?.values)
    }
    async fn get_setting(&self, key: &str) -> Result<Option<JsonValue>, StoreError> {
        self.0.get_setting(key).await
    }
}

/// How the stop sequence and the run end are timed (spec 0003, AC-6 and AC-12).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Timings {
    /// After SIGHUP, how long before SIGKILL.
    pub hangup_wait: Duration,
    /// After SIGKILL, how long to wait for the exit before ending anyway.
    pub kill_wait: Duration,
    /// After the exit, how long to keep reading the PTY for its last output.
    pub drain: Duration,
    /// The longest graceful step during engine shutdown.
    pub shutdown_grace: Duration,
    /// How often `on_tick` runs.
    pub tick: Duration,
    /// How often the process tree scanner runs (spec 0004, AC-7).
    pub scan_every: Duration,
    /// After the sweep's SIGTERM, how long leftovers get to go (AC-8).
    pub sweep_term_wait: Duration,
    /// After the sweep's SIGKILL, how long to wait for confirmation.
    pub sweep_kill_wait: Duration,
    /// How often the sweep checks whether leftovers are gone.
    pub sweep_poll: Duration,
}

impl Default for Timings {
    fn default() -> Self {
        Self {
            hangup_wait: Duration::from_secs(5),
            kill_wait: Duration::from_secs(1),
            drain: Duration::from_secs(1),
            shutdown_grace: Duration::from_millis(3000),
            tick: Duration::from_millis(250),
            scan_every: Duration::from_secs(2),
            sweep_term_wait: Duration::from_secs(3),
            sweep_kill_wait: Duration::from_millis(500),
            sweep_poll: Duration::from_millis(100),
        }
    }
}

/// What [`AgentRuns`] is built from.
pub struct AgentRunsDeps {
    /// Every adapter.
    pub adapters: AdapterRegistry,
    /// Where output goes.
    pub hub: Arc<RunHub>,
    /// Spawns agents.
    pub pty: Arc<dyn Pty>,
    /// Process facts and per process signals (spec 0004).
    pub processes: Arc<dyn ProcessTable>,
    /// The launch dirs.
    pub runtime: Arc<dyn RuntimeDir>,
    /// The login environment.
    pub login: Arc<dyn LoginEnv>,
    /// Mints signal tokens.
    pub tokens: Arc<dyn TokenSource>,
    /// The time source.
    pub clock: Arc<dyn Clock>,
    /// The `sy-signal` helper's absolute path.
    pub signal_helper: String,
    /// The engine socket's path.
    pub socket: String,
    /// Stop and end timings.
    pub timings: Timings,
    /// Where approval changes go, for the engine to send to its clients.
    pub approvals: mpsc::UnboundedSender<ApprovalNotice>,
    /// Where activity changes go (spec 0032).
    pub activity: mpsc::UnboundedSender<ActivityNotice>,
    /// The process sandbox, where the OS has one (feature 11).
    pub sandbox: Option<Arc<dyn Sandbox>>,
    /// Reads the records agents keep of their sessions (spec 0023).
    pub records: Arc<dyn SessionRecords>,
    /// Where usage reports go (spec 0023).
    pub usage: Option<mpsc::UnboundedSender<(RunId, sy_adapter_api::UsageReport)>>,
}

/// One run to launch.
#[derive(Clone)]
pub struct StartRun {
    /// Its workspace: agent id, options and worktree come from here.
    pub workspace: Workspace,
    /// The prompt.
    pub prompt: String,
    /// The terminal size.
    pub size: PtySize,
    /// The highest limit source (`dev.agent_run.limits`); empty otherwise.
    pub limits: LimitOverride,
    /// Follow up text, stored as `run.input` (spec 0007, AC-12).
    pub input: Option<String>,
    /// The run this one resumes and the agent session to resume (spec 0007, AC-12; feature 23).
    pub resume: Option<(RunId, String)>,
    /// The agent options for this run; `workspace.agent_options` when `None`
    /// (the engine adds project defaults such as the permission mode).
    pub options: Option<serde_json::Value>,
    /// Variables set on top of the login environment, before the plan's own
    /// (project variables and secrets, feature 14).
    pub extra_env: Vec<(String, String)>,
    /// Confine the process (feature 11): the sandbox wraps the spawn.
    pub sandbox: Option<SandboxPolicy>,
    /// What the run is: an agent (default), a setup script or a run script.
    pub kind: RunKind,
    /// The adapter to launch through instead of the workspace's agent (the
    /// built in script adapter, spec 0012).
    pub adapter: Option<Arc<dyn sy_adapter_api::AgentAdapter>>,
    /// Launch this already `queued` run instead of creating one (spec 0022).
    pub queued: Option<RunId>,
}

impl std::fmt::Debug for StartRun {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("StartRun")
            .field("workspace", &self.workspace.id)
            .field("kind", &self.kind)
            .finish_non_exhaustive()
    }
}

impl StartRun {
    /// A plain launch of the workspace's agent with this prompt.
    pub fn new(workspace: Workspace, prompt: String, size: PtySize) -> Self {
        Self {
            workspace,
            prompt,
            size,
            limits: LimitOverride::default(),
            input: None,
            resume: None,
            options: None,
            extra_env: Vec::new(),
            sandbox: None,
            kind: RunKind::Agent,
            adapter: None,
            queued: None,
        }
    }
}

pub use ports::{Sandbox, SandboxPolicy};

/// Why [`AgentRuns::start`] made no run (a run that fails to launch is a
/// `failed` run, not an error).
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum StartError {
    /// No adapter has the workspace's agent id.
    #[error("no agent adapter {0}")]
    UnknownAgent(String),
    /// The store refused to create or start the run.
    #[error(transparent)]
    Store(#[from] StoreError),
    /// The run hub refused the run.
    #[error(transparent)]
    Hub(#[from] RunError),
}

/// Why [`AgentRuns::stop`] did nothing.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum StopError {
    /// No run has that id.
    #[error("run not found")]
    NotFound,
    /// The run already ended.
    #[error("run is not live")]
    NotLive,
    /// The store failed.
    #[error(transparent)]
    Store(StoreError),
}

/// Why [`AgentRuns::message`] sent nothing.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum MessageError {
    /// No live run has that id.
    #[error("the agent isn't running")]
    NotLive,
    /// It still starts, or is ending.
    #[error("the agent isn't ready yet; try again in a moment")]
    NotReady,
    /// It asks you something, and typing would answer that.
    #[error("the agent is waiting for your answer; answer it first")]
    Asking,
}

/// Why a hook call got no decoder reply. `sy-signal` answers each of these
/// with the fallback in its own arguments (the agent's own prompt).
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum HookError {
    /// The token names no live run (unknown, or revoked when the run ended).
    #[error("the signal token names no live run")]
    TokenUnknown,
    /// The run's hook calls are over their rate; this call's reports were dropped.
    #[error("too many hook calls; this one was dropped")]
    RateLimited,
    /// No reply from the decoder can be given (no approval row could be
    /// created, or its key is already pending).
    #[error("{0}")]
    Fallback(String),
}

/// Ends a hook call. If the caller stops waiting first (the helper's
/// connection closed), dropping it tells the driver (AC-10: `expired`).
struct OpenCall {
    control: mpsc::UnboundedSender<Control>,
    call: u64,
    open: bool,
}

impl Drop for OpenCall {
    fn drop(&mut self) {
        if self.open {
            let _ = self.control.send(Control::HookClosed { call: self.call });
        }
    }
}

struct LiveRun {
    control: mpsc::UnboundedSender<Control>,
    workspace: WorkspaceId,
    activity: Activity,
}

/// A launched run's process tracking, from its spawn until its sweep ends.
#[derive(Clone)]
struct Tracking {
    tracker: Arc<Mutex<Tracker>>,
    store: Arc<dyn RunWrites>,
}

/// An engine wide "at most once a minute" warning gate.
#[derive(Default)]
struct WarnEvery(Mutex<Option<Instant>>);

impl WarnEvery {
    const EVERY: Duration = Duration::from_secs(60);

    fn ready(&self) -> bool {
        let mut at = lock(&self.0);
        if at.is_none_or(|t| t.elapsed() >= Self::EVERY) {
            *at = Some(Instant::now());
            true
        } else {
            false
        }
    }
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Every agent run this engine launched and still drives.
pub struct AgentRuns {
    adapters: AdapterRegistry,
    hub: Arc<RunHub>,
    pty: Arc<dyn Pty>,
    processes: Arc<dyn ProcessTable>,
    runtime: Arc<dyn RuntimeDir>,
    login: Arc<dyn LoginEnv>,
    tokens: Arc<dyn TokenSource>,
    clock: Arc<dyn Clock>,
    signal_helper: String,
    socket: String,
    timings: Timings,
    approvals: mpsc::UnboundedSender<ApprovalNotice>,
    activity: mpsc::UnboundedSender<ActivityNotice>,
    /// Confines agent processes when a run asks for it (feature 11).
    sandbox: Option<Arc<dyn Sandbox>>,
    records: Arc<dyn SessionRecords>,
    /// Where usage reports go, for the engine to store (spec 0023).
    usage: Option<mpsc::UnboundedSender<(RunId, sy_adapter_api::UsageReport)>>,
    /// Numbers each hook call, so a closed one can be named.
    next_call: AtomicU64,
    live: Mutex<HashMap<RunId, LiveRun>>,
    /// Signal token to its driver's control lane, while the run is live.
    signals: Mutex<HashMap<String, mpsc::UnboundedSender<Control>>>,
    /// Signal token to its run, while the run is live (agent control, spec 0028).
    token_runs: Mutex<HashMap<String, RunId>>,
    /// Runs still between their start and the end of their end sequence.
    drivers: watch::Sender<usize>,
    /// Invalid limit settings already warned about, once per (key, scope, value).
    bad_settings: Mutex<HashSet<(&'static str, SettingScope, String)>>,
    /// Every launched run's tracking, until its sweep ends.
    tracking: Mutex<HashMap<RunId, Tracking>>,
    /// Failed `run_process` writes, warned at most once a minute.
    write_warn: WarnEvery,
    /// Failed scans, warned at most once a minute.
    scan_warn: WarnEvery,
}

/// What a successful launch hands the driver.
struct Launched {
    child: PtyChild,
    decoder: Box<dyn RunDecoder>,
    /// Counts what the run uses.
    counter: usage::Counter,
    initial_input: Option<Vec<u8>>,
    /// Right after the spawn: where the supervision clocks start.
    spawned: Instant,
    /// The run's process tracking, its main process already recorded.
    tracker: Tracker,
}

impl AgentRuns {
    /// The agent runs use case.
    pub fn new(deps: AgentRunsDeps) -> Arc<Self> {
        Arc::new(Self {
            adapters: deps.adapters,
            hub: deps.hub,
            pty: deps.pty,
            processes: deps.processes,
            runtime: deps.runtime,
            login: deps.login,
            tokens: deps.tokens,
            clock: deps.clock,
            signal_helper: deps.signal_helper,
            socket: deps.socket,
            timings: deps.timings,
            approvals: deps.approvals,
            activity: deps.activity,
            sandbox: deps.sandbox,
            records: deps.records,
            usage: deps.usage,
            next_call: AtomicU64::new(1),
            live: Mutex::new(HashMap::new()),
            signals: Mutex::new(HashMap::new()),
            token_runs: Mutex::new(HashMap::new()),
            drivers: watch::Sender::new(0),
            bad_settings: Mutex::new(HashSet::new()),
            tracking: Mutex::new(HashMap::new()),
            write_warn: WarnEvery::default(),
            scan_warn: WarnEvery::default(),
        })
    }

    /// Whether this engine can confine agent processes (feature 11).
    pub fn has_sandbox(&self) -> bool {
        self.sandbox.is_some()
    }

    /// The live run a signal token belongs to (agent control, spec 0028).
    pub fn run_for_token(&self, token: &str) -> Option<RunId> {
        lock(&self.token_runs).get(token).cloned()
    }

    /// Hand a run's usage report to the engine (spec 0023).
    pub fn report_usage(&self, run: &RunId, usage: sy_adapter_api::UsageReport) {
        if let Some(tx) = &self.usage {
            let _ = tx.send((run.clone(), usage));
        }
    }

    /// The sandbox mechanism's name, when there is one.
    pub fn sandbox_kind(&self) -> Option<&'static str> {
        self.sandbox.as_ref().map(|s| s.kind())
    }

    /// The run hub (output, input and control of live runs).
    pub fn hub(&self) -> &Arc<RunHub> {
        &self.hub
    }

    /// Every registered adapter.
    pub fn adapters(&self) -> &AdapterRegistry {
        &self.adapters
    }

    /// How many runs are between their start and the end of their leftover
    /// sweep (spec 0004: a sweeping run still counts as live).
    pub fn live_count(&self) -> usize {
        *self.drivers.borrow()
    }

    /// Watch [`AgentRuns::live_count`]: drain and idle exit wait on it, so the
    /// engine never exits before a run's end is recorded and announced.
    pub fn watch_live(&self) -> watch::Receiver<usize> {
        self.drivers.subscribe()
    }

    /// True when the run has a live signal token.
    pub fn token_is_live(&self, token: &str) -> bool {
        lock(&self.signals).contains_key(token)
    }

    /// One hook call from `sy-signal` (AC-7). The run's driver asks its
    /// decoder, applies the reports, charges the rate limit for a reply given
    /// at once, and answers. The payload size was checked by the caller.
    /// Dropping the returned future (the helper's connection closed) tells
    /// the driver nobody waits for the answer any more.
    pub async fn hook(&self, token: &str, call: HookCall) -> Result<HookReply, HookError> {
        let started = Instant::now();
        let (hook, size) = (call.hook.clone(), call.stdin.len());
        let control = lock(&self.signals).get(token).cloned();
        let answer = match control {
            None => Err(HookError::TokenUnknown),
            Some(control) => {
                let (reply, answer) = oneshot::channel();
                let id = self.next_call.fetch_add(1, Ordering::Relaxed);
                if control.send(Control::Hook { id, call, reply }).is_err() {
                    Err(HookError::TokenUnknown)
                } else {
                    let mut open = OpenCall {
                        control,
                        call: id,
                        open: true,
                    };
                    // A dropped reply means the run's end started first.
                    let answer = answer.await.unwrap_or(Err(HookError::TokenUnknown));
                    open.open = false;
                    answer
                }
            }
        };
        tracing::debug!(
            hook,
            size,
            outcome = match &answer {
                Ok(_) => "reply",
                Err(HookError::TokenUnknown) => "token_unknown",
                Err(HookError::RateLimited) => "rate_limited",
                Err(HookError::Fallback(_)) => "fallback",
            },
            latency_us = u64::try_from(started.elapsed().as_micros()).unwrap_or(u64::MAX),
            "hook call"
        );
        answer
    }

    /// `approval.respond` (AC-10): hand the decision to the run's driver,
    /// the only place approvals change, and wait for its answer. Returns the
    /// decided approval even if the agent can no longer take the reply.
    pub async fn respond(
        &self,
        store: &dyn RunWrites,
        approval: &ApprovalId,
        decision: Answer,
    ) -> Result<Approval, RespondError> {
        let row = store
            .get_approval(approval)
            .await
            .map_err(|err| match err {
                StoreError::NotFound => RespondError::NotFound,
                other => RespondError::Store(other),
            })?;
        if row.status != ApprovalStatus::Pending {
            return Err(RespondError::NotPending);
        }
        if let Some(why) = decision.refused(&row) {
            return Err(RespondError::Invalid(why));
        }
        // No driver: the run's end is under way, and it cancels the row.
        let control = lock(&self.live)
            .get(&row.run_id)
            .map(|r| r.control.clone())
            .ok_or(RespondError::NotPending)?;
        let (answer, answered) = oneshot::channel();
        control
            .send(Control::Decide {
                approval: approval.clone(),
                decision,
                answer,
            })
            .map_err(|_| RespondError::NotPending)?;
        answered.await.unwrap_or(Err(RespondError::NotPending))
    }

    /// What a live run is doing. `None` once it ended.
    pub fn activity(&self, run: &RunId) -> Option<Activity> {
        lock(&self.live).get(run).map(|r| r.activity.clone())
    }

    /// The workspaces whose agents are working right now.
    pub fn working(&self) -> Vec<WorkspaceId> {
        lock(&self.live)
            .values()
            .filter(|r| r.activity.phase == activity::Phase::Working && !r.activity.paused)
            .map(|r| r.workspace.clone())
            .collect()
    }

    /// Change a live run's activity, and tell everyone if it did change.
    fn set_activity(&self, run: &RunId, change: impl FnOnce(&mut Activity)) {
        let notice = {
            let mut live = lock(&self.live);
            let Some(run_state) = live.get_mut(run) else {
                return;
            };
            let before = run_state.activity.clone();
            change(&mut run_state.activity);
            if run_state.activity == before {
                return;
            }
            ActivityNotice {
                run: run.clone(),
                workspace: run_state.workspace.clone(),
                from: before.phase,
                activity: run_state.activity.clone(),
            }
        };
        let _ = self.activity.send(notice);
    }

    /// You paused or continued a live run's processes.
    pub fn set_paused(&self, run: &RunId, paused: bool) {
        self.set_activity(run, |a| a.paused = paused);
    }

    /// Type the keys that interrupt a live run's turn. False when no live
    /// run has that id.
    pub fn interrupt(&self, run: &RunId) -> bool {
        lock(&self.live)
            .get(run)
            .is_some_and(|r| r.control.send(Control::Interrupt).is_ok())
    }

    /// Send a live run's agent a message, as its user would type it.
    pub async fn message(&self, run: &RunId, text: String) -> Result<(), MessageError> {
        let (answer, sent) = oneshot::channel();
        lock(&self.live)
            .get(run)
            .and_then(|r| r.control.send(Control::Message { text, answer }).ok())
            .ok_or(MessageError::NotLive)?;
        sent.await.unwrap_or(Err(MessageError::NotLive))
    }

    /// Send an approval change to the engine's clients.
    fn announce(&self, notice: ApprovalNotice) {
        let _ = self.approvals.send(notice);
    }

    /// Create one run in `req.workspace` and launch it (AC-4). Returns the
    /// run id once it is running or has failed to launch.
    pub async fn start(
        self: &Arc<Self>,
        store: Arc<dyn RunWrites>,
        req: StartRun,
    ) -> Result<RunId, StartError> {
        let adapter = match &req.adapter {
            Some(adapter) => Arc::clone(adapter),
            None => self
                .adapters
                .get(&req.workspace.agent_id)
                .ok_or_else(|| StartError::UnknownAgent(req.workspace.agent_id.clone()))?,
        };
        let id = match &req.queued {
            // A queued run's row already exists (the queue, spec 0022).
            Some(id) => id.clone(),
            None => {
                let id = RunId::new();
                store
                    .create_run(
                        Actor::User,
                        NewRun {
                            id: id.clone(),
                            workspace_id: req.workspace.id.clone(),
                            kind: req.kind,
                            input: req.input.clone(),
                            resumes_run_id: req.resume.as_ref().map(|(run, _)| run.clone()),
                        },
                    )
                    .await?;
                id
            }
        };
        let (writer, hub_control) = self.hub.create_run(id.clone(), req.size)?;
        if let Err(err) = store
            .transition_run(Actor::Engine, &id, RunTransition::to(RunStatus::Starting))
            .await
        {
            self.remove_from_hub(&id).await;
            return Err(err.into());
        }
        let token = self.tokens.mint();
        let (control_tx, control_rx) = mpsc::unbounded_channel();
        lock(&self.live).insert(
            id.clone(),
            LiveRun {
                control: control_tx.clone(),
                workspace: req.workspace.id.clone(),
                activity: Activity::starting(self.clock.now_ms()),
            },
        );
        lock(&self.signals).insert(token.clone(), control_tx.clone());
        lock(&self.token_runs).insert(token.clone(), id.clone());
        self.drivers.send_modify(|n| *n += 1);

        let span = tracing::info_span!("run", run_id = %id, agent_id = %adapter.id());
        let limits = self
            .resolve_limits(store.as_ref(), &req)
            .instrument(span.clone())
            .await;
        match self
            .launch(&adapter, &req, &id, &token, store.as_ref())
            .instrument(span.clone())
            .await
        {
            Ok(mut launched) => {
                let tracker = std::mem::replace(&mut launched.tracker, Tracker::new(0, None, ""));
                lock(&self.tracking).insert(
                    id.clone(),
                    Tracking {
                        tracker: Arc::new(Mutex::new(tracker)),
                        store: Arc::clone(&store),
                    },
                );
                if let Err(reason) = self.drive(
                    store.clone(),
                    &id,
                    req.workspace.id.to_string(),
                    token.clone(),
                    launched,
                    limits,
                    writer,
                    hub_control,
                    control_tx,
                    control_rx,
                    span.clone(),
                ) {
                    self.fail_start(store.as_ref(), &id, &token, None, &reason)
                        .instrument(span)
                        .await;
                }
            }
            Err(reason) => {
                self.fail_start(store.as_ref(), &id, &token, Some(&writer), &reason)
                    .instrument(span)
                    .await;
            }
        }
        Ok(id)
    }

    /// The run's limits (spec 0004, AC-2), read once before `launch`. A
    /// failed read skips that source; it never fails the launch.
    async fn resolve_limits(&self, store: &dyn RunWrites, req: &StartRun) -> Limits {
        let project = match store.project_settings(&req.workspace.project_id).await {
            Ok(values) => Some(values),
            Err(err) => {
                self.warn_setting_once("*", SettingScope::Project, &err.to_string(), || {
                    tracing::warn!(err = %sy_log::chain(&err), "could not read the project's limit settings; skipped them");
                });
                None
            }
        };
        let mut global = BTreeMap::new();
        for key in LIMIT_KEYS {
            match store.get_setting(key).await {
                Ok(Some(value)) => {
                    global.insert(key.to_owned(), value);
                }
                Ok(None) => {}
                Err(err) => {
                    self.warn_setting_once(key, SettingScope::Global, &err.to_string(), || {
                        tracing::warn!(key, err = %sy_log::chain(&err), "could not read a global limit setting; skipped it");
                    });
                }
            }
        }
        let (limits, bad) = resolve_limits(&req.limits, project.as_ref(), &global);
        for b in bad {
            self.warn_setting_once(b.key, b.scope, &b.value, || {
                tracing::warn!(
                    key = b.key,
                    scope = b.scope.as_str(),
                    value = %b.value,
                    "ignored an invalid limit setting (want an integer from 0 to 2^53)"
                );
            });
        }
        limits
    }

    /// Run `warn` the first time this (key, scope, value) is seen.
    fn warn_setting_once(
        &self,
        key: &'static str,
        scope: SettingScope,
        value: &str,
        warn: impl FnOnce(),
    ) {
        if lock(&self.bad_settings).insert((key, scope, value.to_owned())) {
            warn();
        }
    }

    /// Everything from the launch dir to the spawn. The `Err` text is the
    /// reason line for the run's log, never arguments or environment values.
    async fn launch(
        &self,
        adapter: &Arc<dyn AgentAdapter>,
        req: &StartRun,
        id: &RunId,
        token: &str,
        store: &dyn RunWrites,
    ) -> Result<Launched, String> {
        let runtime = Arc::clone(&self.runtime);
        let run = id.clone();
        let launch_dir = blocking(move || runtime.create(&run))
            .await
            .map_err(|e| format!("could not create the launch dir: {e}"))?;
        let options: serde_json::Value = match &req.options {
            Some(options) => options.clone(),
            None => serde_json::from_str(&req.workspace.agent_options)
                .map_err(|e| format!("agent options are not valid JSON: {e}"))?,
        };
        let login = self.login.snapshot().await;
        let launch = adapter
            .launch(&LaunchRequest {
                run_id: id.to_string(),
                prompt: req.prompt.clone(),
                cwd: req.workspace.worktree_path.clone(),
                options,
                resume: req.resume.as_ref().map(|(_, session)| session.clone()),
                launch_dir,
                signal: SignalEndpoint {
                    helper: self.signal_helper.clone(),
                    socket: self.socket.clone(),
                    token: token.to_owned(),
                },
                size: req.size,
            })
            .map_err(|e| e.to_string())?;
        let plan = launch.plan;

        for file in &plan.files {
            if !valid_rel_path(&file.rel_path) {
                tracing::warn!("refused a launch file outside the launch dir");
                return Err(format!(
                    "launch file {:?} is outside the launch dir",
                    file.rel_path
                ));
            }
            let runtime = Arc::clone(&self.runtime);
            let (run, rel, contents) = (id.clone(), file.rel_path.clone(), file.contents.clone());
            blocking(move || runtime.write_file(&run, &rel, &contents))
                .await
                .map_err(|e| format!("could not write launch file {:?}: {e}", file.rel_path))?;
        }

        let program = match allowed_program(&adapter.programs(), &plan.program) {
            None => {
                tracing::warn!("refused a program the adapter did not list");
                return Err(format!(
                    "{:?} is not one of this adapter's programs",
                    plan.program
                ));
            }
            Some(AllowedProgram::Absolute(path)) => path,
            Some(AllowedProgram::Bare(name)) => {
                let resolver = Arc::clone(&self.login);
                let (env, bare) = (Arc::clone(&login), name.clone());
                blocking(move || Ok(resolver.resolve(&env, &bare)))
                    .await
                    .ok()
                    .flatten()
                    .ok_or_else(|| format!("{name:?} was not found on the login PATH"))?
            }
        };
        let mut base_env = login.exposed();
        base_env.extend(req.extra_env.iter().cloned());
        let env = agent_env(&base_env, &plan, &self.socket, token);
        let pty = Arc::clone(&self.pty);
        tracing::info!(
            program = program.rsplit('/').next().unwrap_or_default(),
            args = plan.args.len(),
            "launching"
        );
        let spawn_name = program.rsplit('/').next().unwrap_or_default().to_owned();
        let spawn = SpawnRequest {
            program,
            args: plan.args.clone(),
            cwd: req.workspace.worktree_path.clone(),
            env,
            size: req.size,
        };
        let spawn = match (&req.sandbox, &self.sandbox) {
            (Some(policy), Some(sandbox)) => sandbox.wrap(spawn, policy),
            _ => spawn,
        };
        let since = self.clock.now_ms();
        let child = blocking(move || pty.spawn(spawn).map_err(|e| std::io::Error::other(e.0)))
            .await
            .map_err(|e| format!("could not start the agent: {e}"))?;
        let spawned = Instant::now();
        let tracker = self
            .record_main(store, id, (child.pid, child.pgid), &spawn_name)
            .await;
        Ok(Launched {
            child,
            decoder: launch.decoder,
            counter: usage::Counter::new(Arc::clone(adapter), Arc::clone(&self.records), since),
            initial_input: plan.initial_input,
            spawned,
            tracker,
        })
    }

    /// Right after the spawn (spec 0004, AC-1): read the main process's
    /// start time, record `pid`, `pgid` and `pid_started_at`, and insert the
    /// main `run_process` row (queued when storage is degraded). With no
    /// start time, `pid_started_at` stays NULL with no row.
    async fn record_main(
        &self,
        store: &dyn RunWrites,
        id: &RunId,
        (pid, pgid): (i64, i64),
        name: &str,
    ) -> Tracker {
        let table = Arc::clone(&self.processes);
        let started = blocking(move || Ok(table.started_at(pid)))
            .await
            .ok()
            .flatten()
            .map(|s| s.started_at_ms);
        if started.is_none() {
            tracing::warn!("could not read the agent's start time; its pid is recorded without it");
        }
        let process = RunProcess {
            pid,
            pgid,
            pid_started_at: started,
        };
        if let Err(err) = store.set_run_process(id, process).await {
            tracing::warn!(err = %sy_log::chain(&err), "could not record the run's process");
        }
        if let Some(started_at) = started {
            let row = TrackedProcess {
                pid,
                started_at,
                name: name.to_owned(),
                first_seen_at: self.clock.now_ms(),
            };
            if let Err(err) = store.track_processes(id, &[row], true).await {
                tracing::warn!(err = %sy_log::chain(&err), "could not record the run's main process");
            }
        }
        Tracker::new(pid, started, name)
    }

    /// The run's tracking, while it is launched and not yet swept.
    fn tracking(&self, id: &RunId) -> Option<Tracking> {
        lock(&self.tracking).get(id).cloned()
    }

    /// Start the threads and the driver task for a launched run.
    #[expect(clippy::too_many_arguments, reason = "one call site, the start path")]
    fn drive(
        self: &Arc<Self>,
        store: Arc<dyn RunWrites>,
        id: &RunId,
        workspace: String,
        token: String,
        launched: Launched,
        limits: Limits,
        writer: RunWriter,
        hub_control: mpsc::Receiver<RunControl>,
        control_tx: mpsc::UnboundedSender<Control>,
        control_rx: mpsc::UnboundedReceiver<Control>,
        span: tracing::Span,
    ) -> Result<(), String> {
        let Launched {
            child,
            decoder,
            counter,
            initial_input,
            spawned,
            tracker: _,
        } = launched;
        let PtyChild {
            reader,
            io,
            process,
            ..
        } = child;
        let (output_tx, output_rx) = mpsc::channel(DECODER_LANE);
        let (done_tx, done_rx) = oneshot::channel();
        let (write_tx, write_rx) = mpsc::channel(WRITER_QUEUE);
        let (input_tx, input_rx) = mpsc::unbounded_channel();
        let cut = Arc::new(AtomicBool::new(false));
        let meter = Arc::new(OutputMeter::new(spawned));
        let kit = Arc::new(RunKit {
            token: token.clone(),
            process: Arc::clone(&process),
            cut: Arc::clone(&cut),
            reader_finished: Arc::new(AtomicBool::new(false)),
            exited: Arc::new(AtomicBool::new(false)),
        });
        let guard = |name: &'static str, finished: Option<Arc<AtomicBool>>| Guard {
            name,
            run: id.to_string(),
            span: span.clone(),
            control: control_tx.clone(),
            finished,
        };

        let threads = (|| {
            spawn_reader(
                guard("pty-reader", Some(Arc::clone(&kit.reader_finished))),
                reader,
                writer,
                output_tx,
                done_tx,
                Arc::clone(&cut),
                Arc::clone(&meter),
            )?;
            spawn_writer(guard("pty-writer", None), io, write_rx)?;
            spawn_waiter(
                guard("pty-waiter", None),
                Arc::clone(&process),
                Arc::clone(&kit.exited),
            )
        })();
        if let Err(err) = threads {
            process.signal_group(GroupSignal::Kill);
            return Err(format!("could not start the run's threads: {err}"));
        }
        tokio::spawn(pump(hub_control, input_rx, write_tx).instrument(span.clone()));
        let driver = Driver::new(
            Arc::clone(self),
            Arc::clone(&store),
            id.clone(),
            workspace,
            token,
            decoder,
            counter,
            Arc::clone(&process),
            control_rx,
            output_rx,
            done_rx,
            cut,
            input_tx,
            initial_input,
            limits,
            meter,
            spawned,
            Arc::clone(&kit),
        );
        let handle = tokio::spawn(with_run_id(id, driver.run()).instrument(span.clone()));
        tokio::spawn(with_run_id(
            id,
            Arc::clone(self)
                .monitor(id.clone(), handle, store, kit)
                .instrument(span),
        ));
        Ok(())
    }

    /// The run's monitor (spec 0004, *Runtime shape*): waits for the driver
    /// to end, then runs the leftover sweep whatever ended the run. The run
    /// counts as live until this returns.
    async fn monitor(
        self: Arc<Self>,
        id: RunId,
        driver: tokio::task::JoinHandle<()>,
        store: Arc<dyn RunWrites>,
        kit: Arc<RunKit>,
    ) {
        if let Err(err) = driver.await {
            // The panic hook already logged where; the driver can't end the run now.
            tracing::error!(panicked = err.is_panic(), "the run's driver task failed");
            self.fault_end(store.as_ref(), &id, &kit).await;
        }
        self.sweep(&id, &kit.process).await;
        self.finish(&id);
    }

    /// End a run that never launched, in AC-17's order: revoke the token,
    /// write the reason line and do the final flush, `failed` with
    /// `spawn_failed`, then remove the launch dir.
    async fn fail_start(
        &self,
        store: &dyn RunWrites,
        id: &RunId,
        token: &str,
        writer: Option<&RunWriter>,
        reason: &str,
    ) {
        tracing::warn!("the run could not be launched");
        self.revoke(token);
        if let Some(writer) = writer {
            writer.write(format!("switchyard: {reason}\r\n").as_bytes());
        }
        let log_bytes = self.remove_from_hub(id).await.log_bytes;
        let end = RunTransition::end(
            RunStatus::Failed,
            RunEnd {
                reason: EndReason::SpawnFailed,
                exit_code: None,
                log_bytes,
                detail: Some(one_line(reason, MAX_END_DETAIL)),
            },
        );
        if let Err(err) = store.transition_run(Actor::Engine, id, end).await {
            tracing::warn!(err = %sy_log::chain(&err), "could not record the failed launch");
        }
        self.remove_launch_dir(id).await;
        self.finish(id);
    }

    /// The final flush and delivery; returns the run's `log_bytes` and what
    /// its terminal showed last.
    async fn remove_from_hub(&self, id: &RunId) -> LastSeen {
        let hub = Arc::clone(&self.hub);
        let run = id.clone();
        tokio::task::spawn_blocking(move || hub.remove(&run))
            .await
            .ok()
            .flatten()
            .map(|removed| LastSeen {
                log_bytes: removed.log_bytes,
                frame: Some(removed.frame),
                last_line: removed.last_line,
            })
            .unwrap_or_default()
    }

    async fn remove_launch_dir(&self, id: &RunId) {
        let runtime = Arc::clone(&self.runtime);
        let run = id.clone();
        if let Err(err) = blocking(move || runtime.remove(&run)).await {
            tracing::warn!(err = %sy_log::chain(&err), "could not remove the launch dir");
        }
    }

    /// New hook calls with this token are refused from now on.
    fn revoke(&self, token: &str) {
        lock(&self.signals).remove(token);
        lock(&self.token_runs).remove(token);
    }

    /// The run reached its terminal transition: its control lane goes, and
    /// the scanner never writes for it again (AC-8).
    fn ended(&self, id: &RunId) {
        lock(&self.live).remove(id);
        if let Some(t) = self.tracking(id) {
            lock(&t.tracker).close();
        }
    }

    /// The run's end sequence, and its sweep, are over.
    fn finish(&self, id: &RunId) {
        self.ended(id);
        lock(&self.tracking).remove(id);
        self.drivers.send_modify(|n| *n = n.saturating_sub(1));
    }

    /// `run.stop` (AC-12). Returns once the stop has started. A run already
    /// stopping (or ending) is a no op; a `queued` run with no driver goes
    /// straight to `stopped`.
    pub async fn stop(&self, store: &dyn RunWrites, run: &RunId) -> Result<(), StopError> {
        let control = lock(&self.live).get(run).map(|r| r.control.clone());
        if let Some(control) = control {
            let (ack, done) = oneshot::channel();
            // A closed lane means the run's end sequence already started.
            if control
                .send(Control::Stop {
                    cause: StopCause::User,
                    ack,
                })
                .is_ok()
                && done.await.is_ok()
            {
                return Ok(());
            }
        }
        let row = store.get_run(run).await.map_err(|err| match err {
            StoreError::NotFound => StopError::NotFound,
            other => StopError::Store(other),
        })?;
        if row.status.is_live() {
            // Ending right now, its exit seen first: a no op.
            return Ok(());
        }
        if row.status != RunStatus::Queued {
            return Err(StopError::NotLive);
        }
        store
            .transition_run(
                Actor::User,
                run,
                RunTransition::end(
                    RunStatus::Stopped,
                    RunEnd {
                        reason: EndReason::UserStop,
                        exit_code: None,
                        log_bytes: 0,
                        detail: None,
                    },
                ),
            )
            .await
            .map(|_| ())
            .map_err(StopError::Store)
    }

    /// Engine shutdown: stop every live run at once (the graceful step capped
    /// at [`Timings::shutdown_grace`]) and wait until each has ended.
    pub async fn stop_all(&self) {
        let controls: Vec<_> = lock(&self.live)
            .values()
            .map(|r| r.control.clone())
            .collect();
        for control in controls {
            let (ack, _done) = oneshot::channel();
            let _ = control.send(Control::Stop {
                cause: StopCause::Shutdown,
                ack,
            });
        }
        let mut drivers = self.drivers.subscribe();
        let _ = drivers.wait_for(|n| *n == 0).await;
    }
}

/// Run blocking work off the async threads.
async fn blocking<T: Send + 'static>(
    f: impl FnOnce() -> std::io::Result<T> + Send + 'static,
) -> std::io::Result<T> {
    tokio::task::spawn_blocking(f)
        .await
        .map_err(std::io::Error::other)?
}

/// What the writer thread does.
enum PtyCommand {
    Write(Vec<u8>),
    Resize(PtySize),
    /// Let the program read what it got before the next write.
    Pause(Duration),
}

/// Merge `run.input`/`run.resize` (the hub's bounded lane, so a full one
/// answers `InputBusy`) and the driver's own input (never busy) into the
/// writer thread's queue, waiting for a free slot. Ends when both close.
async fn pump(
    mut hub: mpsc::Receiver<RunControl>,
    mut driver: mpsc::UnboundedReceiver<PtyCommand>,
    writer: mpsc::Sender<PtyCommand>,
) {
    let (mut hub_open, mut driver_open) = (true, true);
    while hub_open || driver_open {
        let command = tokio::select! {
            message = hub.recv(), if hub_open => match message {
                Some(RunControl::Input(data)) => PtyCommand::Write(data),
                Some(RunControl::Resize { cols, rows }) => PtyCommand::Resize(PtySize { cols, rows }),
                None => { hub_open = false; continue }
            },
            command = driver.recv(), if driver_open => match command {
                Some(command) => command,
                None => { driver_open = false; continue }
            },
        };
        if writer.send(command).await.is_err() {
            break;
        }
    }
}

/// A PTY thread's boundary (spec 0004, AC-11): its span and run id, and a
/// caught panic becomes `Control::SupervisorFault` for its run only.
struct Guard {
    name: &'static str,
    run: String,
    span: tracing::Span,
    control: mpsc::UnboundedSender<Control>,
    /// Set when the body ends, however it ends.
    finished: Option<Arc<AtomicBool>>,
}

impl Guard {
    fn spawn(self, body: impl FnOnce() + Send + 'static) -> std::io::Result<()> {
        std::thread::Builder::new()
            .name(self.name.into())
            .spawn(move || {
                let _span = self.span.enter();
                set_thread_run(Some(self.run.clone()));
                let caught = std::panic::catch_unwind(std::panic::AssertUnwindSafe(body));
                if let Some(finished) = &self.finished {
                    finished.store(true, Ordering::SeqCst);
                }
                if caught.is_err() {
                    tracing::error!(thread = self.name, "a run's supervision thread panicked");
                    let _ = self.control.send(Control::SupervisorFault);
                }
                set_thread_run(None);
            })
            .map(drop)
    }
}

fn spawn_writer(
    guard: Guard,
    mut io: Box<dyn PtyIo>,
    mut queue: mpsc::Receiver<PtyCommand>,
) -> std::io::Result<()> {
    guard.spawn(move || {
        while let Some(command) = queue.blocking_recv() {
            let result = match command {
                PtyCommand::Write(data) => io.write_all(&data),
                PtyCommand::Resize(size) => io.resize(size),
                PtyCommand::Pause(time) => {
                    std::thread::sleep(time);
                    Ok(())
                }
            };
            if let Err(err) = result {
                tracing::debug!(err = %sy_log::chain(&err), "terminal write failed");
            }
        }
        // Dropping `io` closes the PTY master's write side.
    })
}

fn spawn_reader(
    guard: Guard,
    mut reader: Box<dyn Read + Send>,
    writer: RunWriter,
    decoder: mpsc::Sender<Vec<u8>>,
    done: oneshot::Sender<()>,
    cut: Arc<AtomicBool>,
    meter: Arc<OutputMeter>,
) -> std::io::Result<()> {
    let control = guard.control.clone();
    guard.spawn(move || {
        let mut buf = vec![0_u8; READ_CHUNK];
        let mut first = true;
        let mut dropped: u64 = 0;
        let mut warned: Option<Instant> = None;
        loop {
            let n = match reader.read(&mut buf) {
                Ok(0) => break,
                Ok(n) => n,
                Err(err) if err.kind() == std::io::ErrorKind::Interrupted => continue,
                Err(_) => break,
            };
            // Counted whether or not the log append succeeds (AC-5).
            meter.read(n);
            if cut.load(Ordering::SeqCst) {
                break;
            }
            let chunk = &buf[..n];
            writer.write(chunk);
            if first {
                first = false;
                let _ = control.send(Control::FirstOutput);
            }
            writer.wait_for_room();
            if let Err(mpsc::error::TrySendError::Full(_)) = decoder.try_send(chunk.to_vec()) {
                dropped += 1;
                if warned.is_none_or(|at| at.elapsed() >= DROP_WARN_EVERY) {
                    warned = Some(Instant::now());
                    tracing::warn!(
                        dropped,
                        "the decoder fell behind; dropped output copies for it"
                    );
                }
            }
        }
        let _ = done.send(());
    })
}

fn spawn_waiter(
    guard: Guard,
    process: Arc<dyn ChildProcess>,
    exited: Arc<AtomicBool>,
) -> std::io::Result<()> {
    let control = guard.control.clone();
    guard.spawn(move || {
        let exit = process.wait().unwrap_or_else(|err| {
            tracing::warn!(err = %sy_log::chain(&err), "could not wait for the agent");
            sy_adapter_api::ExitInfo {
                code: None,
                signal: None,
            }
        });
        exited.store(true, Ordering::SeqCst);
        let _ = control.send(Control::Exit(exit));
    })
}
