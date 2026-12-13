//! Method and notification names, plus the table that drives schema and TS generation.

/// Handshake: the client names itself and both sides check protocol versions.
pub const SESSION_HELLO: &str = "session.hello";
/// The engine's version, pid and current load.
pub const ENGINE_INFO: &str = "engine.info";
/// Stop accepting new work and let running agents finish.
pub const ENGINE_DRAIN: &str = "engine.drain";
/// Stop the engine and every agent it owns.
pub const ENGINE_SHUTDOWN: &str = "engine.shutdown";
/// Start receiving a run's output, with a replay of what came before.
pub const RUN_ATTACH: &str = "run.attach";
/// Stop receiving a run's output.
pub const RUN_DETACH: &str = "run.detach";
/// Send keystrokes or pasted text to a run's terminal.
pub const RUN_INPUT: &str = "run.input";
/// Resize a run's terminal.
pub const RUN_RESIZE: &str = "run.resize";
/// Engine notification: a run's terminal changed size (to attached clients).
pub const RUN_RESIZED: &str = "run.resized";
/// What a run's terminal showed last, live or ended.
pub const RUN_SCREEN: &str = "run.screen";
/// Read a page of a run's saved output from its log file.
pub const RUN_LOG_READ: &str = "run.log_read";
/// Stop a run: its graceful input, then SIGHUP, then SIGKILL.
pub const RUN_STOP: &str = "run.stop";
/// Journal events after a cursor, for history and reconnect catch up.
pub const EVENT_SINCE: &str = "event.since";
/// Set a broken database aside and restore the newest backup or start fresh.
pub const STORAGE_RECOVER: &str = "storage.recover";
/// Engine notification: local storage health changed (to every connection after hello).
pub const STORAGE_STATUS: &str = "storage.status";
/// Engine notification: a chunk of a run's terminal output.
pub const RUN_OUTPUT: &str = "run.output";
/// Engine notification: a run changed status (to every connection after hello).
pub const RUN_STATUS: &str = "run.status";
/// Engine notification: output was dropped for a slow client, so attach again.
pub const RUN_RESYNC_NEEDED: &str = "run.resync_needed";
/// Every registered agent adapter, with its capabilities and last detection.
pub const AGENT_LIST: &str = "agent.list";
/// Run a detection pass (or join the running one) and answer when it ends.
pub const AGENT_DETECT: &str = "agent.detect";
/// Ask an agent's own CLI which models it can use now.
pub const AGENT_MODELS: &str = "agent.models";
/// Capture the login environment again, then rerun detection in the background.
pub const ENV_REFRESH: &str = "env.refresh";
/// Approvals by state and run, keyset paged.
pub const APPROVAL_LIST: &str = "approval.list";
/// Decided approvals, newest first, with where they came from.
pub const APPROVAL_HISTORY: &str = "approval.history";
/// Answer a pending approval: approve or deny, with an optional message.
pub const APPROVAL_RESPOND: &str = "approval.respond";
/// Engine notification: a run asked for your permission (to every connection after hello).
pub const APPROVAL_REQUESTED: &str = "approval.requested";
/// Engine notification: an approval left `pending` (to every connection after hello).
pub const APPROVAL_DECIDED: &str = "approval.decided";
/// `sy-signal` only: relay one agent hook call to its run, and get the reply.
pub const SIGNAL_HOOK: &str = "signal.hook";
/// Dev only: create fixture rows and launch runs of an agent (the fake agent, usually).
pub const DEV_AGENT_RUN: &str = "dev.agent_run";
/// Facts about the engine for a diagnostics bundle, in every storage state.
pub const DIAGNOSTICS_SNAPSHOT: &str = "diagnostics.snapshot";
/// Turn Detailed logging on or off, at once and until the engine stops.
pub const LOG_SET_DETAILED: &str = "log.set_detailed";
/// Dev only: write one line to `engine.log`, through the scrubber.
pub const DEV_LOG: &str = "dev.log";
/// Read one allowed global setting.
pub const SETTING_GET: &str = "setting.get";
/// Write one allowed global setting (journaled, then broadcast).
pub const SETTING_SET: &str = "setting.set";
/// Engine notification: a global setting changed (to every connection after hello).
pub const SETTING_CHANGED: &str = "setting.changed";
/// Add a local git repository as a project, initializing it first when asked.
pub const PROJECT_ADD: &str = "project.add";
/// Look at a folder before adding it: is it a git repository with commits, and
/// if not, what would its first commit hold? Changes nothing.
pub const PROJECT_INSPECT: &str = "project.inspect";
/// Every project.
pub const PROJECT_LIST: &str = "project.list";
/// Archive a project (its tasks stay searchable).
pub const PROJECT_ARCHIVE: &str = "project.archive";
/// A project's local branches.
pub const PROJECT_BRANCHES: &str = "project.branches";
/// Engine notification: a project was added, changed or archived.
pub const PROJECT_CHANGED: &str = "project.changed";
/// Start a task: one workspace and agent run per agent.
pub const TASK_CREATE: &str = "task.create";
/// Workspaces for the board.
pub const WORKSPACE_LIST: &str = "workspace.list";
/// One workspace with its task, project and runs.
pub const WORKSPACE_GET: &str = "workspace.get";
/// Every change in a workspace against its base commit.
pub const WORKSPACE_DIFF: &str = "workspace.diff";
/// Merge a workspace into its project's base branch.
pub const WORKSPACE_MERGE: &str = "workspace.merge";
/// Remove a workspace's worktree and branch.
pub const WORKSPACE_DISCARD: &str = "workspace.discard";
/// Tell a workspace's agent something (live, or by resuming).
pub const WORKSPACE_FOLLOW_UP: &str = "workspace.follow_up";
/// Interrupt the turn a workspace's agent is in, leaving it running.
pub const WORKSPACE_INTERRUPT: &str = "workspace.interrupt";
/// Engine notification: a workspace changed.
pub const WORKSPACE_CHANGED: &str = "workspace.changed";
/// Engine notification: a workspace needs you (unless muted).
pub const WORKSPACE_ATTENTION: &str = "workspace.attention";
/// Mark a workspace's attention as seen.
pub const WORKSPACE_MARK_SEEN: &str = "workspace.mark_seen";
/// A project's settings.
pub const PROJECT_SETTINGS: &str = "project.settings";
/// Write one allowed project setting.
pub const PROJECT_SETTING_SET: &str = "project.setting_set";
/// Host notification: open this workspace (after a notification).
pub const HOST_NAVIGATE: &str = "host.navigate";
/// App host to UI: run a command chosen in the menu bar.
pub const HOST_COMMAND: &str = "host.command";
/// A workspace's setup and run scripts.
pub const WORKSPACE_SCRIPTS: &str = "workspace.scripts";
/// Start a run script in a workspace.
pub const WORKSPACE_RUN_SCRIPT: &str = "workspace.run_script";
/// A project's scripts (settings and the repository file).
pub const PROJECT_SCRIPTS: &str = "project.scripts";
/// A project's environment variables (secret values never included).
pub const ENV_LIST: &str = "env.list";
/// Create or replace a project variable (a secret goes to the OS keychain).
pub const ENV_SET: &str = "env.set";
/// Delete a project variable.
pub const ENV_DELETE: &str = "env.delete";
/// Add a generic CLI agent from a config.
pub const AGENT_ADD: &str = "agent.add";
/// Replace a generic agent's config.
pub const AGENT_UPDATE: &str = "agent.update";
/// Remove a generic agent.
pub const AGENT_REMOVE: &str = "agent.remove";
/// A generic agent's config (to edit or share).
pub const AGENT_CONFIG: &str = "agent.config";
/// Check git, the login environment and the sandbox (onboarding).
pub const SYSTEM_CHECK: &str = "system.check";
/// Reject a hunk (or some of its lines) in a workspace's worktree.
pub const WORKSPACE_HUNK: &str = "workspace.hunk";
/// Read a text file in a workspace's worktree.
pub const WORKSPACE_FILE_READ: &str = "workspace.file_read";
/// Write a text file in a workspace's worktree, if unchanged since read.
pub const WORKSPACE_FILE_WRITE: &str = "workspace.file_write";
/// A workspace's review comments.
pub const REVIEW_COMMENTS: &str = "review.comments";
/// Add a draft review comment.
pub const REVIEW_COMMENT_ADD: &str = "review.comment_add";
/// Edit or resolve a review comment.
pub const REVIEW_COMMENT_UPDATE: &str = "review.comment_update";
/// Delete a review comment.
pub const REVIEW_COMMENT_DELETE: &str = "review.comment_delete";
/// Send every draft comment to the agent as one follow up.
pub const REVIEW_SEND: &str = "review.send";
/// Editors and terminals installed here, and your choices.
pub const HANDOFF_APPS: &str = "handoff.apps";
/// Open a workspace's worktree in your editor or a terminal.
pub const WORKSPACE_OPEN: &str = "workspace.open";
/// Merge the winner of a comparison and discard the others.
pub const WORKSPACE_PICK_WINNER: &str = "workspace.pick_winner";
/// Resume the agent's last session in a workspace.
pub const WORKSPACE_RESUME: &str = "workspace.resume";
/// Start the agent fresh with the task's prompt.
pub const WORKSPACE_RESTART: &str = "workspace.restart";
/// Resume (or restart) every interrupted workspace.
pub const WORKSPACE_RESUME_ALL: &str = "workspace.resume_all";
/// Queued runs in order (concurrency limits).
pub const QUEUE_LIST: &str = "queue.list";
/// Time, tokens and cost totals, grouped.
pub const USAGE_SUMMARY: &str = "usage.summary";
/// Commit everything in a workspace's worktree.
pub const WORKSPACE_COMMIT: &str = "workspace.commit";
/// A workspace's pull request, remotes and gh status.
pub const PR_GET: &str = "pr.get";
/// An agent drafted title and description for a pull request.
pub const PR_DRAFT: &str = "pr.draft";
/// Push a workspace's branch (never force).
pub const PR_PUSH: &str = "pr.push";
/// Open a pull request with gh.
pub const PR_CREATE: &str = "pr.create";
/// Refresh a pull request's state and CI checks now.
pub const PR_REFRESH: &str = "pr.refresh";
/// Send a failing check's log to the agent as a follow up.
pub const PR_FIX_CHECK: &str = "pr.fix_check";
/// Engine notification: a pull request or its checks changed.
pub const PR_CHANGED: &str = "pr.changed";
/// Search tasks, their prompts and the agents' messages.
pub const HISTORY_SEARCH: &str = "history.search";
/// Archive a task (it stays searchable).
pub const TASK_ARCHIVE: &str = "task.archive";
/// Bring an archived task back.
pub const TASK_UNARCHIVE: &str = "task.unarchive";
/// Permanently delete a task, its workspaces and its logs.
pub const TASK_DELETE: &str = "task.delete";
/// Pause a workspace's agent (SIGSTOP).
pub const WORKSPACE_PAUSE: &str = "workspace.pause";
/// Continue a paused agent (SIGCONT).
pub const WORKSPACE_UNPAUSE: &str = "workspace.unpause";
/// Saved prompts.
pub const TEMPLATE_LIST: &str = "template.list";
/// Create or update a saved prompt.
pub const TEMPLATE_SAVE: &str = "template.save";
/// Delete a saved prompt.
pub const TEMPLATE_DELETE: &str = "template.delete";
/// A project's MCP servers and plugins.
pub const EXTENSION_LIST: &str = "extension.list";
/// Create or update an MCP server or plugin.
pub const EXTENSION_SAVE: &str = "extension.save";
/// Delete an MCP server or plugin.
pub const EXTENSION_DELETE: &str = "extension.delete";
/// Agent control: create a workspace with a task (spec 0028).
pub const AGENTCTL_CREATE: &str = "agentctl.create";
/// Agent control: workspaces this agent created.
pub const AGENTCTL_LIST: &str = "agentctl.list";
/// Agent control: one created workspace's status.
pub const AGENTCTL_STATUS: &str = "agentctl.status";
/// Agent control: tell a created workspace's agent something.
pub const AGENTCTL_FOLLOW_UP: &str = "agentctl.follow_up";
/// Agent control: discard a created workspace.
pub const AGENTCTL_CLOSE: &str = "agentctl.close";
/// Host notification: the state of the app host's (or dev bridge's) engine connection.
pub const HOST_CONNECTION: &str = "host.connection";

/// Methods that work before `session.hello` and after an incompatible one.
/// Frozen across every protocol version.
pub const STABLE: &[&str] = &[SESSION_HELLO, ENGINE_INFO, ENGINE_DRAIN, ENGINE_SHUTDOWN];

/// Whether `method` is one of the [`STABLE`] methods.
pub fn is_stable(method: &str) -> bool {
    STABLE.contains(&method)
}

/// Request (expects a response) or notification (fire and forget).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// Has an `id` and expects a response.
    Request,
    /// Has no `id` and gets no response.
    Notification,
}

/// Who sends it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Direction {
    /// A client (the app host, dev bridge, or a test) calls the engine.
    ClientToEngine,
    /// The engine pushes to its clients.
    EngineToClient,
    /// App host or dev bridge to the UI. Never on the engine socket.
    HostToClient,
}

/// One row of the protocol table. Type names refer to `$defs` in the schema.
#[derive(Debug, Clone, Copy)]
pub struct MethodSpec {
    /// Wire name, such as `run.attach`.
    pub name: &'static str,
    /// Request or notification.
    pub kind: Kind,
    /// Who sends it.
    pub direction: Direction,
    /// Schema type name of the params.
    pub params: &'static str,
    /// Schema type name of the result; `None` for notifications.
    pub result: Option<&'static str>,
    /// Frozen across protocol versions (see [`STABLE`]).
    pub stable: bool,
    /// Only answered by engines built with the `devtools` feature.
    pub dev_only: bool,
}

const fn req(name: &'static str, params: &'static str, result: &'static str) -> MethodSpec {
    MethodSpec {
        name,
        kind: Kind::Request,
        direction: Direction::ClientToEngine,
        params,
        result: Some(result),
        stable: false,
        dev_only: false,
    }
}

const fn stable(spec: MethodSpec) -> MethodSpec {
    MethodSpec {
        stable: true,
        ..spec
    }
}

const fn dev(spec: MethodSpec) -> MethodSpec {
    MethodSpec {
        dev_only: true,
        ..spec
    }
}

const fn event(name: &'static str, params: &'static str, direction: Direction) -> MethodSpec {
    MethodSpec {
        name,
        kind: Kind::Notification,
        direction,
        params,
        result: None,
        stable: false,
        dev_only: false,
    }
}

/// Every method and notification in the protocol.
pub const ALL: &[MethodSpec] = &[
    stable(req(SESSION_HELLO, "HelloParams", "HelloResult")),
    stable(req(ENGINE_INFO, "Empty", "EngineInfo")),
    stable(req(ENGINE_DRAIN, "Empty", "Empty")),
    stable(req(ENGINE_SHUTDOWN, "Empty", "Empty")),
    req(RUN_ATTACH, "RunAttachParams", "RunAttachResult"),
    req(RUN_DETACH, "RunDetachParams", "Empty"),
    req(RUN_INPUT, "RunInputParams", "Empty"),
    req(RUN_RESIZE, "RunResizeParams", "Empty"),
    req(RUN_SCREEN, "RunScreenParams", "RunScreenResult"),
    event(RUN_RESIZED, "RunResized", Direction::EngineToClient),
    req(RUN_LOG_READ, "RunLogReadParams", "RunLogReadResult"),
    req(RUN_STOP, "RunStopParams", "Empty"),
    req(EVENT_SINCE, "EventSinceParams", "EventSinceResult"),
    req(
        STORAGE_RECOVER,
        "StorageRecoverParams",
        "StorageRecoverResult",
    ),
    event(RUN_OUTPUT, "RunOutput", Direction::EngineToClient),
    event(RUN_STATUS, "RunStatusChanged", Direction::EngineToClient),
    event(STORAGE_STATUS, "StorageInfo", Direction::EngineToClient),
    event(
        RUN_RESYNC_NEEDED,
        "RunResyncNeeded",
        Direction::EngineToClient,
    ),
    req(AGENT_LIST, "Empty", "AgentListResult"),
    req(AGENT_DETECT, "AgentDetectParams", "AgentListResult"),
    req(AGENT_MODELS, "AgentModelsParams", "AgentModelsResult"),
    req(ENV_REFRESH, "Empty", "EnvRefreshResult"),
    req(APPROVAL_LIST, "ApprovalListParams", "ApprovalListResult"),
    req(
        APPROVAL_HISTORY,
        "ApprovalHistoryParams",
        "ApprovalHistoryResult",
    ),
    req(
        APPROVAL_RESPOND,
        "ApprovalRespondParams",
        "ApprovalRespondResult",
    ),
    event(
        APPROVAL_REQUESTED,
        "ApprovalNotification",
        Direction::EngineToClient,
    ),
    event(
        APPROVAL_DECIDED,
        "ApprovalNotification",
        Direction::EngineToClient,
    ),
    req(SIGNAL_HOOK, "SignalHookParams", "SignalHookResult"),
    dev(req(DEV_AGENT_RUN, "AgentRunParams", "AgentRunResult")),
    req(DIAGNOSTICS_SNAPSHOT, "Empty", "DiagnosticsSnapshot"),
    req(
        LOG_SET_DETAILED,
        "LogSetDetailedParams",
        "LogSetDetailedResult",
    ),
    dev(req(DEV_LOG, "DevLogParams", "Empty")),
    event(HOST_CONNECTION, "HostConnection", Direction::HostToClient),
    req(SETTING_GET, "SettingGetParams", "SettingValue"),
    req(SETTING_SET, "SettingSetParams", "SettingValue"),
    event(SETTING_CHANGED, "SettingValue", Direction::EngineToClient),
    req(PROJECT_ADD, "ProjectAddParams", "ProjectResult"),
    req(
        PROJECT_INSPECT,
        "ProjectInspectParams",
        "ProjectInspectResult",
    ),
    req(PROJECT_LIST, "ProjectListParams", "ProjectListResult"),
    req(PROJECT_ARCHIVE, "ProjectRef", "ProjectResult"),
    req(PROJECT_BRANCHES, "ProjectRef", "ProjectBranchesResult"),
    event(PROJECT_CHANGED, "ProjectChanged", Direction::EngineToClient),
    req(TASK_CREATE, "TaskCreateParams", "TaskCreateResult"),
    req(WORKSPACE_LIST, "WorkspaceListParams", "WorkspaceListResult"),
    req(WORKSPACE_GET, "WorkspaceRef", "WorkspaceDetail"),
    req(WORKSPACE_DIFF, "WorkspaceRef", "WorkspaceDiff"),
    req(
        WORKSPACE_MERGE,
        "WorkspaceMergeParams",
        "WorkspaceMergeResult",
    ),
    req(
        WORKSPACE_DISCARD,
        "WorkspaceDiscardParams",
        "WorkspaceResult",
    ),
    req(
        WORKSPACE_FOLLOW_UP,
        "WorkspaceFollowUpParams",
        "WorkspaceFollowUpResult",
    ),
    req(WORKSPACE_INTERRUPT, "WorkspaceRef", "WorkspaceResult"),
    event(
        WORKSPACE_CHANGED,
        "WorkspaceResult",
        Direction::EngineToClient,
    ),
    event(
        WORKSPACE_ATTENTION,
        "WorkspaceAttention",
        Direction::EngineToClient,
    ),
    req(WORKSPACE_MARK_SEEN, "WorkspaceRef", "WorkspaceResult"),
    req(PROJECT_SETTINGS, "ProjectRef", "ProjectSettingsResult"),
    req(
        PROJECT_SETTING_SET,
        "ProjectSettingSetParams",
        "ProjectSettingsResult",
    ),
    event(HOST_NAVIGATE, "HostNavigate", Direction::HostToClient),
    event(HOST_COMMAND, "HostCommand", Direction::HostToClient),
    req(WORKSPACE_SCRIPTS, "WorkspaceRef", "ScriptsResult"),
    req(
        WORKSPACE_RUN_SCRIPT,
        "WorkspaceRunScriptParams",
        "RunStarted",
    ),
    req(PROJECT_SCRIPTS, "ProjectRef", "ScriptsResult"),
    req(ENV_LIST, "ProjectRef", "EnvListResult"),
    req(ENV_SET, "EnvSetParams", "EnvListResult"),
    req(ENV_DELETE, "EnvDeleteParams", "EnvListResult"),
    req(AGENT_ADD, "AgentAddParams", "AgentConfigResult"),
    req(AGENT_UPDATE, "AgentUpdateParams", "AgentConfigResult"),
    req(AGENT_REMOVE, "AgentRef", "Empty"),
    req(AGENT_CONFIG, "AgentRef", "AgentConfigResult"),
    req(SYSTEM_CHECK, "Empty", "SystemCheck"),
    req(WORKSPACE_HUNK, "WorkspaceHunkParams", "Empty"),
    req(WORKSPACE_FILE_READ, "WorkspaceFileParams", "WorkspaceFile"),
    req(
        WORKSPACE_FILE_WRITE,
        "WorkspaceFileWriteParams",
        "WorkspaceFile",
    ),
    req(REVIEW_COMMENTS, "WorkspaceRef", "ReviewCommentsResult"),
    req(
        REVIEW_COMMENT_ADD,
        "ReviewCommentAddParams",
        "ReviewComment",
    ),
    req(
        REVIEW_COMMENT_UPDATE,
        "ReviewCommentUpdateParams",
        "ReviewComment",
    ),
    req(REVIEW_COMMENT_DELETE, "ReviewCommentRef", "Empty"),
    req(REVIEW_SEND, "WorkspaceRef", "WorkspaceFollowUpResult"),
    req(HANDOFF_APPS, "Empty", "HandoffApps"),
    req(WORKSPACE_OPEN, "WorkspaceOpenParams", "Empty"),
    req(
        WORKSPACE_PICK_WINNER,
        "WorkspacePickWinnerParams",
        "WorkspacePickWinnerResult",
    ),
    req(WORKSPACE_RESUME, "WorkspaceRef", "RunStarted"),
    req(WORKSPACE_RESTART, "WorkspaceRef", "RunStarted"),
    req(WORKSPACE_RESUME_ALL, "Empty", "ResumeAllResult"),
    req(QUEUE_LIST, "Empty", "QueueListResult"),
    req(USAGE_SUMMARY, "UsageParams", "UsageResult"),
    req(
        WORKSPACE_COMMIT,
        "WorkspaceCommitParams",
        "WorkspaceCommitResult",
    ),
    req(PR_GET, "WorkspaceRef", "PrStatus"),
    req(PR_DRAFT, "WorkspaceRef", "PrDraft"),
    req(PR_PUSH, "PrPushParams", "Empty"),
    req(PR_CREATE, "PrCreateParams", "PrStatus"),
    req(PR_REFRESH, "WorkspaceRef", "PrStatus"),
    req(PR_FIX_CHECK, "PrFixCheckParams", "WorkspaceFollowUpResult"),
    event(PR_CHANGED, "PrChanged", Direction::EngineToClient),
    req(HISTORY_SEARCH, "HistorySearchParams", "HistorySearchResult"),
    req(TASK_ARCHIVE, "TaskRef", "Empty"),
    req(TASK_UNARCHIVE, "TaskRef", "Empty"),
    req(TASK_DELETE, "TaskDeleteParams", "Empty"),
    req(WORKSPACE_PAUSE, "WorkspaceRef", "WorkspaceResult"),
    req(WORKSPACE_UNPAUSE, "WorkspaceRef", "WorkspaceResult"),
    req(TEMPLATE_LIST, "TemplateListParams", "TemplateListResult"),
    req(TEMPLATE_SAVE, "TemplateSaveParams", "PromptTemplate"),
    req(TEMPLATE_DELETE, "TemplateRef", "Empty"),
    req(EXTENSION_LIST, "ProjectRef", "ExtensionListResult"),
    req(EXTENSION_SAVE, "ExtensionSaveParams", "ExtensionInfo"),
    req(EXTENSION_DELETE, "ExtensionRef", "Empty"),
    req(
        AGENTCTL_CREATE,
        "AgentCtlCreateParams",
        "AgentCtlWorkspaceInfo",
    ),
    req(AGENTCTL_LIST, "AgentCtlToken", "AgentCtlList"),
    req(
        AGENTCTL_STATUS,
        "AgentCtlWorkspace",
        "AgentCtlWorkspaceInfo",
    ),
    req(
        AGENTCTL_FOLLOW_UP,
        "AgentCtlFollowUp",
        "WorkspaceFollowUpResult",
    ),
    req(AGENTCTL_CLOSE, "AgentCtlWorkspace", "AgentCtlWorkspaceInfo"),
];
