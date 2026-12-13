//! The contract types and traits (spec 0003, *Contract*).

use serde::{Deserialize, Serialize};

use crate::type_message;

/// An agent adapter: what an agent is, how to detect it, and how to launch it.
///
/// Every method is synchronous and does no I/O. The engine calls them and
/// does the work they describe.
pub trait AgentAdapter: Send + Sync + 'static {
    /// Stable machine id, for example `claude`, `fake`, or `gen_<uuidv7 hex>`
    /// for a configured generic adapter. Unique within one engine.
    fn id(&self) -> &str;

    /// Name shown to people, for example `Claude Code`.
    fn display_name(&self) -> &str;

    /// What this adapter can do.
    fn capabilities(&self) -> Capabilities;

    /// The only programs a probe or launch of this adapter may run. A bare
    /// name (`claude`) matches a plan `program` of the same bare name, which
    /// the engine resolves on the login `PATH`. An absolute path matches only
    /// that exact path, compared literally and never resolved.
    fn programs(&self) -> Vec<String>;

    /// The commands detection runs, in order. Each `program` must be in
    /// [`AgentAdapter::programs`].
    fn detection_probes(&self) -> Vec<Probe>;

    /// Turn the probe results (in probe order) into a detection result.
    fn interpret_detection(&self, results: &[ProbeResult]) -> Detection;

    /// The command that asks the agent which models it can use now. `None`
    /// when it has no such command. `cwd` is the directory it will run in.
    fn model_query(&self, cwd: &str) -> Option<ModelQuery> {
        let _ = cwd;
        None
    }

    /// Read the models from what [`AgentAdapter::model_query`] printed. Every
    /// returned id must be one [`AgentAdapter::launch`] accepts as the
    /// `model` option. An error is one line for people, in the agent's own
    /// words where it has some.
    fn interpret_models(&self, result: &ProbeResult) -> Result<Vec<AgentModel>, String> {
        let _ = result;
        Ok(Vec::new())
    }

    /// Reads what the agent's own record of a session says it used from
    /// `since_ms` on (Unix ms), for the files a [`Report::Record`] named. A
    /// resumed session's record goes back to before the run, so the time
    /// decides what is the run's. `None` when it keeps no such record.
    fn record_reader(&self, since_ms: i64) -> Option<Box<dyn RecordReader>> {
        let _ = since_ms;
        None
    }

    /// Whether [`AgentAdapter::launch`] passes the `model` option on.
    fn takes_model(&self) -> bool {
        true
    }

    /// Plan one run: the program, its arguments and files, plus the decoder
    /// that will read this run.
    fn launch(&self, req: &LaunchRequest) -> Result<Launch, AdapterError>;
}

/// Where an agent keeps its record of a session, as JSON lines.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SessionRecord {
    /// The session's file, absolute.
    pub file: String,
    /// A folder with the `.jsonl` files of its subagents, absolute. It may
    /// not exist.
    pub folder: Option<String>,
}

/// Adds up what a session's record says it used. The engine reads the files
/// and hands over every line.
pub trait RecordReader: Send {
    /// The next line of the record.
    fn line(&mut self, line: &str);

    /// What the lines so far add up to.
    fn usage(&self) -> UsageReport;
}

/// What an adapter supports.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Capabilities {
    /// It can launch runs (false for a detection only adapter).
    pub launch: bool,
    /// It relays permission requests as approvals.
    pub approvals: bool,
    /// It can resume an earlier session.
    pub resume: bool,
    /// It reports journal events (messages, commands, file changes).
    pub events: bool,
    /// Where its live status comes from.
    pub status_source: StatusSource,
}

/// Where an adapter's live status comes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StatusSource {
    /// The agent's own hooks, through `sy-signal`.
    Hooks,
    /// Output patterns and a quiet timer ([`crate::OutputScanner`]).
    Patterns,
    /// Only the exit: `running` until it ends.
    ExitOnly,
}

/// One detection command.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Probe {
    /// The program, which must be in [`AgentAdapter::programs`].
    pub program: String,
    /// Its arguments.
    pub args: Vec<String>,
    /// How long it may run, in ms. The engine caps it at 5000.
    pub timeout_ms: u32,
}

/// The command that lists an agent's models.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModelQuery {
    /// The command. The engine caps its time at 30000 ms, and keeps 4 MiB of
    /// its output instead of a probe's 64 KiB.
    pub probe: Probe,
    /// What it reads on stdin, which then closes.
    pub stdin: Vec<u8>,
}

/// A model an agent said it can use.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AgentModel {
    /// What the `model` option takes.
    pub id: String,
    /// Its name for people, when the agent gave one other than the id.
    pub name: Option<String>,
    /// One line about it, when the agent gave one.
    pub description: Option<String>,
}

/// What one probe did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProbeResult {
    /// The probe that ran.
    pub probe: Probe,
    /// How it ended.
    pub outcome: ProbeOutcome,
    /// What it wrote to stdout, capped at 64 KiB.
    pub stdout: Vec<u8>,
    /// What it wrote to stderr, capped at 64 KiB.
    pub stderr: Vec<u8>,
}

/// How a probe ended.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ProbeOutcome {
    /// It exited (on its own or by a signal).
    Exited(ExitInfo),
    /// It ran past its timeout and was killed.
    TimedOut,
    /// The program isn't on the login `PATH`; nothing was spawned.
    NotFound,
    /// The program isn't in [`AgentAdapter::programs`]; nothing was spawned.
    Refused,
    /// The spawn itself failed.
    SpawnError(String),
}

/// What detection found.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Detection {
    /// The agent's CLI is installed.
    pub installed: bool,
    /// Whether it is signed in, as far as the CLI says without reading tokens.
    pub signed_in: SignedIn,
    /// Its version, when it reported one.
    pub version: Option<String>,
    /// A short hint for you, when something looks wrong.
    pub hint: Option<String>,
}

/// Whether an agent is signed in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SignedIn {
    /// Signed in.
    Yes,
    /// Not signed in.
    No,
    /// The CLI gives no way to tell without reading its files.
    Unknown,
}

/// Everything an adapter needs to plan one run.
#[derive(Debug, Clone, PartialEq)]
pub struct LaunchRequest {
    /// The run's id (`run_…`).
    pub run_id: String,
    /// The task prompt (or follow up input).
    pub prompt: String,
    /// The working directory: the workspace's worktree.
    pub cwd: String,
    /// `workspace.agent_options`, parsed.
    pub options: serde_json::Value,
    /// An `agent_session_ref` to resume (always `None` until feature 23).
    pub resume: Option<String>,
    /// `<data dir>/agent-runtime/<run_id>`, where [`LaunchPlan::files`] land.
    pub launch_dir: String,
    /// How the agent's hooks reach the engine.
    pub signal: SignalEndpoint,
    /// The terminal size at launch.
    pub size: PtySize,
}

/// How a hook reaches the engine: run `helper` with this socket and token.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SignalEndpoint {
    /// The absolute path of the `sy-signal` helper.
    pub helper: String,
    /// The engine socket's path.
    pub socket: String,
    /// This run's signal token (attribution, held only in memory).
    pub token: String,
}

/// A terminal size.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PtySize {
    /// Width, in character cells.
    pub cols: u16,
    /// Height, in character cells.
    pub rows: u16,
}

/// A planned run: what to spawn, and the decoder that reads it.
pub struct Launch {
    /// What the engine spawns.
    pub plan: LaunchPlan,
    /// Reads this run. Lives on the run's own task.
    pub decoder: Box<dyn RunDecoder>,
}

impl std::fmt::Debug for Launch {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Launch")
            .field("plan", &self.plan)
            .finish_non_exhaustive()
    }
}

/// What the engine spawns for a run.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LaunchPlan {
    /// The program, which must be in [`AgentAdapter::programs`].
    pub program: String,
    /// Its arguments (never a shell string).
    pub args: Vec<String>,
    /// Variables to set on top of the login environment.
    pub env_set: Vec<(String, String)>,
    /// Variables to remove from the login environment.
    pub env_remove: Vec<String>,
    /// Files written under [`LaunchRequest::launch_dir`] before the spawn, `0600`.
    pub files: Vec<LaunchFile>,
    /// Bytes typed into the terminal once, when the run is first `running`.
    pub initial_input: Option<Vec<u8>>,
}

/// A file for the launch dir.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LaunchFile {
    /// Its path inside the launch dir: relative, with no `..` component.
    pub rel_path: String,
    /// Its bytes.
    pub contents: Vec<u8>,
}

/// Reads one run. The engine calls every method on the run's own task, in
/// order and never in parallel, so a decoder needs no locking.
///
/// **Contract rules**, binding on every adapter:
/// - Calls should be cheap: parse, match, return.
/// - [`RunDecoder::on_hook`] must always answer. An unknown hook name, or a
///   payload it can't parse, gets the same fallback reply that hook's
///   [`crate::hook_command`] was given, with no reports.
/// - An [`ApprovalRequest::key`] is the adapter's own id for the request (for
///   example the agent's tool call id), unique among the run's pending
///   approvals. [`RunDecoder::hold_reply`], [`RunDecoder::input_reply`] and
///   [`Report::ApprovalSettled`] name the request by that key.
/// - The fallback for any approval hook is the agent's own prompt, never an allow.
pub trait RunDecoder: Send {
    /// A copy of a chunk of terminal output. Under overload some chunks are
    /// dropped for the decoder (never for the log), so output based status
    /// is best effort.
    fn on_output(&mut self, chunk: &[u8], now_ms: i64) -> Vec<Report>;

    /// A hook call from the agent, through `sy-signal`. Must always answer.
    fn on_hook(&mut self, call: &HookCall, now_ms: i64) -> HookOutcome;

    /// Called every 250 ms while the run is live, for quiet period timers.
    fn on_tick(&mut self, now_ms: i64) -> Vec<Report>;

    /// What the terminal shows, at most once per tick and only after it
    /// changed. For what the agent reports no other way: an interrupted turn,
    /// a prompt answered in its own terminal, a question at start (spec 0032).
    fn on_screen(&mut self, screen: &ScreenView, now_ms: i64) -> Vec<Report> {
        let _ = (screen, now_ms);
        Vec::new()
    }

    /// The reply for a held hook (`HookResponse::Hold`) once it is decided.
    fn hold_reply(&mut self, key: &str, decision: &Decision) -> HookReply;

    /// The key presses for a decision on a request reported with
    /// [`Report::ApprovalRequested`] (answered in the terminal), typed one
    /// after the other with a short pause.
    fn input_reply(&mut self, key: &str, decision: &Decision) -> Vec<Vec<u8>>;

    /// The key presses that interrupt the agent's current turn and leave it
    /// running, typed one after the other with a short pause.
    fn interrupt(&mut self) -> Vec<Vec<u8>> {
        vec![b"\x1b".to_vec()]
    }

    /// What to type to send the agent a message, one after the other with a
    /// short pause. `screen` is what its terminal shows. The engine only asks
    /// while the agent isn't asking for something itself, since typed text
    /// would answer it.
    fn message(&mut self, text: &str, screen: &ScreenView) -> Vec<Vec<u8>> {
        type_message(text, screen)
    }

    /// How to stop this run gracefully, before the engine's signals.
    fn stop(&mut self) -> StopPlan;

    /// Classify the exit.
    fn on_exit(&mut self, exit: &ExitInfo) -> ExitOutcome;
}

/// One hook call, as `sy-signal` relayed it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HookCall {
    /// The hook name given to [`crate::hook_command`].
    pub hook: String,
    /// The arguments the agent passed after `--`.
    pub args: Vec<String>,
    /// What the agent wrote to the helper's stdin (capped at 256 KiB).
    pub stdin: Vec<u8>,
}

/// A decoder's answer to a hook call.
#[derive(Debug, Clone, PartialEq)]
pub struct HookOutcome {
    /// Reports to apply.
    pub reports: Vec<Report>,
    /// What the helper gets back.
    pub response: HookResponse,
}

/// Reply now, or hold the call until an approval is decided.
#[derive(Debug, Clone, PartialEq)]
pub enum HookResponse {
    /// Answer at once.
    Reply(HookReply),
    /// Create an approval and answer with [`RunDecoder::hold_reply`] once it is decided.
    Hold(ApprovalRequest),
}

/// What `sy-signal` writes to stdout and exits with.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct HookReply {
    /// Its stdout bytes.
    pub stdout: Vec<u8>,
    /// Its exit code.
    pub exit_code: i32,
}

/// What a decoder tells the engine.
#[derive(Debug, Clone, PartialEq)]
pub enum Report {
    /// The agent's live status. A new one clears the last [`Report::Detail`].
    Status(LiveStatus),
    /// One line about its status: what it runs, asks or is stuck on.
    Detail(String),
    /// A permission request answered by typing ([`RunDecoder::input_reply`]).
    ApprovalRequested(ApprovalRequest),
    /// A request was answered in the terminal.
    ApprovalSettled {
        /// The request's key.
        key: String,
        /// What the decoder saw.
        outcome: SettledOutcome,
    },
    /// A journal event.
    Event(AgentEvent),
    /// The agent's own session handle, for resume. The last one wins.
    SessionRef(String),
    /// How far the agent is through its own task list. The last one wins.
    Progress(Progress),
    /// Type this message for the agent now ([`RunDecoder::message`]). For an
    /// agent that takes no message along with a session to resume: its
    /// decoder reports this once the agent sits at its prompt.
    Send(String),
    /// Token usage and cost so far for this run alone, cumulative: the last
    /// one wins. What a resumed session used before the run is not in it. A
    /// field the agent doesn't report stays `None` (spec 0023).
    Usage(UsageReport),
    /// Where the agent records this session, for [`AgentAdapter::record_reader`].
    Record(SessionRecord),
}

/// The agent's own task list, counted.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Progress {
    /// Tasks done.
    pub done: u32,
    /// Tasks in all. 0 means it has no list (any more).
    pub total: u32,
    /// The task it works on.
    pub current: Option<String>,
}

impl Progress {
    /// Count a list of (text, status) tasks. Both `completed` and
    /// `cancelled` are over with; `in_progress` is the current one.
    pub fn count<'a>(tasks: impl IntoIterator<Item = (&'a str, &'a str)>) -> Self {
        let mut progress = Self::default();
        for (text, status) in tasks {
            progress.total += 1;
            match status {
                "completed" | "cancelled" => progress.done += 1,
                "in_progress" if progress.current.is_none() => {
                    progress.current = Some(crate::one_line(text, 120));
                }
                _ => {}
            }
        }
        progress
    }
}

/// Usage an agent reported for one run, cumulative.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct UsageReport {
    /// Input (prompt) tokens that didn't come from a cache.
    pub input_tokens: Option<u64>,
    /// Output tokens, what it thought included.
    pub output_tokens: Option<u64>,
    /// Tokens read from a prompt cache.
    pub cache_read_tokens: Option<u64>,
    /// Tokens written to a prompt cache.
    pub cache_write_tokens: Option<u64>,
    /// Cost in millionths of `currency`.
    pub cost_micros: Option<u64>,
    /// ISO 4217 currency code, such as `USD`.
    pub currency: Option<String>,
}

/// The statuses an adapter reports. The engine owns the rest.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LiveStatus {
    /// The agent is working.
    Running,
    /// The agent waits for you, and why.
    Waiting(WaitReason),
}

/// Why an agent waits for you (spec 0032). A pending approval is never
/// reported here: the engine knows about those itself.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WaitReason {
    /// It finished its turn: read what it did, then reply, review or merge.
    TurnDone,
    /// It asks something only you can answer, in its terminal.
    Question,
    /// Its turn ended on an error, such as a rate limit or an expired key.
    Error,
    /// It waits, and nothing says why.
    Unknown,
}

/// What a run's terminal shows right now (spec 0032).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ScreenView {
    /// The visible rows, top to bottom, trailing blanks removed.
    pub rows: Vec<String>,
    /// The cursor's row and column, from 0.
    pub cursor: (usize, usize),
    /// A full screen program draws it (the alternate screen).
    pub full_screen: bool,
    /// The program wants pasted text marked as such (bracketed paste).
    pub takes_paste: bool,
    /// How long it has not changed, in ms. A half drawn frame reads as 0.
    pub quiet_ms: i64,
}

impl ScreenView {
    /// Nothing is on it.
    pub fn is_blank(&self) -> bool {
        self.rows.iter().all(|r| r.trim().is_empty())
    }

    /// Whether any row contains `text`.
    pub fn shows(&self, text: &str) -> bool {
        self.rows.iter().any(|r| r.contains(text))
    }

    /// The last row that contains `text`, trimmed.
    pub fn row_with(&self, text: &str) -> Option<&str> {
        self.rows
            .iter()
            .rev()
            .find(|r| r.contains(text))
            .map(|r| r.trim())
    }

    /// The last `count` rows that aren't blank, joined.
    pub fn tail(&self, count: usize) -> String {
        let mut rows: Vec<&str> = self
            .rows
            .iter()
            .rev()
            .map(|r| r.trim_end())
            .filter(|r| !r.trim().is_empty())
            .take(count)
            .collect();
        rows.reverse();
        rows.join("\n")
    }
}

/// How a request answered in the terminal ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SettledOutcome {
    /// Allowed.
    Approved,
    /// Refused.
    Denied,
    /// Answered, but the decoder can't tell how.
    Unknown,
}

/// A journal event an agent reported (spec 0002's shapes).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AgentEvent {
    /// A message in the conversation.
    Message {
        /// Who wrote it.
        role: MessageRole,
        /// The text.
        text: String,
    },
    /// A command the agent ran.
    CommandRun {
        /// The argument array.
        argv: Vec<String>,
        /// Its exit code, when known.
        exit_code: Option<i32>,
    },
    /// A file the agent changed.
    FileChanged {
        /// Its path in the worktree.
        path: String,
        /// How it changed.
        change: FileChange,
        /// The old path, for a rename.
        from_path: Option<String>,
    },
}

/// Who wrote a message.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MessageRole {
    /// You.
    User,
    /// The agent.
    Agent,
    /// The engine or the agent's system output.
    System,
}

/// How a file changed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FileChange {
    /// A new file.
    Added,
    /// An edited file.
    Modified,
    /// A removed file.
    Deleted,
    /// A moved file (see `from_path`).
    Renamed,
}

/// A permission request.
#[derive(Debug, Clone, PartialEq)]
pub struct ApprovalRequest {
    /// The adapter's own id for it, unique among the run's pending approvals.
    pub key: String,
    /// What exactly is asked for, in one line: the command, the file, the
    /// question (the engine cuts it to 200 characters).
    pub summary: String,
    /// Why the agent wants it, in its own words, when it said.
    pub reason: Option<String>,
    /// What is asked for; the variant is `approval.kind`.
    pub detail: ApprovalDetail,
    /// What "always allow" would cover from now on (`npm test *`), when the
    /// agent offers that. [`Decision::always`] is only ever true with this set.
    pub always: Option<String>,
    /// The agent's raw payload (the engine cuts it to fit 64 KiB).
    pub raw: serde_json::Value,
}

/// What a permission request asks for.
#[derive(Debug, Clone, PartialEq)]
pub enum ApprovalDetail {
    /// Run a command.
    Command {
        /// The command line.
        command: String,
        /// Where it runs, when known.
        cwd: Option<String>,
    },
    /// Edit a file.
    FileEdit {
        /// The file.
        path: String,
        /// The change, when known.
        diff: Option<String>,
    },
    /// Fetch a URL.
    Fetch {
        /// The URL.
        url: String,
    },
    /// Call an MCP tool.
    McpTool {
        /// The MCP server.
        server: String,
        /// The tool.
        tool: String,
        /// Its input.
        input: serde_json::Value,
    },
    /// Answer questions ([`Decision::answers`]).
    Question {
        /// The questions, in order.
        questions: Vec<Question>,
    },
    /// Go ahead with a plan.
    Plan {
        /// The plan, as Markdown.
        plan: String,
    },
    /// Use a folder outside the workspace.
    Folder {
        /// The folder.
        path: String,
    },
    /// Trust the folder it starts in.
    Trust {
        /// The folder.
        path: String,
    },
    /// Anything else.
    Other {
        /// The tool's name.
        tool: String,
        /// Its input.
        input: serde_json::Value,
    },
}

/// One question an agent asks.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Question {
    /// The question.
    pub question: String,
    /// A short label for it.
    #[serde(default)]
    pub header: String,
    /// The answers it offers.
    #[serde(default)]
    pub options: Vec<QuestionOption>,
    /// More than one answer may be picked.
    #[serde(default)]
    pub multiple: bool,
    /// An answer of your own is fine too.
    #[serde(default)]
    pub custom: bool,
}

/// One answer a question offers.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct QuestionOption {
    /// The answer.
    pub label: String,
    /// What picking it means.
    #[serde(default)]
    pub description: String,
}

impl ApprovalDetail {
    /// The `approval.kind` text for this variant.
    pub const fn kind(&self) -> &'static str {
        match self {
            Self::Command { .. } => "command",
            Self::FileEdit { .. } => "file_edit",
            Self::Fetch { .. } => "fetch",
            Self::McpTool { .. } => "mcp_tool",
            Self::Question { .. } => "question",
            Self::Plan { .. } => "plan",
            Self::Folder { .. } => "folder",
            Self::Trust { .. } => "trust",
            Self::Other { .. } => "other",
        }
    }
}

/// A decision on a request.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Decision {
    /// Allow or refuse.
    pub verdict: Verdict,
    /// Also allow what [`ApprovalRequest::always`] names, from now on.
    pub always: bool,
    /// The answers to a [`ApprovalDetail::Question`]: one list per question.
    pub answers: Vec<Vec<String>>,
    /// An optional message for the agent.
    pub message: Option<String>,
}

impl Decision {
    /// Allow this once.
    pub fn approve() -> Self {
        Self {
            verdict: Verdict::Approve,
            always: false,
            answers: Vec::new(),
            message: None,
        }
    }

    /// Refuse, with an optional message.
    pub fn deny(message: Option<String>) -> Self {
        Self {
            verdict: Verdict::Deny,
            always: false,
            answers: Vec::new(),
            message,
        }
    }
}

/// Allow or refuse.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Verdict {
    /// Allow.
    Approve,
    /// Refuse.
    Deny,
}

/// How to stop a run gracefully.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct StopPlan {
    /// Bytes to type first (for example Ctrl C).
    pub input: Vec<u8>,
    /// How long to wait after typing before SIGHUP, in ms (clamped to 0 to 10000).
    pub grace_ms: u32,
}

/// How a process ended. Exactly one field is set.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ExitInfo {
    /// Its exit code, when it exited on its own.
    pub code: Option<i32>,
    /// The number of the signal that ended it.
    pub signal: Option<i32>,
}

/// How a run's exit is classified.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExitOutcome {
    /// It did its job.
    Finished,
    /// It failed.
    Failed,
}

/// Why an adapter can't plan a run.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum AdapterError {
    /// This adapter can't do that (yet).
    #[error("unsupported: {0}")]
    Unsupported(String),
    /// `agent_options` don't fit this adapter.
    #[error("invalid agent options: {0}")]
    InvalidOptions(String),
}
