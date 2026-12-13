//! Wire types for the product features built on the foundations (features 7
//! and later): settings, projects, tasks, workspaces, review, scripts,
//! environment, history, templates, extensions, pull requests and usage.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::types::{
    ProjectId, RunId, RunKind, RunStatus, TaskId, WorkspaceId, WorkspaceOutcome, WorkspaceState,
};

// ---- settings (spec 0006) ----

/// `setting.get` params.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct SettingGetParams {
    /// An allowed key, such as `ui.theme`.
    pub key: String,
}

/// A global setting: `setting.get` and `setting.set` results, and the
/// `setting.changed` notification.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct SettingValue {
    /// The key.
    pub key: String,
    /// Its JSON value; `null` when unset.
    #[serde(default)]
    pub value: serde_json::Value,
}

/// `setting.set` params.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct SettingSetParams {
    /// An allowed key, such as `ui.theme`.
    pub key: String,
    /// Its new JSON value. `null` clears it.
    pub value: serde_json::Value,
}

/// Keys a client may read and write with `setting.get` and `setting.set`:
/// exact keys, or prefixes ending in `.`.
pub const SETTABLE_KEYS: &[&str] = &[
    "ui.",
    "notifications.",
    "limits.",
    "editor.",
    "updates.",
    "approvals.",
    "onboarding.",
    "storage.log_cap_bytes",
];

/// Whether a client may read and write this global setting key.
pub fn is_settable_key(key: &str) -> bool {
    !key.is_empty()
        && key.len() <= 128
        && SETTABLE_KEYS.iter().any(|allowed| {
            if allowed.ends_with('.') {
                key.starts_with(allowed) && key.len() > allowed.len()
            } else {
                key == *allowed
            }
        })
}

// ---- projects (spec 0007) ----

/// A project: one local git repository.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Project {
    /// The project id.
    pub id: ProjectId,
    /// Display name.
    pub name: String,
    /// The repository's canonical top level path.
    pub repo_path: String,
    /// The branch tasks start from and merge into.
    pub base_branch: String,
    /// Creation time, Unix ms.
    pub created_at: i64,
    /// Archive time, when archived.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub archived_at: Option<i64>,
}

/// `project.add` params.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ProjectAddParams {
    /// Any folder inside the repository's work tree, or a plain folder with `init`.
    pub path: String,
    /// Display name; the folder name when absent.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    /// The base branch; detected when absent.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub base_branch: Option<String>,
    /// When the folder isn't in a git repository, or is one with no commits,
    /// make its first commit from its files, on `base_branch`. Ignored for a
    /// repository that has commits.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub init: Option<ProjectInit>,
}

/// How to make a folder's first commit, initializing git there if needed.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ProjectInit {
    /// The first commit's message; `Initial commit` when absent.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub message: Option<String>,
    /// Add the patterns `project.inspect` suggests to `.gitignore` first.
    #[serde(default)]
    pub ignore_suggested: bool,
}

/// `project.inspect` params.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ProjectInspectParams {
    /// The folder, as an absolute path.
    pub path: String,
}

/// `project.inspect` result.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ProjectInspectResult {
    /// The repository's top level folder, or the plain folder.
    pub path: String,
    /// The base branch `project.add` uses when none is given.
    pub base_branch: String,
    /// What a first commit would hold; absent when the repository has commits.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub init: Option<ProjectInitPreview>,
}

/// What a folder's first commit would hold.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ProjectInitPreview {
    /// The folder is a git repository already; only a first commit is missing.
    pub existing_repo: bool,
    /// Files found, counting the ones `ignores` would leave out.
    pub files: u32,
    /// Patterns worth adding to `.gitignore`: installed packages, build
    /// output and `.env` files that are really there.
    pub ignores: Vec<IgnoreSuggestion>,
    /// Folders that are git repositories themselves. They are never committed.
    pub nested_repos: Vec<String>,
}

/// One suggested `.gitignore` line.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct IgnoreSuggestion {
    /// The pattern.
    pub pattern: String,
    /// How many files it leaves out.
    pub files: u32,
}

/// One project, as a result.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ProjectResult {
    /// The project.
    pub project: Project,
}

/// `project.list` params.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ProjectListParams {
    /// Include archived projects. Default false.
    #[serde(default)]
    pub include_archived: bool,
}

/// `project.list` result.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ProjectListResult {
    /// Projects, oldest first.
    pub projects: Vec<Project>,
}

/// Params naming one project.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ProjectRef {
    /// The project.
    pub project_id: ProjectId,
}

/// `project.branches` result.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ProjectBranchesResult {
    /// Local branch names, sorted.
    pub branches: Vec<String>,
    /// The main checkout's current branch, when on one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub current: Option<String>,
}

/// `project.changed` notification: a project was added, changed or archived.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ProjectChanged {
    /// The project as it is now.
    pub project: Project,
}

// ---- tasks and workspaces (spec 0007) ----

/// A task: a prompt worked on in one or more workspaces.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Task {
    /// The task id.
    pub id: TaskId,
    /// Its project.
    pub project_id: ProjectId,
    /// Short title.
    pub title: String,
    /// The prompt.
    pub prompt: String,
    /// The git ref its workspaces branched from.
    pub base_ref: String,
    /// The task this one continues, if any.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parent_task_id: Option<TaskId>,
    /// The prompt template it was started from, if any.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub template_id: Option<String>,
    /// Creation time, Unix ms.
    pub created_at: i64,
    /// Archive time, when archived.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub archived_at: Option<i64>,
}

/// One agent for a new task.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct TaskAgent {
    /// The agent adapter id, such as `claude`.
    pub agent_id: String,
    /// The agent's options, such as `{ "model": "opus" }`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub options: Option<serde_json::Value>,
}

/// `task.create` params.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct TaskCreateParams {
    /// The project.
    pub project_id: ProjectId,
    /// The prompt every agent gets.
    pub prompt: String,
    /// Short title; the prompt's first line when absent.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    /// The ref to branch from; the project's base branch when absent.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub base_ref: Option<String>,
    /// One workspace per agent: 1 to 8.
    pub agents: Vec<TaskAgent>,
    /// The task this one continues (a CI failure handed back, for example).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parent_task_id: Option<TaskId>,
    /// The prompt template used, if any.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub template_id: Option<String>,
}

/// `task.create` result.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct TaskCreateResult {
    /// The new task.
    pub task: Task,
    /// Its workspaces, in `preparing`.
    pub workspaces: Vec<Workspace>,
}

/// A workspace's derived status (spec 0002's display status).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum DisplayStatus {
    /// Waiting for a slot.
    Queued,
    /// The worktree is being made or set up.
    Preparing,
    /// The agent is starting.
    Starting,
    /// The agent is working.
    Running,
    /// The agent waits for your permission.
    NeedsApproval,
    /// The agent asked something only you can answer.
    NeedsAnswer,
    /// The agent's last turn ended on an error, such as an expired key.
    AgentError,
    /// The agent waits for you, and nothing says why.
    WaitingInput,
    /// The agent finished its turn and is ready for your reply or review.
    TurnDone,
    /// The agent finished and ended.
    Finished,
    /// The agent or its preparation failed.
    Failed,
    /// Stopped by you.
    Stopped,
    /// Interrupted by an engine restart.
    Lost,
    /// Ready with no agent run.
    Idle,
    /// Merged into the base branch.
    Merged,
    /// Discarded.
    Discarded,
    /// Paused by you.
    Paused,
}

/// A run, briefly.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct RunSummary {
    /// The run id.
    pub id: RunId,
    /// What it is.
    pub kind: RunKind,
    /// Its status.
    pub status: RunStatus,
    /// Follow up text, if any.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub input: Option<String>,
    /// The run it resumes, if any.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub resumes_run_id: Option<RunId>,
    /// Whether the agent reported a session it can resume.
    pub resumable: bool,
    /// Created, Unix ms.
    pub queued_at: i64,
    /// Started, Unix ms.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub started_at: Option<i64>,
    /// Ended, Unix ms.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ended_at: Option<i64>,
    /// Exit code, when it exited.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub exit_code: Option<i32>,
    /// Why it ended.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub end_reason: Option<String>,
    /// Bytes of output saved.
    pub log_bytes: u64,
    /// Whether the output is still on disk (`present`, `incomplete`, `trimmed`, `deleted`).
    pub log_state: String,
    /// The script it runs, for a script run.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub script_id: Option<String>,
}

/// An agent's own task list, counted.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct TaskProgress {
    /// Tasks done.
    pub done: u32,
    /// Tasks in all.
    pub total: u32,
    /// The task it works on.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub current: Option<String>,
}

/// How much a worktree changed against its base commit.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ChangeStats {
    /// Files changed, added or removed.
    pub files: u32,
    /// Lines added.
    pub additions: u32,
    /// Lines removed.
    pub deletions: u32,
}

/// A workspace with what the board shows about it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Workspace {
    /// The workspace id.
    pub id: WorkspaceId,
    /// Its task.
    pub task_id: TaskId,
    /// Its project.
    pub project_id: ProjectId,
    /// The task's title.
    pub title: String,
    /// The agent adapter id.
    pub agent_id: String,
    /// The agent's options.
    pub agent_options: serde_json::Value,
    /// The git branch.
    pub branch: String,
    /// The worktree's path.
    pub worktree_path: String,
    /// The commit the branch started from (empty while preparing).
    pub base_commit: String,
    /// Lifecycle state.
    pub state: WorkspaceState,
    /// Comparison result.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub outcome: Option<WorkspaceOutcome>,
    /// The merge commit, once merged.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub merged_commit: Option<String>,
    /// Why preparation failed, when it did.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    /// The derived status.
    pub status: DisplayStatus,
    /// It can't go on without you. Everything that counts workspaces that
    /// need you counts exactly these.
    #[serde(default)]
    pub needs_you: bool,
    /// One line about the status: what the agent runs, asks, is stuck on, or
    /// said last.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
    /// When the status began, Unix ms, while an agent is live.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub status_since: Option<i64>,
    /// Approvals and questions that wait for you.
    #[serde(default)]
    pub pending_approvals: u32,
    /// How far the agent is through its own task list.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub progress: Option<TaskProgress>,
    /// What changed in the worktree so far, when known.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub changes: Option<ChangeStats>,
    /// The newest agent run.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub latest_run: Option<RunSummary>,
    /// The newest live run of any kind (agent or script), for attaching.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub live_run_id: Option<RunId>,
    /// How many workspaces its task has (2 or more is a comparison).
    pub siblings: u32,
    /// When it last needed you and you haven't looked since (feature 10).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub attention_at: Option<i64>,
    /// Its open pull request's CI: `pass`, `fail` or `pending` (spec 0024).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ci: Option<String>,
    /// The workspace whose agent created it, when an agent did (spec 0028).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub created_by_workspace: Option<WorkspaceId>,
    /// Created, Unix ms.
    pub created_at: i64,
    /// Closed (merged or discarded), Unix ms.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub closed_at: Option<i64>,
}

/// `workspace.list` params.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct WorkspaceListParams {
    /// Only this project.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub project_id: Option<ProjectId>,
    /// Only this task.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub task_id: Option<TaskId>,
    /// Include merged and discarded workspaces. Default false.
    #[serde(default)]
    pub include_closed: bool,
    /// Most rows (default and cap 500).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub limit: Option<u32>,
}

/// `workspace.list` result.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct WorkspaceListResult {
    /// Newest first.
    pub workspaces: Vec<Workspace>,
}

/// Params naming one workspace.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct WorkspaceRef {
    /// The workspace.
    pub workspace_id: WorkspaceId,
}

/// `workspace.get` result.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct WorkspaceDetail {
    /// The workspace.
    pub workspace: Workspace,
    /// Its task.
    pub task: Task,
    /// Its project.
    pub project: Project,
    /// Every run, oldest first.
    pub runs: Vec<RunSummary>,
}

/// `workspace.changed` notification and single workspace results.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct WorkspaceResult {
    /// The workspace as it is now.
    pub workspace: Workspace,
}

/// How a file changed in a diff.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum DiffChange {
    /// New file.
    Added,
    /// Edited file.
    Modified,
    /// Removed file.
    Deleted,
    /// Moved (maybe also edited).
    Renamed,
}

/// One line of a hunk.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum DiffLineKind {
    /// Unchanged.
    Context,
    /// Added.
    Add,
    /// Removed.
    Del,
}

/// One diff line.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct DiffLine {
    /// Added, removed or context.
    pub kind: DiffLineKind,
    /// Line number in the old file.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub old_no: Option<u32>,
    /// Line number in the new file.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub new_no: Option<u32>,
    /// The text, without the leading marker or the newline.
    pub text: String,
    /// The file has no newline after this line.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub no_newline: bool,
}

/// One hunk.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct DiffHunk {
    /// The `@@ … @@` header line.
    pub header: String,
    /// First old line.
    pub old_start: u32,
    /// Old line count.
    pub old_lines: u32,
    /// First new line.
    pub new_start: u32,
    /// New line count.
    pub new_lines: u32,
    /// The lines.
    pub lines: Vec<DiffLine>,
}

/// One changed file.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct DiffFile {
    /// Its path now (the old path for a deleted file).
    pub path: String,
    /// Its old path, for a rename.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub old_path: Option<String>,
    /// How it changed.
    pub change: DiffChange,
    /// Binary: no hunks.
    pub binary: bool,
    /// Lines added.
    pub additions: u32,
    /// Lines removed.
    pub deletions: u32,
    /// Not yet tracked by git (a new file the agent made).
    pub untracked: bool,
    /// The hunks.
    pub hunks: Vec<DiffHunk>,
}

/// `workspace.diff` result.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct WorkspaceDiff {
    /// The commit compared against.
    pub base_commit: String,
    /// The branch's newest commit.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub head_commit: Option<String>,
    /// Commits on the branch since the base.
    pub commits_ahead: u32,
    /// Changed files, by path.
    pub files: Vec<DiffFile>,
    /// The diff was over the size or file cap and was cut.
    pub truncated: bool,
}

/// How a workspace merges.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum MergeStrategy {
    /// A merge commit (fast forward never used, so the work stays grouped).
    #[default]
    Merge,
    /// One squashed commit on the base branch.
    Squash,
}

/// `workspace.merge` params.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct WorkspaceMergeParams {
    /// The workspace.
    pub workspace_id: WorkspaceId,
    /// Merge commit or squash. Default merge.
    #[serde(default)]
    pub strategy: MergeStrategy,
    /// The commit message; generated when absent.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub message: Option<String>,
    /// Delete the branch after merging. Default true.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub delete_branch: Option<bool>,
    /// Must be true.
    #[serde(default)]
    pub confirm: bool,
}

/// `workspace.merge` result.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct WorkspaceMergeResult {
    /// The workspace, now merged.
    pub workspace: Workspace,
    /// The new commit on the base branch.
    pub commit: String,
}

/// `workspace.discard` params.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct WorkspaceDiscardParams {
    /// The workspace.
    pub workspace_id: WorkspaceId,
    /// Delete the branch too. Default true.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub delete_branch: Option<bool>,
    /// Must be true.
    #[serde(default)]
    pub confirm: bool,
}

/// `workspace.follow_up` params.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct WorkspaceFollowUpParams {
    /// The workspace.
    pub workspace_id: WorkspaceId,
    /// What to tell the agent.
    pub text: String,
}

/// `workspace.follow_up` result.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct WorkspaceFollowUpResult {
    /// The run that got it: the live one, or a new resumed one.
    pub run_id: RunId,
    /// A new run was started.
    pub started: bool,
}

/// `MergeConflict` error data.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct MergeConflictData {
    /// The paths that conflict.
    pub paths: Vec<String>,
}

// ---- attention and project settings (spec 0009) ----

/// Why a workspace wants your attention.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum AttentionReason {
    /// The agent is waiting for input.
    WaitingInput,
    /// The agent asked for permission.
    Approval,
    /// The agent asked a question.
    Question,
    /// The agent finished its turn.
    TurnDone,
    /// The agent's turn ended on an error.
    AgentError,
    /// The agent finished.
    Finished,
    /// The agent failed.
    Failed,
}

/// `workspace.attention` notification: a workspace needs you (sent unless muted).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct WorkspaceAttention {
    /// The workspace.
    pub workspace_id: WorkspaceId,
    /// Its project.
    pub project_id: ProjectId,
    /// The task title.
    pub title: String,
    /// The project's name.
    pub project_name: String,
    /// The agent adapter id.
    pub agent_id: String,
    /// Why.
    pub reason: AttentionReason,
    /// One line of detail (an approval's summary, for example).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
}

/// `project.settings` result.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct ProjectSettingsResult {
    /// The project.
    pub project_id: ProjectId,
    /// Bumped on every change.
    pub revision: i64,
    /// Every setting, by key.
    pub values: std::collections::BTreeMap<String, serde_json::Value>,
}

/// `project.setting_set` params.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct ProjectSettingSetParams {
    /// The project.
    pub project_id: ProjectId,
    /// An allowed key, such as `notifications.muted`.
    pub key: String,
    /// The new value; `null` clears it.
    pub value: serde_json::Value,
}

/// Project setting keys clients may write: prefixes ending in `.`.
pub const PROJECT_SETTABLE_PREFIXES: &[&str] = &[
    "notifications.",
    "git.",
    "approvals.",
    "limits.",
    "scripts.",
    "agent.",
    "editor.",
    "sandbox.",
];

/// Whether a client may write this project setting key.
pub fn is_project_settable_key(key: &str) -> bool {
    key.len() <= 128
        && PROJECT_SETTABLE_PREFIXES
            .iter()
            .any(|p| key.starts_with(p) && key.len() > p.len())
}

/// `host.navigate` notification: the app host asks the UI to open a workspace.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct HostNavigate {
    /// The workspace to open.
    pub workspace_id: WorkspaceId,
}

/// A command the app's menu bar offers. Its wire name is the id the UI
/// registered the command under.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub enum HostCommandId {
    /// Start a task.
    #[serde(rename = "task.new")]
    NewTask,
    /// Add a project.
    #[serde(rename = "project.add")]
    AddProject,
    /// Open the settings.
    #[serde(rename = "nav.settings")]
    Settings,
    /// Find text in the terminal on screen.
    #[serde(rename = "terminal.find")]
    Find,
    /// Open the command palette.
    #[serde(rename = "palette.open")]
    Palette,
    /// List the keyboard shortcuts.
    #[serde(rename = "help.shortcuts")]
    Shortcuts,
    /// Show or hide the sidebar.
    #[serde(rename = "view.sidebar")]
    Sidebar,
    /// Show the board as cards or as terminals.
    #[serde(rename = "board.view-terminals")]
    Terminals,
    /// Go to the board.
    #[serde(rename = "nav.home")]
    Board,
    /// Go to what needs you.
    #[serde(rename = "nav.inbox")]
    Inbox,
    /// Go to the history.
    #[serde(rename = "nav.history")]
    History,
    /// Go to the usage.
    #[serde(rename = "nav.usage")]
    Usage,
    /// Go to the agents.
    #[serde(rename = "nav.agents")]
    Agents,
    /// Go to the next open workspace.
    #[serde(rename = "ws.next")]
    NextWorkspace,
    /// Go to the previous open workspace.
    #[serde(rename = "ws.previous")]
    PreviousWorkspace,
    /// Go to the message box.
    #[serde(rename = "ws.focus-message")]
    Message,
    /// Go to the terminal.
    #[serde(rename = "ws.focus-terminal")]
    Terminal,
    /// Interrupt the agent's turn.
    #[serde(rename = "ws.interrupt")]
    Interrupt,
    /// Pause the agent, or let it go on.
    #[serde(rename = "ws.pause")]
    Pause,
    /// Stop the agent.
    #[serde(rename = "ws.stop")]
    Stop,
    /// Resume the agent's conversation.
    #[serde(rename = "ws.resume")]
    Resume,
    /// Start the agent again.
    #[serde(rename = "ws.restart")]
    Restart,
    /// Open the worktree in the editor.
    #[serde(rename = "ws.open-editor")]
    OpenEditor,
    /// Open the worktree in the terminal app.
    #[serde(rename = "ws.open-terminal")]
    OpenTerminal,
    /// Merge the workspace.
    #[serde(rename = "ws.merge")]
    Merge,
    /// Discard the workspace.
    #[serde(rename = "ws.discard")]
    Discard,
}

/// `host.command` notification: a command was chosen in the menu bar.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct HostCommand {
    /// Which one.
    pub id: HostCommandId,
}

// ---- scripts (spec 0012) ----

/// Where a script is defined.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ScriptSource {
    /// Project settings.
    Settings,
    /// The repository's `.switchyard/config.json`.
    Repo,
}

/// One script.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ScriptInfo {
    /// Its name.
    pub name: String,
    /// The command line.
    pub command: String,
    /// Where it is defined.
    pub source: ScriptSource,
    /// Its live run in this workspace, if running.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub run_id: Option<RunId>,
}

/// `workspace.scripts` and `project.scripts` result.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ScriptsResult {
    /// Setup scripts, in order.
    pub setup: Vec<ScriptInfo>,
    /// Run scripts.
    pub run: Vec<ScriptInfo>,
}

/// `workspace.run_script` params.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct WorkspaceRunScriptParams {
    /// The workspace.
    pub workspace_id: WorkspaceId,
    /// The run script's name.
    pub name: String,
}

/// A run that started (or was already running).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct RunStarted {
    /// The run.
    pub run_id: RunId,
}

// ---- environment (spec 0013) ----

/// Which runs a variable reaches.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum EnvTargets {
    /// Setup and run scripts.
    Scripts,
    /// Agent runs.
    Agents,
    /// Both.
    All,
}

/// One project variable. A secret's value is never sent.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct EnvVarInfo {
    /// The name.
    pub name: String,
    /// The value, for a plain variable only.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub value: Option<String>,
    /// The value lives in the OS keychain.
    pub secret: bool,
    /// Which runs get it.
    pub targets: EnvTargets,
    /// Last changed, Unix ms.
    pub updated_at: i64,
}

/// `env.list` result.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct EnvListResult {
    /// Variables, by name.
    pub vars: Vec<EnvVarInfo>,
}

/// `env.set` params.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct EnvSetParams {
    /// The project.
    pub project_id: ProjectId,
    /// The variable name.
    pub name: String,
    /// The value. For a secret that already exists, `null` keeps its value.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub value: Option<String>,
    /// Keep the value in the OS keychain.
    #[serde(default)]
    pub secret: bool,
    /// Which runs get it. Default `all`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub targets: Option<EnvTargets>,
}

/// `env.delete` params.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct EnvDeleteParams {
    /// The project.
    pub project_id: ProjectId,
    /// The variable name.
    pub name: String,
}

// ---- generic agents (spec 0015) ----

/// `agent.add` params.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct AgentAddParams {
    /// The generic agent config (spec 0015).
    pub config: serde_json::Value,
}

/// `agent.update` params.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct AgentUpdateParams {
    /// The generic agent (`gen_…`).
    pub agent_id: String,
    /// Its new config.
    pub config: serde_json::Value,
}

/// Params naming one agent.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct AgentRef {
    /// The agent id.
    pub agent_id: String,
}

/// `agent.models` params.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct AgentModelsParams {
    /// The agent to ask.
    pub agent_id: String,
    /// Ask with this project's variables set, as its agent runs have them
    /// (an API key there can decide which models the agent has).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub project_id: Option<ProjectId>,
}

/// A model an agent says it can use.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct AgentModel {
    /// What the agent's `model` option takes.
    pub id: String,
    /// Its name for people, when the agent gave one other than the id.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    /// One line about it, when the agent gave one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
}

/// `agent.models` result: the agent's own answer at this moment, never a
/// list switchyard ships.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct AgentModelsResult {
    /// The models it can use now, in the agent's order.
    pub models: Vec<AgentModel>,
    /// Why there is no list, in one line for people. Absent when there is one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub problem: Option<String>,
    /// Whether the agent's command passes a chosen model on. False for a
    /// generic agent whose config has no `{model}`.
    pub takes_model: bool,
}

/// `agent.config` result, and `agent.add` and `agent.update` results.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct AgentConfigResult {
    /// The agent id.
    pub agent_id: String,
    /// Its config.
    pub config: serde_json::Value,
}

// ---- system check (spec 0016) ----

/// Whether git is usable.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct GitCheck {
    /// git runs and is new enough.
    pub ok: bool,
    /// Its version.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub version: Option<String>,
    /// What's wrong and how to fix it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub message: Option<String>,
}

/// `system.check` result.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct SystemCheck {
    /// git.
    pub git: GitCheck,
    /// The login environment, once captured.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub login_env: Option<crate::types::LoginEnvInfo>,
    /// The agent sandbox.
    pub sandbox: crate::types::SandboxInfo,
}

// ---- review (spec 0017) ----

/// `workspace.hunk` params: reject a hunk, or some of its lines.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct WorkspaceHunkParams {
    /// The workspace.
    pub workspace_id: WorkspaceId,
    /// The file's path now.
    pub path: String,
    /// Its old path, for a rename.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub old_path: Option<String>,
    /// How the file changed.
    pub change: DiffChange,
    /// The hunk as `workspace.diff` returned it.
    pub hunk: DiffHunk,
    /// Only these line indexes; the whole hunk when absent.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lines: Option<Vec<u32>>,
    /// Must be true.
    #[serde(default)]
    pub confirm: bool,
}

/// `workspace.file_read` params.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct WorkspaceFileParams {
    /// The workspace.
    pub workspace_id: WorkspaceId,
    /// A path relative to the worktree.
    pub path: String,
}

/// `workspace.file_read` result.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct WorkspaceFile {
    /// The path.
    pub path: String,
    /// Its text.
    pub content: String,
    /// Its content hash; pass it back to `workspace.file_write`.
    pub hash: String,
}

/// `workspace.file_write` params.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct WorkspaceFileWriteParams {
    /// The workspace.
    pub workspace_id: WorkspaceId,
    /// A path relative to the worktree.
    pub path: String,
    /// The new text.
    pub content: String,
    /// The hash `workspace.file_read` gave (empty for a new file).
    pub expected_hash: String,
}

/// Which side of the diff a comment is on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum CommentSide {
    /// The base.
    Old,
    /// The workspace.
    New,
}

/// A review comment's state.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum CommentState {
    /// Not sent.
    Draft,
    /// Sent to the agent.
    Sent,
    /// Done with.
    Resolved,
}

/// A review comment.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ReviewComment {
    /// Its id.
    pub id: String,
    /// Its workspace.
    pub workspace_id: WorkspaceId,
    /// The file.
    pub path: String,
    /// First line.
    pub line_start: u32,
    /// Last line.
    pub line_end: u32,
    /// The side.
    pub side: CommentSide,
    /// The text.
    pub body: String,
    /// Its state.
    pub state: CommentState,
    /// The run it was sent in.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sent_in_run_id: Option<RunId>,
    /// Created, Unix ms.
    pub created_at: i64,
}

/// `review.comments` result.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ReviewCommentsResult {
    /// Comments, oldest first.
    pub comments: Vec<ReviewComment>,
}

/// `review.comment_add` params.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ReviewCommentAddParams {
    /// The workspace.
    pub workspace_id: WorkspaceId,
    /// The file.
    pub path: String,
    /// First line.
    pub line_start: u32,
    /// Last line.
    pub line_end: u32,
    /// The side.
    pub side: CommentSide,
    /// The text.
    pub body: String,
    /// The lines' text, quoted in the follow up.
    #[serde(default)]
    pub quoted: Vec<String>,
}

/// `review.comment_update` params.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ReviewCommentUpdateParams {
    /// The comment.
    pub comment_id: String,
    /// New text.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub body: Option<String>,
    /// New state.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub state: Option<CommentState>,
}

/// Params naming one comment.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ReviewCommentRef {
    /// The comment.
    pub comment_id: String,
}

// ---- handoff (spec 0018) ----

/// A detected app.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct HandoffApp {
    /// Its id, such as `vscode`.
    pub id: String,
    /// Its name.
    pub name: String,
    /// Its bundle path.
    pub path: String,
}

/// `handoff.apps` result.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct HandoffApps {
    /// Detected editors.
    pub editors: Vec<HandoffApp>,
    /// Detected terminals.
    pub terminals: Vec<HandoffApp>,
    /// The chosen editor's id.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub editor: Option<String>,
    /// The chosen terminal's id.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub terminal: Option<String>,
}

/// Where to open a workspace.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum HandoffTarget {
    /// Your editor.
    Editor,
    /// A terminal.
    Terminal,
}

/// `workspace.open` params.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct WorkspaceOpenParams {
    /// The workspace.
    pub workspace_id: WorkspaceId,
    /// Editor or terminal.
    pub target: HandoffTarget,
    /// A detected app's id; the chosen one when absent.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub app: Option<String>,
}

// ---- compare (spec 0019) ----

/// `workspace.pick_winner` params.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct WorkspacePickWinnerParams {
    /// The winning workspace.
    pub workspace_id: WorkspaceId,
    /// Merge commit or squash. Default merge.
    #[serde(default)]
    pub strategy: MergeStrategy,
    /// Must be true.
    #[serde(default)]
    pub confirm: bool,
}

/// `workspace.pick_winner` result.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct WorkspacePickWinnerResult {
    /// The winner, now merged.
    pub workspace: Workspace,
    /// The new commit on the base branch.
    pub commit: String,
    /// How many other workspaces were discarded.
    pub discarded: u32,
}

// ---- resume (spec 0020) ----

/// `workspace.resume_all` result.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ResumeAllResult {
    /// Workspaces resumed from their session.
    pub resumed: u32,
    /// Workspaces restarted fresh (no session to resume).
    pub restarted: u32,
    /// Workspaces that failed, with why.
    pub failed: Vec<String>,
}

// ---- queue (spec 0022) ----

/// One queued run.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct QueuedRun {
    /// The run.
    pub run_id: RunId,
    /// Its workspace.
    pub workspace_id: WorkspaceId,
    /// 1 is next.
    pub position: u32,
}

/// `queue.list` result.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct QueueListResult {
    /// Queued runs, next first.
    pub queued: Vec<QueuedRun>,
}

// ---- usage (spec 0023) ----

/// How usage totals are grouped.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum UsageGroupBy {
    /// Per task.
    Task,
    /// Per agent.
    Agent,
    /// Per project.
    Project,
    /// Per workspace.
    Workspace,
}

/// `usage.summary` params.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct UsageParams {
    /// How to group.
    pub group_by: UsageGroupBy,
    /// Only this project.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub project_id: Option<ProjectId>,
    /// Only this workspace.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub workspace_id: Option<WorkspaceId>,
    /// Only runs queued at or after this time, Unix ms.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub since: Option<i64>,
}

/// One group's totals. A token or cost field is absent when no run in the
/// group reported it: unknown, never guessed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct UsageRowInfo {
    /// The group's id.
    pub key: String,
    /// Its name.
    pub label: String,
    /// Agent runs counted.
    pub runs: u64,
    /// Runs whose agent reported its tokens.
    pub reported_runs: u64,
    /// Runs whose agent reported its cost. Some report tokens only.
    pub cost_runs: u64,
    /// How long the runs were open, ms, the time they waited included.
    pub duration_ms: i64,
    /// How long the agents worked, ms.
    pub working_ms: i64,
    /// Input tokens that didn't come from a cache.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub input_tokens: Option<u64>,
    /// Output tokens, what the agents thought included.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub output_tokens: Option<u64>,
    /// Cache read tokens.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cache_read_tokens: Option<u64>,
    /// Cache write tokens.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cache_write_tokens: Option<u64>,
    /// Cost in millionths of `currency`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cost_micros: Option<u64>,
    /// ISO 4217 currency.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub currency: Option<String>,
}

/// `usage.summary` result.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct UsageResult {
    /// Groups, costliest first.
    pub rows: Vec<UsageRowInfo>,
}

// ---- pull requests and CI (spec 0024) ----

/// One CI check.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct CiCheck {
    /// Its name.
    pub name: String,
    /// `pending`, `pass`, `fail`, `skipping` or `cancel`.
    pub status: String,
    /// The raw state, when done.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub conclusion: Option<String>,
    /// Its log or details page.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
}

/// A workspace's pull request.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct PullRequest {
    /// Its workspace.
    pub workspace_id: WorkspaceId,
    /// The remote.
    pub remote: String,
    /// The forge's number.
    pub number: i64,
    /// Its web address.
    pub url: String,
    /// Title.
    pub title: String,
    /// `open`, `merged` or `closed`.
    pub state: String,
    /// Its checks.
    pub checks: Vec<CiCheck>,
    /// Last change, Unix ms.
    pub updated_at: i64,
}

/// A git remote.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct RemoteInfo {
    /// Its name, such as `origin`.
    pub name: String,
    /// Its fetch URL.
    pub url: String,
}

/// `pr.get` result.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct PrStatus {
    /// The pull request, once created.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pull_request: Option<PullRequest>,
    /// The repository's remotes.
    pub remotes: Vec<RemoteInfo>,
    /// `gh` is installed.
    pub gh_installed: bool,
    /// `gh` is signed in.
    pub gh_signed_in: bool,
    /// Uncommitted changes in the worktree.
    pub dirty: bool,
    /// Commits on the branch since the base.
    pub commits_ahead: u32,
    /// The forge's page to open a pull request by hand, when the remote is known.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub compare_url: Option<String>,
}

/// `workspace.commit` params.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct WorkspaceCommitParams {
    /// The workspace.
    pub workspace_id: WorkspaceId,
    /// The commit message.
    pub message: String,
}

/// `workspace.commit` result.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct WorkspaceCommitResult {
    /// Anything was committed.
    pub committed: bool,
    /// The branch head after.
    pub head: String,
}

/// `pr.draft` result.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct PrDraft {
    /// A title.
    pub title: String,
    /// A description, Markdown.
    pub body: String,
    /// `agent` or `template`.
    pub source: String,
}

/// `pr.push` params.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct PrPushParams {
    /// The workspace.
    pub workspace_id: WorkspaceId,
    /// The remote; `origin` when absent.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub remote: Option<String>,
    /// Must be true.
    #[serde(default)]
    pub confirm: bool,
}

/// `pr.create` params.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct PrCreateParams {
    /// The workspace.
    pub workspace_id: WorkspaceId,
    /// Title.
    pub title: String,
    /// Description.
    pub body: String,
    /// Open it as a draft.
    #[serde(default)]
    pub draft: bool,
    /// The remote it was pushed to; `origin` when absent.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub remote: Option<String>,
}

/// `pr.fix_check` params.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct PrFixCheckParams {
    /// The workspace.
    pub workspace_id: WorkspaceId,
    /// The failing check's name.
    pub check: String,
}

/// `pr.changed` notification.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct PrChanged {
    /// The pull request as it is now.
    pub pull_request: PullRequest,
}

// ---- history (spec 0025) ----

/// `history.search` params.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct HistorySearchParams {
    /// Words to find; newest tasks when absent or empty.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub query: Option<String>,
    /// Only this project.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub project_id: Option<ProjectId>,
    /// Include archived tasks.
    #[serde(default)]
    pub include_archived: bool,
    /// Most results (default 50, at most 200).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub limit: Option<u32>,
}

/// One task found.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct TaskHitInfo {
    /// The task.
    pub task: Task,
    /// Its project's name.
    pub project_name: String,
    /// Text around the match, with `[` and `]` around matched words.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub snippet: Option<String>,
    /// Its workspaces.
    pub workspaces: u32,
    /// Those still open.
    pub open_workspaces: u32,
    /// Those that were merged. The others were discarded.
    pub merged_workspaces: u32,
}

/// `history.search` result.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct HistorySearchResult {
    /// Tasks found.
    pub hits: Vec<TaskHitInfo>,
}

/// Params naming one task.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct TaskRef {
    /// The task.
    pub task_id: TaskId,
}

/// `task.delete` params.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct TaskDeleteParams {
    /// The task.
    pub task_id: TaskId,
    /// Must be true.
    #[serde(default)]
    pub confirm: bool,
}

// ---- templates (spec 0026) ----

/// A saved prompt.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct PromptTemplate {
    /// Its id.
    pub id: String,
    /// Its project.
    pub project_id: ProjectId,
    /// Its name.
    pub name: String,
    /// The prompt with `{{variables}}`.
    pub body: String,
    /// Variable names, in order of first use.
    pub variables: Vec<String>,
    /// Changed, Unix ms.
    pub updated_at: i64,
}

/// `template.list` params.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct TemplateListParams {
    /// Only this project; every project when absent.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub project_id: Option<ProjectId>,
}

/// `template.list` result.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct TemplateListResult {
    /// Templates, by name.
    pub templates: Vec<PromptTemplate>,
}

/// `template.save` params.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct TemplateSaveParams {
    /// The project.
    pub project_id: ProjectId,
    /// The template to update; a new one when absent.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub template_id: Option<String>,
    /// Its name.
    pub name: String,
    /// The prompt.
    pub body: String,
}

/// Params naming one template.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct TemplateRef {
    /// The template.
    pub template_id: String,
}

// ---- extensions (spec 0027) ----

/// An MCP server or plugin.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct ExtensionInfo {
    /// Its id.
    pub id: String,
    /// Its project.
    pub project_id: ProjectId,
    /// `mcp_server` or `plugin`.
    pub kind: String,
    /// Its name.
    pub name: String,
    /// Its config.
    pub config: serde_json::Value,
    /// Given to agents.
    pub enabled: bool,
}

/// `extension.list` result.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct ExtensionListResult {
    /// Extensions, by kind and name.
    pub extensions: Vec<ExtensionInfo>,
}

/// `extension.save` params.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct ExtensionSaveParams {
    /// The project.
    pub project_id: ProjectId,
    /// The extension to update; a new one when absent.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub extension_id: Option<String>,
    /// `mcp_server` or `plugin`.
    pub kind: String,
    /// Its name.
    pub name: String,
    /// Its config.
    pub config: serde_json::Value,
    /// Given to agents.
    pub enabled: bool,
}

/// Params naming one extension.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ExtensionRef {
    /// The extension.
    pub extension_id: String,
}

// ---- agent control (spec 0028) ----

/// `agentctl.create` params.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct AgentCtlCreateParams {
    /// The calling run's signal token.
    pub token: String,
    /// The new task's prompt.
    pub prompt: String,
    /// Its title.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    /// The agent to run it; the caller's agent when absent.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub agent_id: Option<String>,
    /// The ref to branch from; the project's base branch when absent.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub base_ref: Option<String>,
}

/// `agentctl.list` params.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct AgentCtlToken {
    /// The calling run's signal token.
    pub token: String,
}

/// `agentctl.status` and `agentctl.close` params.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct AgentCtlWorkspace {
    /// The calling run's signal token.
    pub token: String,
    /// A workspace the caller created.
    pub workspace_id: WorkspaceId,
}

/// `agentctl.follow_up` params.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct AgentCtlFollowUp {
    /// The calling run's signal token.
    pub token: String,
    /// A workspace the caller created.
    pub workspace_id: WorkspaceId,
    /// What to tell its agent.
    pub text: String,
}

/// A workspace as an agent sees it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct AgentCtlWorkspaceInfo {
    /// The workspace.
    pub workspace_id: WorkspaceId,
    /// Its task's title.
    pub title: String,
    /// Its agent.
    pub agent_id: String,
    /// Its branch.
    pub branch: String,
    /// Its status.
    pub status: DisplayStatus,
    /// Files changed against its base, when it is open.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub files_changed: Option<u32>,
    /// The agent's last message, when it reported one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_message: Option<String>,
}

/// `agentctl.list` result.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct AgentCtlList {
    /// Workspaces the caller created.
    pub workspaces: Vec<AgentCtlWorkspaceInfo>,
}

/// Register every type in this module with the schema generator.
pub(crate) fn register(generator: &mut schemars::SchemaGenerator) {
    generator.subschema_for::<SettingGetParams>();
    generator.subschema_for::<SettingValue>();
    generator.subschema_for::<SettingSetParams>();
    generator.subschema_for::<Project>();
    generator.subschema_for::<ProjectAddParams>();
    generator.subschema_for::<ProjectInit>();
    generator.subschema_for::<ProjectInspectParams>();
    generator.subschema_for::<ProjectInspectResult>();
    generator.subschema_for::<ProjectInitPreview>();
    generator.subschema_for::<IgnoreSuggestion>();
    generator.subschema_for::<ProjectResult>();
    generator.subschema_for::<ProjectListParams>();
    generator.subschema_for::<ProjectListResult>();
    generator.subschema_for::<ProjectRef>();
    generator.subschema_for::<ProjectBranchesResult>();
    generator.subschema_for::<ProjectChanged>();
    generator.subschema_for::<Task>();
    generator.subschema_for::<TaskAgent>();
    generator.subschema_for::<TaskCreateParams>();
    generator.subschema_for::<TaskCreateResult>();
    generator.subschema_for::<DisplayStatus>();
    generator.subschema_for::<RunSummary>();
    generator.subschema_for::<Workspace>();
    generator.subschema_for::<WorkspaceListParams>();
    generator.subschema_for::<WorkspaceListResult>();
    generator.subschema_for::<WorkspaceRef>();
    generator.subschema_for::<WorkspaceDetail>();
    generator.subschema_for::<WorkspaceResult>();
    generator.subschema_for::<DiffChange>();
    generator.subschema_for::<DiffLineKind>();
    generator.subschema_for::<DiffLine>();
    generator.subschema_for::<DiffHunk>();
    generator.subschema_for::<DiffFile>();
    generator.subschema_for::<WorkspaceDiff>();
    generator.subschema_for::<MergeStrategy>();
    generator.subschema_for::<WorkspaceMergeParams>();
    generator.subschema_for::<WorkspaceMergeResult>();
    generator.subschema_for::<WorkspaceDiscardParams>();
    generator.subschema_for::<WorkspaceFollowUpParams>();
    generator.subschema_for::<WorkspaceFollowUpResult>();
    generator.subschema_for::<MergeConflictData>();
    generator.subschema_for::<AttentionReason>();
    generator.subschema_for::<WorkspaceAttention>();
    generator.subschema_for::<ProjectSettingsResult>();
    generator.subschema_for::<ProjectSettingSetParams>();
    generator.subschema_for::<HostNavigate>();
    generator.subschema_for::<HostCommand>();
    generator.subschema_for::<ScriptSource>();
    generator.subschema_for::<ScriptInfo>();
    generator.subschema_for::<ScriptsResult>();
    generator.subschema_for::<WorkspaceRunScriptParams>();
    generator.subschema_for::<RunStarted>();
    generator.subschema_for::<EnvTargets>();
    generator.subschema_for::<EnvVarInfo>();
    generator.subschema_for::<EnvListResult>();
    generator.subschema_for::<EnvSetParams>();
    generator.subschema_for::<EnvDeleteParams>();
    generator.subschema_for::<AgentAddParams>();
    generator.subschema_for::<AgentUpdateParams>();
    generator.subschema_for::<AgentRef>();
    generator.subschema_for::<AgentConfigResult>();
    generator.subschema_for::<AgentModelsParams>();
    generator.subschema_for::<AgentModel>();
    generator.subschema_for::<AgentModelsResult>();
    generator.subschema_for::<GitCheck>();
    generator.subschema_for::<SystemCheck>();
    generator.subschema_for::<WorkspaceHunkParams>();
    generator.subschema_for::<WorkspaceFileParams>();
    generator.subschema_for::<WorkspaceFile>();
    generator.subschema_for::<WorkspaceFileWriteParams>();
    generator.subschema_for::<CommentSide>();
    generator.subschema_for::<CommentState>();
    generator.subschema_for::<ReviewComment>();
    generator.subschema_for::<ReviewCommentsResult>();
    generator.subschema_for::<ReviewCommentAddParams>();
    generator.subschema_for::<ReviewCommentUpdateParams>();
    generator.subschema_for::<ReviewCommentRef>();
    generator.subschema_for::<HandoffApp>();
    generator.subschema_for::<HandoffApps>();
    generator.subschema_for::<HandoffTarget>();
    generator.subschema_for::<WorkspaceOpenParams>();
    generator.subschema_for::<WorkspacePickWinnerParams>();
    generator.subschema_for::<WorkspacePickWinnerResult>();
    generator.subschema_for::<ResumeAllResult>();
    generator.subschema_for::<QueuedRun>();
    generator.subschema_for::<QueueListResult>();
    generator.subschema_for::<UsageGroupBy>();
    generator.subschema_for::<UsageParams>();
    generator.subschema_for::<UsageRowInfo>();
    generator.subschema_for::<UsageResult>();
    for_pr(generator);
}

fn for_pr(generator: &mut schemars::SchemaGenerator) {
    generator.subschema_for::<CiCheck>();
    generator.subschema_for::<RemoteInfo>();
    generator.subschema_for::<PullRequest>();
    generator.subschema_for::<PrStatus>();
    generator.subschema_for::<WorkspaceCommitParams>();
    generator.subschema_for::<WorkspaceCommitResult>();
    generator.subschema_for::<PrDraft>();
    generator.subschema_for::<PrPushParams>();
    generator.subschema_for::<PrCreateParams>();
    generator.subschema_for::<PrFixCheckParams>();
    generator.subschema_for::<PrChanged>();
    generator.subschema_for::<HistorySearchParams>();
    generator.subschema_for::<TaskHitInfo>();
    generator.subschema_for::<HistorySearchResult>();
    generator.subschema_for::<TaskRef>();
    generator.subschema_for::<TaskDeleteParams>();
    generator.subschema_for::<PromptTemplate>();
    generator.subschema_for::<TemplateListParams>();
    generator.subschema_for::<TemplateListResult>();
    generator.subschema_for::<TemplateSaveParams>();
    generator.subschema_for::<TemplateRef>();
    generator.subschema_for::<ExtensionInfo>();
    generator.subschema_for::<ExtensionListResult>();
    generator.subschema_for::<ExtensionSaveParams>();
    generator.subschema_for::<ExtensionRef>();
    generator.subschema_for::<AgentCtlCreateParams>();
    generator.subschema_for::<AgentCtlToken>();
    generator.subschema_for::<AgentCtlWorkspace>();
    generator.subschema_for::<AgentCtlFollowUp>();
    generator.subschema_for::<AgentCtlWorkspaceInfo>();
    generator.subschema_for::<AgentCtlList>();
}

#[cfg(test)]
mod tests {
    use super::is_settable_key;

    #[test]
    fn only_allowed_keys_should_be_settable() {
        assert!(is_settable_key("ui.theme"));
        assert!(is_settable_key("storage.log_cap_bytes"));
        assert!(!is_settable_key("storage.probe"));
        assert!(!is_settable_key("ui."));
        assert!(!is_settable_key(""));
    }
}
