//! The `AppStore` port: product tables and board queries added by features 7
//! and later (spec 0007). Implemented by the same SQLite thread as `Store`,
//! but outside the degraded write queue: while storage is degraded, these
//! writes fail fast with `StoreError::Full` instead of queueing.

use crate::ids::{ApprovalId, ProjectId, RunId, TaskId, WorkspaceId};
use crate::model::{Approval, Run, Task, Workspace};
use crate::ports::StoreError;
use crate::review::{CommentState, ReviewComment, Side};

/// A decided approval with where it came from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ApprovalRecord {
    /// The approval.
    pub approval: Approval,
    /// The agent that asked.
    pub agent_id: String,
    /// Its task's title.
    pub title: String,
    /// Its project.
    pub project_id: ProjectId,
    /// The project's name.
    pub project_name: String,
}

/// Which workspaces [`AppStore::board`] returns.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct BoardQuery {
    /// Only this project.
    pub project_id: Option<ProjectId>,
    /// Only this task.
    pub task_id: Option<TaskId>,
    /// Include merged and discarded workspaces.
    pub include_closed: bool,
    /// Most rows (capped at 500).
    pub limit: u32,
}

/// One workspace with what the board shows about it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BoardRow {
    /// The workspace.
    pub workspace: Workspace,
    /// Its task.
    pub task: Task,
    /// Why its preparation failed, when it did.
    pub error: Option<String>,
    /// Its newest agent run.
    pub latest_agent_run: Option<Run>,
    /// Its newest live run of any kind.
    pub live_run_id: Option<RunId>,
    /// How many workspaces its task has.
    pub siblings: u32,
    /// When it last asked for attention you haven't seen yet (feature 10).
    pub attention_at: Option<i64>,
    /// The task's template, if any (feature 31).
    pub template_id: Option<String>,
    /// Its open pull request's CI summary: `pass`, `fail` or `pending` (spec 0024).
    pub ci: Option<String>,
    /// The workspace whose agent created its task (spec 0028).
    pub created_by: Option<WorkspaceId>,
}

/// Which runs a project variable reaches (spec 0013).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EnvTargets {
    /// Setup and run scripts.
    Scripts,
    /// Agent runs.
    Agents,
    /// Both.
    All,
}

impl EnvTargets {
    /// The column text.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Scripts => "scripts",
            Self::Agents => "agents",
            Self::All => "all",
        }
    }

    /// Parse the column text.
    pub fn parse(text: &str) -> Option<Self> {
        match text {
            "scripts" => Some(Self::Scripts),
            "agents" => Some(Self::Agents),
            "all" => Some(Self::All),
            _ => None,
        }
    }
}

/// One project variable. A secret has `secret_ref` and no `value`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EnvVar {
    /// Its id (`env_`).
    pub id: String,
    /// Its project.
    pub project_id: ProjectId,
    /// The variable name.
    pub name: String,
    /// The value, for a plain variable.
    pub value: Option<String>,
    /// The keychain account, for a secret.
    pub secret_ref: Option<String>,
    /// Which runs get it.
    pub targets: EnvTargets,
    /// Created, Unix ms.
    pub created_at: i64,
    /// Last changed, Unix ms.
    pub updated_at: i64,
}

/// How usage totals are grouped (spec 0023).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UsageGroup {
    /// Per task.
    Task,
    /// Per agent.
    Agent,
    /// Per project.
    Project,
    /// Per workspace.
    Workspace,
}

/// One group's usage totals.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UsageRow {
    /// The group's id (task, agent, project or workspace id).
    pub key: String,
    /// Its name for people.
    pub label: String,
    /// Agent runs counted.
    pub runs: u64,
    /// Runs whose agent reported its tokens.
    pub reported_runs: u64,
    /// Runs whose agent reported its cost.
    pub cost_runs: u64,
    /// Sum of run durations, ms (to now for live runs).
    pub duration_ms: i64,
    /// How much of that the agents worked, ms: not started, waiting for you
    /// and done with a turn don't count.
    pub working_ms: i64,
    /// Sums over reporting runs; `None` when none reported that field.
    pub input_tokens: Option<u64>,
    /// Output tokens.
    pub output_tokens: Option<u64>,
    /// Cache read tokens.
    pub cache_read_tokens: Option<u64>,
    /// Cache write tokens.
    pub cache_write_tokens: Option<u64>,
    /// Cost, millionths of `currency`.
    pub cost_micros: Option<u64>,
    /// The currency (the first seen; mixed currencies aren't summed across).
    pub currency: Option<String>,
}

/// A workspace's pull request (spec 0024).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PullRequestRow {
    /// Its id (`pr_`).
    pub id: String,
    /// Its workspace.
    pub workspace_id: WorkspaceId,
    /// The remote it was pushed to.
    pub remote: String,
    /// The forge's number.
    pub number: i64,
    /// Its web address.
    pub url: String,
    /// Title.
    pub title: String,
    /// Description.
    pub body: String,
    /// `open`, `merged` or `closed`.
    pub state: String,
    /// Created, Unix ms.
    pub created_at: i64,
    /// Changed, Unix ms.
    pub updated_at: i64,
}

/// One CI check.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CheckRow {
    /// Its name.
    pub name: String,
    /// `pending`, `pass`, `fail`, `skipping` or `cancel`.
    pub status: String,
    /// The raw conclusion text, when done.
    pub conclusion: Option<String>,
    /// Its log or details page.
    pub details_url: Option<String>,
}

/// One search hit (spec 0025).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TaskHit {
    /// The task.
    pub task: Task,
    /// Text around the match, with `[` and `]` around matched words.
    pub snippet: Option<String>,
    /// Its workspaces.
    pub workspaces: u32,
    /// Those still open (preparing or ready).
    pub open_workspaces: u32,
    /// Those that were merged. The others were discarded.
    pub merged_workspaces: u32,
    /// The project's name.
    pub project_name: String,
}

/// A saved prompt (spec 0026).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Template {
    /// Its id (`tpl_`).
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

/// An MCP server or plugin of a project (spec 0027).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Extension {
    /// Its id (`ext_`).
    pub id: String,
    /// Its project.
    pub project_id: ProjectId,
    /// `mcp_server` or `plugin`.
    pub kind: String,
    /// Its name.
    pub name: String,
    /// Its config, JSON text.
    pub config: String,
    /// Given to agents.
    pub enabled: bool,
}

/// Product storage beyond the spine (spec 0007 and later features).
#[async_trait::async_trait]
pub trait AppStore: Send + Sync {
    /// Workspaces for the board, newest first.
    async fn board(&self, query: BoardQuery) -> Result<Vec<BoardRow>, StoreError>;

    /// One workspace's board row.
    async fn board_row(&self, workspace: &WorkspaceId) -> Result<BoardRow, StoreError>;

    /// Record (or clear) why a workspace's preparation failed.
    async fn set_workspace_error(
        &self,
        workspace: &WorkspaceId,
        error: Option<String>,
    ) -> Result<(), StoreError>;

    /// Mark that a workspace wants attention now (feature 10).
    async fn set_attention(&self, workspace: &WorkspaceId, at: i64) -> Result<(), StoreError>;

    /// What wanted attention is over: the agent works again (spec 0032, AC-4).
    async fn clear_attention(&self, workspace: &WorkspaceId) -> Result<(), StoreError>;

    /// Decided approvals, newest decision first, of one workspace or all,
    /// from right after `before` (spec 0032, AC-15). Also says whether older
    /// ones match.
    async fn decided_approvals(
        &self,
        workspace: Option<&WorkspaceId>,
        before: Option<&ApprovalId>,
        limit: u32,
    ) -> Result<(Vec<ApprovalRecord>, bool), StoreError>;

    /// Mark a workspace's attention as seen (feature 10).
    async fn mark_seen(&self, workspace: &WorkspaceId, at: i64) -> Result<(), StoreError>;

    /// A project's variables, by name (spec 0013).
    async fn list_env(&self, project: &ProjectId) -> Result<Vec<EnvVar>, StoreError>;

    /// Create or replace a variable by name. Returns it and the variable it
    /// replaced, if any (so a replaced secret's keychain item can go).
    async fn upsert_env(
        &self,
        project: &ProjectId,
        name: &str,
        value: Option<String>,
        secret_ref: Option<String>,
        targets: EnvTargets,
    ) -> Result<(EnvVar, Option<EnvVar>), StoreError>;

    /// Delete a variable by name; returns it when it existed.
    async fn delete_env(
        &self,
        project: &ProjectId,
        name: &str,
    ) -> Result<Option<EnvVar>, StoreError>;

    /// Every generic agent: (id, config JSON text), oldest first (spec 0015).
    async fn list_generic_agents(&self) -> Result<Vec<(String, String)>, StoreError>;

    /// Create or replace a generic agent's config.
    async fn save_generic_agent(&self, id: &str, config: &str) -> Result<(), StoreError>;

    /// Delete a generic agent; returns whether it existed.
    async fn delete_generic_agent(&self, id: &str) -> Result<bool, StoreError>;

    /// A workspace's review comments, oldest first (spec 0017).
    async fn list_comments(
        &self,
        workspace: &WorkspaceId,
    ) -> Result<Vec<ReviewComment>, StoreError>;

    /// Add a draft comment.
    #[allow(clippy::too_many_arguments, reason = "one comment's fields")]
    async fn add_comment(
        &self,
        workspace: &WorkspaceId,
        path: &str,
        lines: (u32, u32),
        side: Side,
        commit: &str,
        body: &str,
    ) -> Result<ReviewComment, StoreError>;

    /// Change a comment's body or state.
    async fn update_comment(
        &self,
        id: &str,
        body: Option<String>,
        state: Option<CommentState>,
    ) -> Result<ReviewComment, StoreError>;

    /// Delete a comment; returns whether it existed.
    async fn delete_comment(&self, id: &str) -> Result<bool, StoreError>;

    /// Mark comments sent in a run.
    async fn mark_comments_sent(&self, ids: &[String], run: &RunId) -> Result<(), StoreError>;

    /// Store a run's latest usage report (spec 0023).
    async fn set_usage(
        &self,
        run: &RunId,
        usage: sy_adapter_api::UsageReport,
    ) -> Result<(), StoreError>;

    /// A project's extensions, by kind and name (spec 0027).
    async fn list_extensions(&self, project: &ProjectId) -> Result<Vec<Extension>, StoreError>;

    /// Create (empty id) or update an extension. `ProjectExists` stands for
    /// a duplicate name.
    async fn save_extension(&self, ext: Extension) -> Result<Extension, StoreError>;

    /// Delete an extension; returns whether it existed.
    async fn delete_extension(&self, id: &str) -> Result<bool, StoreError>;

    /// Templates of one project, or every project, by name (spec 0026).
    async fn list_templates(&self, project: Option<ProjectId>)
    -> Result<Vec<Template>, StoreError>;

    /// Create (no id) or update a template. `ProjectExists` stands for a
    /// duplicate name.
    async fn save_template(
        &self,
        project: &ProjectId,
        id: Option<String>,
        name: &str,
        body: &str,
        variables: &[String],
    ) -> Result<Template, StoreError>;

    /// Delete a template; returns whether it existed.
    async fn delete_template(&self, id: &str) -> Result<bool, StoreError>;

    /// Record the workspace whose agent created a task (spec 0028).
    async fn set_task_creator(
        &self,
        task: &TaskId,
        workspace: &WorkspaceId,
    ) -> Result<(), StoreError>;

    /// The workspace whose agent created a task, if an agent did.
    async fn task_creator(&self, task: &TaskId) -> Result<Option<WorkspaceId>, StoreError>;

    /// Record the template a task started from.
    async fn set_task_template(&self, task: &TaskId, template: &str) -> Result<(), StoreError>;

    /// Search tasks (spec 0025): an FTS5 query, or newest first with none.
    async fn search_tasks(
        &self,
        fts_query: Option<String>,
        project: Option<ProjectId>,
        include_archived: bool,
        limit: u32,
    ) -> Result<Vec<TaskHit>, StoreError>;

    /// Clear a task's `archived_at` (spec 0002's unarchive).
    async fn unarchive_task(&self, task: &TaskId) -> Result<(), StoreError>;

    /// Create or update a workspace's pull request (spec 0024).
    async fn save_pull_request(&self, pr: PullRequestRow) -> Result<PullRequestRow, StoreError>;

    /// A workspace's newest pull request.
    async fn pull_request(
        &self,
        workspace: &WorkspaceId,
    ) -> Result<Option<PullRequestRow>, StoreError>;

    /// Every open pull request.
    async fn open_pull_requests(&self) -> Result<Vec<PullRequestRow>, StoreError>;

    /// Replace a pull request's checks; returns whether anything changed.
    async fn replace_checks(
        &self,
        pull_request: &str,
        checks: Vec<CheckRow>,
    ) -> Result<bool, StoreError>;

    /// A pull request's checks, by name.
    async fn checks(&self, pull_request: &str) -> Result<Vec<CheckRow>, StoreError>;

    /// Usage totals of agent runs queued since `since`, grouped.
    async fn usage(
        &self,
        group: UsageGroup,
        project: Option<ProjectId>,
        workspace: Option<WorkspaceId>,
        since: i64,
    ) -> Result<Vec<UsageRow>, StoreError>;
}
