//! The task loop use cases (spec 0007): add a project, start a task in fresh
//! worktrees, read the diff, merge or discard, follow up.
//!
//! Git is reached only through the [`Git`] port, the agent only through
//! [`AgentRuns`], storage only through `Store` and [`AppStore`]. Later
//! features plug into the launch through [`LaunchHooks`].

use std::collections::HashSet;
use std::sync::{Arc, Mutex, PoisonError};

use sy_adapter_api::PtySize;
use tokio::sync::mpsc;
use tracing::Instrument;

use crate::agents::{AgentRuns, StartError, StartRun, StoreWrites};
use crate::app_store::AppStore;
use crate::git::{
    Advance, DiffFile, FirstCommit, Git, GitError, GitErrorKind, IgnoreSuggestion, MergeTree,
    RepoInfo, Uncommitted, WorkspaceDiff, anchored_ignore, is_safe_branch, is_safe_rev,
    parse_unified_diff, short_suffix, slugify, suggest_ignores,
};
use crate::ids::{ProjectId, RunId, TaskId, WorkspaceId};
use crate::model::{
    Actor, InitialWorkspaceState, JsonValue, NewProject, NewTask, NewWorkspace, Project, RunKind,
    Task, Workspace, WorkspaceChange, WorkspaceState,
};
use crate::ports::{Clock, ListQuery, RunFilter, Store, StoreError};
use crate::turns::{Turn, Turns};

/// Most agents one task starts.
pub const MAX_AGENTS: usize = 8;
/// Longest prompt, in bytes.
pub const MAX_PROMPT_BYTES: usize = 100 * 1024;
/// Longest title, in characters.
pub const MAX_TITLE_CHARS: usize = 80;
/// Patch text a diff returns at most.
pub const MAX_DIFF_BYTES: usize = 4 * 1024 * 1024;
/// Files a diff returns at most.
pub const MAX_DIFF_FILES: usize = 2000;
/// The terminal size a run starts in when nobody looked at a terminal yet.
pub const DEFAULT_SIZE: PtySize = PtySize {
    cols: 120,
    rows: 36,
};
/// The terminal size a new run starts in: the one you look at terminals in.
pub fn start_size(agents: &AgentRuns) -> PtySize {
    agents.hub().viewed_size().unwrap_or(DEFAULT_SIZE)
}
/// The project setting holding the branch prefix.
pub const BRANCH_PREFIX_KEY: &str = "git.branch_prefix";
/// The branch prefix when the project sets none.
pub const DEFAULT_BRANCH_PREFIX: &str = "switchyard/";

/// Both stores, as the engine has them right now (storage can be recovered
/// and reopened, so the use cases never keep them).
#[derive(Clone)]
pub struct Stores {
    /// The spine store (behind the degraded write queue).
    pub store: Arc<dyn Store>,
    /// Product tables.
    pub app: Arc<dyn AppStore>,
}

/// What changed, for the engine to tell its clients.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TaskNotice {
    /// A workspace was created or changed state.
    Workspace(WorkspaceId),
    /// A project was added or changed.
    Project(ProjectId),
}

/// Where later features plug into a workspace's launch.
#[async_trait::async_trait]
pub trait LaunchHooks: Send + Sync {
    /// After the worktree exists, before it is `ready` (setup scripts,
    /// feature 13). An error fails the workspace with that reason.
    async fn prepare(&self, _stores: &Stores, _workspace: &Workspace) -> Result<(), String> {
        Ok(())
    }

    /// Adjust each agent run before it launches (environment, options,
    /// sandbox). An error fails the launch with that reason.
    async fn customize(
        &self,
        _stores: &Stores,
        _workspace: &Workspace,
        _run: &mut StartRun,
    ) -> Result<(), String> {
        Ok(())
    }

    /// Start an agent run, or queue it for later (feature 26). The default
    /// starts it now.
    async fn start(
        &self,
        agents: &Arc<AgentRuns>,
        stores: &Stores,
        run: StartRun,
    ) -> Result<RunId, StartError> {
        agents
            .start(Arc::new(StoreWrites(Arc::clone(&stores.store))), run)
            .await
    }
}

/// Hooks that do nothing extra.
pub struct NoHooks;

#[async_trait::async_trait]
impl LaunchHooks for NoHooks {}

/// Why a task use case refused or failed.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum TaskError {
    /// The path is not in a git work tree.
    #[error("{0}")]
    NotARepo(String),
    /// The repository is already a project.
    #[error("this repository is already the project {}", .0.name)]
    ProjectExists(Box<Project>),
    /// No such project.
    #[error("no such project")]
    ProjectNotFound,
    /// No such task.
    #[error("no such task")]
    TaskNotFound,
    /// No such workspace.
    #[error("no such workspace")]
    WorkspaceNotFound,
    /// The workspace is merged or discarded.
    #[error("the workspace is already {0}")]
    WorkspaceClosed(&'static str),
    /// The workspace is still being prepared.
    #[error("the workspace is still being prepared")]
    NotReady,
    /// Bad input.
    #[error("{0}")]
    Invalid(String),
    /// No adapter can launch this agent.
    #[error("{0}")]
    UnknownAgent(String),
    /// The merge would conflict in these paths.
    #[error("merging would conflict in {} files", .0.len())]
    MergeConflict(Vec<String>),
    /// The base branch is checked out with uncommitted changes that clash
    /// with the merge.
    #[error(
        "your uncommitted changes in {checkout} clash with this merge ({}); commit or move them, then merge again",
        some_paths(.paths)
    )]
    BaseDirty {
        /// The checkout.
        checkout: String,
        /// The clashing files.
        paths: Vec<String>,
    },
    /// The base branch moved during the merge.
    #[error("the base branch moved while merging; try again")]
    BaseMoved,
    /// git failed.
    #[error("git: {0}")]
    Git(GitError),
    /// Storage failed.
    #[error(transparent)]
    Store(#[from] StoreError),
    /// The agent run could not be created.
    #[error(transparent)]
    Start(#[from] StartError),
}

impl From<GitError> for TaskError {
    fn from(err: GitError) -> Self {
        match err.kind {
            GitErrorKind::NotARepo => Self::NotARepo(err.message),
            _ => Self::Git(err),
        }
    }
}

/// The first few paths of a list, for a message.
fn some_paths(paths: &[String]) -> String {
    const SHOWN: usize = 3;
    let shown = paths
        .iter()
        .take(SHOWN)
        .map(String::as_str)
        .collect::<Vec<_>>()
        .join(", ");
    match paths.len().saturating_sub(SHOWN) {
        0 => shown,
        more => format!("{shown} and {more} more"),
    }
}

/// `task.create`'s input.
#[derive(Debug, Clone)]
pub struct CreateTask {
    /// The project.
    pub project_id: ProjectId,
    /// The prompt.
    pub prompt: String,
    /// The title, or the prompt's first line.
    pub title: Option<String>,
    /// The ref to branch from, or the project's base branch.
    pub base_ref: Option<String>,
    /// One workspace per agent: (adapter id, options JSON text).
    pub agents: Vec<(String, String)>,
    /// The task it continues.
    pub parent_task_id: Option<TaskId>,
}

/// How `project.add` makes the first commit in a folder that has none, after
/// making it a repository when it isn't one.
#[derive(Debug, Clone)]
pub struct InitProject {
    /// The first commit's message, or [`FIRST_COMMIT_MESSAGE`].
    pub message: Option<String>,
    /// Add [`suggest_ignores`]' patterns to `.gitignore`.
    pub ignore_suggested: bool,
}

/// The default message of a new repository's first commit.
pub const FIRST_COMMIT_MESSAGE: &str = "Initial commit";

/// What `project.inspect` found at a path.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InspectedFolder {
    /// The repository's top level folder, or the plain folder.
    pub path: String,
    /// The base branch a project here gets by default.
    pub base_branch: String,
    /// What initializing would commit, when it isn't in a repository.
    pub init: Option<InitPreview>,
}

/// What making a repository in a plain folder would do.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InitPreview {
    /// The folder is a repository already; only its first commit is missing.
    pub existing_repo: bool,
    /// Files found, with the ones `ignores` would leave out.
    pub files: usize,
    /// Patterns worth adding to `.gitignore` first.
    pub ignores: Vec<IgnoreSuggestion>,
    /// Folders that are repositories themselves; they always stay out.
    pub nested_repos: Vec<String>,
}

/// What the task use cases are built from.
pub struct TasksDeps {
    /// The system git.
    pub git: Arc<dyn Git>,
    /// Agent runs.
    pub agents: Arc<AgentRuns>,
    /// The time source.
    pub clock: Arc<dyn Clock>,
    /// Where worktrees go.
    pub worktrees_root: String,
    /// Where change notices go.
    pub notices: mpsc::UnboundedSender<TaskNotice>,
    /// Later features' launch steps.
    pub hooks: Arc<dyn LaunchHooks>,
}

/// The task loop.
pub struct Tasks {
    git: Arc<dyn Git>,
    agents: Arc<AgentRuns>,
    clock: Arc<dyn Clock>,
    root: String,
    notices: mpsc::UnboundedSender<TaskNotice>,
    hooks: Arc<dyn LaunchHooks>,
    /// Workspaces whose preparation should stop (discarded while preparing).
    cancelled: Mutex<HashSet<WorkspaceId>>,
    turns: Turns,
}

/// Run a blocking git call off the async threads.
async fn git<T: Send + 'static>(
    git: &Arc<dyn Git>,
    f: impl FnOnce(&dyn Git) -> Result<T, GitError> + Send + 'static,
) -> Result<T, GitError> {
    let git = Arc::clone(git);
    tokio::task::spawn_blocking(move || f(git.as_ref()))
        .await
        .map_err(|e| GitError::failed(format!("git task failed: {e}")))?
}

/// Merging one workspace, as git sees it.
struct MergeJob {
    repo: String,
    /// The project's base branch.
    base: String,
    /// The workspace's branch.
    branch: String,
    worktree: String,
    squash: bool,
    /// The merge commit's message.
    message: String,
    /// The message for what the agent left uncommitted.
    leftover_message: String,
}

/// Why a merge changed nothing.
enum Blocked {
    /// These files conflict.
    Conflicts(Vec<String>),
    /// Uncommitted changes in the base branch's checkout clash with it.
    Dirty {
        checkout: String,
        paths: Vec<String>,
    },
    /// The base branch moved meanwhile.
    Moved,
    /// The base branch, named here, already has everything.
    Nothing(String),
}

impl From<Blocked> for TaskError {
    fn from(blocked: Blocked) -> Self {
        match blocked {
            Blocked::Conflicts(paths) => Self::MergeConflict(paths),
            Blocked::Dirty { checkout, paths } => Self::BaseDirty { checkout, paths },
            Blocked::Moved => Self::BaseMoved,
            Blocked::Nothing(base) => Self::Invalid(format!(
                "there is nothing to merge: {base} already has everything in this workspace"
            )),
        }
    }
}

impl MergeJob {
    fn new(
        ws: &Workspace,
        task: &Task,
        project: &Project,
        squash: bool,
        message: Option<String>,
    ) -> Self {
        let (title, branch) = (&task.title, &ws.branch);
        let message = message
            .map(|m| m.trim().to_owned())
            .filter(|m| !m.is_empty())
            .unwrap_or_else(|| {
                if squash {
                    let agent = &ws.agent_id;
                    format!("{title}\n\nSquashed from {branch} (switchyard, {agent}).")
                } else {
                    format!("Merge {branch}: {title}")
                }
            });
        Self {
            repo: project.repo_path.clone(),
            base: project.base_branch.clone(),
            branch: branch.clone(),
            worktree: ws.worktree_path.clone(),
            squash,
            message,
            leftover_message: format!("switchyard: {title}"),
        }
    }

    fn base_ref(&self) -> String {
        format!("refs/heads/{}", self.base)
    }

    fn branch_ref(&self) -> String {
        format!("refs/heads/{}", self.branch)
    }

    fn has_worktree(&self) -> bool {
        std::path::Path::new(&self.worktree).exists()
    }

    /// What stands in the way right now, with the work tree's uncommitted
    /// files counted in. Changes nothing, so the agent can work on.
    fn blocked(&self, g: &dyn Git) -> Result<Option<Blocked>, GitError> {
        let base = g.resolve_commit(&self.repo, &self.base_ref())?;
        let theirs = if self.has_worktree() {
            // The agent is in the middle of a merge of its own: committing
            // now would keep its conflict markers.
            let args = ["diff", "--name-only", "--diff-filter=U", "-z"].map(str::to_owned);
            let unmerged = g.read(&self.worktree, &args)?;
            let unmerged: Vec<String> = unmerged
                .split('\0')
                .filter(|p| !p.is_empty())
                .map(str::to_owned)
                .collect();
            if !unmerged.is_empty() {
                return Ok(Some(Blocked::Conflicts(unmerged)));
            }
            g.snapshot(&self.worktree)?
        } else {
            self.branch_ref()
        };
        let tree = match g.merge_tree(&self.repo, &base, &theirs)? {
            MergeTree::Clean { tree } => tree,
            MergeTree::Conflicts { paths } => return Ok(Some(Blocked::Conflicts(paths))),
        };
        let args = ["log", "-1", "--format=%T", &base].map(str::to_owned);
        if g.read(&self.repo, &args)?.trim() == tree {
            return Ok(Some(Blocked::Nothing(self.base.clone())));
        }
        let Some(checkout) = g.worktree_of_branch(&self.repo, &self.base)? else {
            return Ok(None);
        };
        if !g.is_dirty(&checkout)? {
            return Ok(None);
        }
        let commit = g.commit_tree(
            &self.repo,
            &tree,
            std::slice::from_ref(&base),
            &self.message,
        )?;
        let paths = g.advance_blockers(&checkout, &base, &commit)?;
        Ok((!paths.is_empty()).then_some(Blocked::Dirty { checkout, paths }))
    }

    /// Commit what the agent left, then merge. Returns the new commit.
    fn run(&self, g: &dyn Git) -> Result<Result<String, Blocked>, GitError> {
        if self.has_worktree() {
            g.commit_all(&self.worktree, &self.leftover_message)?;
        }
        let base_ref = self.base_ref();
        let old = g.resolve_commit(&self.repo, &base_ref)?;
        let head = g.resolve_commit(&self.repo, &self.branch_ref())?;
        let tree = match g.merge_tree(&self.repo, &old, &head)? {
            MergeTree::Clean { tree } => tree,
            MergeTree::Conflicts { paths } => return Ok(Err(Blocked::Conflicts(paths))),
        };
        let checkout = g.worktree_of_branch(&self.repo, &self.base)?;
        if let Some(checkout) = &checkout
            && !g.is_dirty(checkout)?
        {
            return g
                .merge_in_checkout(checkout, &self.branch, self.squash, &self.message)
                .map(Ok);
        }
        let parents = if self.squash {
            vec![old.clone()]
        } else {
            vec![old.clone(), head]
        };
        let commit = g.commit_tree(&self.repo, &tree, &parents, &self.message)?;
        let Some(checkout) = checkout else {
            let updated = g.update_ref(&self.repo, &base_ref, &commit, &old);
            return Ok(updated.map(|()| commit).map_err(|_| Blocked::Moved));
        };
        // Uncommitted changes in the checkout stay there: it only moves
        // forward to the finished merge commit.
        match g.advance_checkout(&checkout, &old, &commit) {
            Ok(Advance::Done) => Ok(Ok(commit)),
            Ok(Advance::Blocked { paths }) => Ok(Err(Blocked::Dirty { checkout, paths })),
            Err(err) => match g.resolve_commit(&self.repo, &base_ref) {
                Ok(now) if now != old => Ok(Err(Blocked::Moved)),
                _ => Err(err),
            },
        }
    }
}

/// The base branch for a repository when none is given.
fn default_base(info: &RepoInfo) -> String {
    info.origin_head
        .clone()
        .or_else(|| info.current_branch.clone())
        .unwrap_or_else(|| "main".to_owned())
}

/// A repository agents can't branch from yet.
fn no_commits(repo: &str) -> TaskError {
    TaskError::Invalid(format!(
        "{repo} has no commits yet, and agents need one to branch from; use Add project on it to make the first commit"
    ))
}

/// The preview of a folder's first commit.
fn preview_first_commit(path: String, found: Uncommitted, existing_repo: bool) -> InspectedFolder {
    InspectedFolder {
        path,
        base_branch: found.branch,
        init: Some(InitPreview {
            existing_repo,
            files: found.files.len(),
            ignores: suggest_ignores(&found.files),
            nested_repos: found.nested_repos,
        }),
    }
}

/// The first commit for these choices: everything in the folder, so tasks
/// have a commit to branch from.
fn first_commit(found: Uncommitted, branch: Option<String>, init: InitProject) -> FirstCommit {
    let gitignore = if init.ignore_suggested {
        suggest_ignores(&found.files)
            .into_iter()
            .map(|s| s.pattern)
            .collect()
    } else {
        Vec::new()
    };
    tracing::info!(files = found.files.len(), "making a first commit");
    FirstCommit {
        branch: branch.unwrap_or(found.branch),
        message: init
            .message
            .map(|m| m.trim().to_owned())
            .filter(|m| !m.is_empty())
            .unwrap_or_else(|| FIRST_COMMIT_MESSAGE.to_owned()),
        gitignore,
        exclude: found
            .nested_repos
            .iter()
            .map(|p| format!("{}/", anchored_ignore(p)))
            .collect(),
    }
}

fn store_not_found(err: StoreError, missing: TaskError) -> TaskError {
    match err {
        StoreError::NotFound => missing,
        other => TaskError::Store(other),
    }
}

/// The title for a prompt: its first non empty line, cut to 80 characters.
pub fn default_title(prompt: &str) -> String {
    let line = prompt
        .lines()
        .map(str::trim)
        .find(|l| !l.is_empty())
        .unwrap_or("Untitled task");
    cut_chars(line, MAX_TITLE_CHARS)
}

fn cut_chars(text: &str, max: usize) -> String {
    if text.chars().count() <= max {
        return text.to_owned();
    }
    let mut out: String = text.chars().take(max.saturating_sub(1)).collect();
    out.push('…');
    out
}

/// The folder name for a project under the worktrees root.
pub fn project_dir_name(project: &Project) -> String {
    let id = project.id.as_str();
    format!(
        "{}-{}",
        slugify(&project.name, 30),
        &id[id.len().saturating_sub(8)..]
    )
}

impl Tasks {
    /// Build the task loop.
    pub fn new(deps: TasksDeps) -> Arc<Self> {
        Arc::new(Self {
            git: deps.git,
            agents: deps.agents,
            clock: deps.clock,
            root: deps.worktrees_root.trim_end_matches('/').to_owned(),
            notices: deps.notices,
            hooks: deps.hooks,
            cancelled: Mutex::new(HashSet::new()),
            turns: Turns::default(),
        })
    }

    /// Wait until nothing else changes this workspace. Hold the turn while
    /// you do.
    pub async fn turn(&self, workspace: &WorkspaceId) -> Turn {
        self.turns.take(workspace.as_str()).await
    }

    /// The system git (for later features' use cases).
    pub fn git(&self) -> &Arc<dyn Git> {
        &self.git
    }

    /// The current time, Unix ms.
    pub fn now_ms(&self) -> i64 {
        self.clock.now_ms()
    }

    /// Agent runs.
    pub fn agents(&self) -> &Arc<AgentRuns> {
        &self.agents
    }

    /// Where worktrees go.
    pub fn worktrees_root(&self) -> &str {
        &self.root
    }

    /// Tell clients a workspace changed.
    pub fn notify_workspace(&self, workspace: &WorkspaceId) {
        let _ = self.notices.send(TaskNotice::Workspace(workspace.clone()));
    }

    fn notify_project(&self, project: &ProjectId) {
        let _ = self.notices.send(TaskNotice::Project(project.clone()));
    }

    // ---- projects ----

    /// Add a repository as a project (AC-1).
    pub async fn add_project(
        &self,
        stores: &Stores,
        path: &str,
        name: Option<String>,
        base_branch: Option<String>,
        init: Option<InitProject>,
    ) -> Result<Project, TaskError> {
        let path = path.trim().to_owned();
        if path.is_empty() {
            return Err(TaskError::Invalid("choose a folder".into()));
        }
        let base_branch = base_branch
            .map(|b| b.trim().to_owned())
            .filter(|b| !b.is_empty());
        if let Some(b) = base_branch.as_ref().filter(|b| !is_safe_branch(b)) {
            return Err(TaskError::Invalid(format!("{b:?} is not a branch name")));
        }
        let (lookup, branch) = (path.clone(), base_branch.clone());
        let new_repo = init.clone();
        let info = git(&self.git, move |g| match (g.repo_info(&lookup), new_repo) {
            (Err(err), Some(init)) if err.kind == GitErrorKind::NotARepo => {
                let found = g.plain_folder(&lookup)?;
                g.init_repo(&lookup, &first_commit(found, branch, init))?;
                g.repo_info(&lookup)
            }
            (found, _) => found,
        })
        .await?;
        let repo_path = info.toplevel.clone();
        let existing = stores.store.find_project_by_repo_path(&repo_path).await?;
        let mut base_branch = base_branch;
        if !info.has_commits {
            match (&existing, init) {
                // Added before its first commit: make that commit on the
                // branch the project already uses, and the project works.
                (Some(project), Some(init)) if project.archived_at.is_none() => {
                    let branch = Some(project.base_branch.clone());
                    self.commit_empty_repo(&repo_path, branch, init).await?;
                    return Ok(project.clone());
                }
                (None, Some(init)) => {
                    base_branch = Some(
                        self.commit_empty_repo(&repo_path, base_branch, init)
                            .await?,
                    );
                }
                (None, None) => return Err(no_commits(&repo_path)),
                (Some(_), _) => {}
            }
        }
        if let Some(existing) = existing {
            return Err(TaskError::ProjectExists(Box::new(existing)));
        }
        let base = base_branch.unwrap_or_else(|| default_base(&info));
        let name = name
            .map(|n| n.trim().to_owned())
            .filter(|n| !n.is_empty())
            .unwrap_or_else(|| {
                repo_path
                    .rsplit('/')
                    .find(|s| !s.is_empty())
                    .unwrap_or("project")
                    .to_owned()
            });
        let created = stores
            .store
            .create_project(
                Actor::User,
                NewProject {
                    name: cut_chars(&name, 120),
                    repo_path,
                    base_branch: base,
                },
            )
            .await
            .map_err(|e| match e {
                StoreError::ProjectExists => {
                    TaskError::Invalid("this repository is already a project".into())
                }
                other => TaskError::Store(other),
            })?
            .value;
        self.notify_project(&created.id);
        Ok(created)
    }

    /// Make a repository's first commit. Returns the branch it went on.
    async fn commit_empty_repo(
        &self,
        repo: &str,
        branch: Option<String>,
        init: InitProject,
    ) -> Result<String, TaskError> {
        let repo = repo.to_owned();
        Ok(git(&self.git, move |g| {
            let first = first_commit(g.empty_repo(&repo)?, branch, init);
            g.commit_empty_repo(&repo, &first)?;
            Ok(first.branch)
        })
        .await?)
    }

    /// What adding a project at `path` would work with. Changes nothing.
    pub async fn inspect_folder(&self, path: &str) -> Result<InspectedFolder, TaskError> {
        let path = path.trim().to_owned();
        if path.is_empty() {
            return Err(TaskError::Invalid("choose a folder".into()));
        }
        Ok(git(&self.git, move |g| match g.repo_info(&path) {
            Ok(info) if info.has_commits => Ok(InspectedFolder {
                base_branch: default_base(&info),
                path: info.toplevel,
                init: None,
            }),
            Ok(info) => {
                let found = g.empty_repo(&info.toplevel)?;
                Ok(preview_first_commit(info.toplevel, found, true))
            }
            Err(err) if err.kind == GitErrorKind::NotARepo => {
                let found = g.plain_folder(&path)?;
                Ok(preview_first_commit(path, found, false))
            }
            Err(err) => Err(err),
        })
        .await?)
    }

    /// Every project, oldest first.
    pub async fn projects(
        &self,
        stores: &Stores,
        include_archived: bool,
    ) -> Result<Vec<Project>, TaskError> {
        let mut out = Vec::new();
        let mut query = ListQuery {
            after: None,
            limit: 500,
        };
        loop {
            let page = stores
                .store
                .list_projects(include_archived, query.clone())
                .await?;
            out.extend(page.items);
            match page.next {
                Some(next) => query.after = Some(next),
                None => break,
            }
        }
        Ok(out)
    }

    /// A project, by id.
    pub async fn project(&self, stores: &Stores, id: &ProjectId) -> Result<Project, TaskError> {
        stores
            .store
            .get_project(id)
            .await
            .map_err(|e| store_not_found(e, TaskError::ProjectNotFound))
    }

    /// Archive a project (AC-2).
    pub async fn archive_project(
        &self,
        stores: &Stores,
        id: &ProjectId,
    ) -> Result<Project, TaskError> {
        let project = stores
            .store
            .archive_project(Actor::User, id)
            .await
            .map_err(|e| store_not_found(e, TaskError::ProjectNotFound))?
            .value;
        self.notify_project(id);
        Ok(project)
    }

    /// A project's branches and the main checkout's branch (AC-2).
    pub async fn branches(
        &self,
        stores: &Stores,
        id: &ProjectId,
    ) -> Result<(Vec<String>, Option<String>), TaskError> {
        let project = self.project(stores, id).await?;
        let repo = project.repo_path.clone();
        let repo2 = repo.clone();
        let branches = git(&self.git, move |g| g.branches(&repo)).await?;
        let info = git(&self.git, move |g| g.repo_info(&repo2)).await?;
        Ok((branches, info.current_branch))
    }

    // ---- tasks ----

    /// Create a task and its workspaces, answer, then prepare each workspace
    /// and start its agent in the background (AC-3, AC-4).
    pub async fn create_task(
        self: &Arc<Self>,
        stores: &Stores,
        req: CreateTask,
    ) -> Result<(Task, Vec<Workspace>), TaskError> {
        let prompt = req.prompt.trim().to_owned();
        if prompt.is_empty() {
            return Err(TaskError::Invalid("write a prompt for the agent".into()));
        }
        if prompt.len() > MAX_PROMPT_BYTES {
            return Err(TaskError::Invalid("the prompt is over 100 KiB".into()));
        }
        if req.agents.is_empty() || req.agents.len() > MAX_AGENTS {
            return Err(TaskError::Invalid(format!(
                "choose 1 to {MAX_AGENTS} agents"
            )));
        }
        for (agent_id, _) in &req.agents {
            let adapter = self
                .agents
                .adapters()
                .get(agent_id)
                .ok_or_else(|| TaskError::UnknownAgent(format!("no agent {agent_id}")))?;
            if !adapter.capabilities().launch {
                return Err(TaskError::UnknownAgent(format!(
                    "{} can't run tasks yet",
                    adapter.display_name()
                )));
            }
        }
        let project = self.project(stores, &req.project_id).await?;
        if project.archived_at.is_some() {
            return Err(TaskError::Invalid("this project is archived".into()));
        }
        let base_ref = req
            .base_ref
            .map(|b| b.trim().to_owned())
            .filter(|b| !b.is_empty())
            .unwrap_or_else(|| project.base_branch.clone());
        if !is_safe_rev(&base_ref) {
            return Err(TaskError::Invalid(format!(
                "{base_ref:?} is not a branch or commit"
            )));
        }
        let (repo, rev) = (project.repo_path.clone(), base_ref.clone());
        let found = git(&self.git, move |g| match g.resolve_commit(&repo, &rev) {
            Err(_) if !g.repo_info(&repo)?.has_commits => Ok(None),
            found => found.map(Some),
        })
        .await
        .map_err(|e| TaskError::Invalid(format!("can't find {base_ref:?}: {}", e.message)))?;
        let Some(base_commit) = found else {
            return Err(no_commits(&project.repo_path));
        };

        let title = req
            .title
            .map(|t| t.trim().to_owned())
            .filter(|t| !t.is_empty())
            .map_or_else(
                || default_title(&prompt),
                |t| cut_chars(&t, MAX_TITLE_CHARS),
            );
        let settings = stores.store.project_settings(&project.id).await?;
        let prefix = settings
            .values
            .get(BRANCH_PREFIX_KEY)
            .and_then(|v| match v {
                JsonValue::String(s) => Some(s.clone()),
                _ => None,
            })
            .filter(|p| p.is_empty() || is_safe_branch(p.trim_end_matches('/')))
            .unwrap_or_else(|| DEFAULT_BRANCH_PREFIX.to_owned());
        let slug = slugify(&title, 40);
        let project_dir = format!("{}/{}", self.root, project_dir_name(&project));
        let workspaces = req
            .agents
            .iter()
            .map(|(agent_id, options)| {
                let id = WorkspaceId::new();
                let suffix = short_suffix(id.as_str()).to_owned();
                NewWorkspace {
                    branch: format!("{prefix}{slug}-{suffix}"),
                    worktree_path: format!("{project_dir}/{slug}-{suffix}"),
                    id,
                    agent_id: agent_id.clone(),
                    agent_options: options.clone(),
                    base_commit: base_commit.clone(),
                    state: InitialWorkspaceState::Preparing,
                }
            })
            .collect();
        let (task, workspaces) = stores
            .store
            .create_task(
                Actor::User,
                NewTask {
                    project_id: project.id.clone(),
                    title,
                    prompt: prompt.clone(),
                    base_ref,
                    parent_task_id: req.parent_task_id,
                    workspaces,
                },
            )
            .await?
            .value;
        for ws in &workspaces {
            self.notify_workspace(&ws.id);
            let this = Arc::clone(self);
            let span = tracing::info_span!("prepare", workspace_id = %ws.id);
            let (stores, project, ws, prompt) =
                (stores.clone(), project.clone(), ws.clone(), prompt.clone());
            tokio::spawn(
                async move {
                    this.prepare(stores, project, ws, prompt).await;
                }
                .instrument(span),
            );
        }
        tracing::info!(task_id = %task.id, workspaces = workspaces.len(), "task created");
        Ok((task, workspaces))
    }

    fn is_cancelled(&self, ws: &WorkspaceId) -> bool {
        self.cancelled
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .contains(ws)
    }

    /// Make the worktree, run the setup steps, mark it ready, start the agent.
    async fn prepare(
        self: Arc<Self>,
        stores: Stores,
        project: Project,
        ws: Workspace,
        prompt: String,
    ) {
        let (repo, path, branch, commit) = (
            project.repo_path.clone(),
            ws.worktree_path.clone(),
            ws.branch.clone(),
            ws.base_commit.clone(),
        );
        if let Err(err) = git(&self.git, move |g| {
            g.worktree_add(&repo, &path, &branch, &commit)
        })
        .await
        {
            self.fail_preparation(
                &stores,
                &project,
                &ws,
                format!("could not create the worktree: {}", err.message),
                false,
            )
            .await;
            return;
        }
        if self.is_cancelled(&ws.id) {
            self.fail_preparation(
                &stores,
                &project,
                &ws,
                "discarded while preparing".into(),
                true,
            )
            .await;
            return;
        }
        if let Err(reason) = self.hooks.prepare(&stores, &ws).await {
            self.fail_preparation(&stores, &project, &ws, reason, true)
                .await;
            return;
        }
        let ready = match stores
            .store
            .set_workspace_state(Actor::Engine, &ws.id, WorkspaceChange::Ready)
            .await
        {
            Ok(c) => c.value,
            Err(err) => {
                // Discarded meanwhile, or storage failed: clean up the worktree.
                tracing::warn!(err = %sy_log::chain(&err), "workspace could not become ready");
                self.remove_worktree(&project, &ws, true).await;
                self.notify_workspace(&ws.id);
                return;
            }
        };
        self.notify_workspace(&ws.id);
        if let Err(err) = self.start_agent(&stores, &ready, prompt, None, None).await {
            tracing::warn!(err = %sy_log::chain(&err), "agent did not start");
        }
        self.notify_workspace(&ws.id);
    }

    /// Start an agent run in a ready workspace (also follow ups and resumes).
    pub async fn start_agent(
        &self,
        stores: &Stores,
        ws: &Workspace,
        prompt: String,
        input: Option<String>,
        resume: Option<(RunId, String)>,
    ) -> Result<RunId, TaskError> {
        let mut run = StartRun::new(ws.clone(), prompt, start_size(&self.agents));
        run.input = input;
        run.resume = resume;
        if let Err(reason) = self.hooks.customize(stores, ws, &mut run).await {
            return Err(TaskError::Invalid(reason));
        }
        let id = self.hooks.start(&self.agents, stores, run).await?;
        self.notify_workspace(&ws.id);
        Ok(id)
    }

    async fn fail_preparation(
        &self,
        stores: &Stores,
        project: &Project,
        ws: &Workspace,
        reason: String,
        worktree_made: bool,
    ) {
        let discarded_by_you = self.is_cancelled(&ws.id);
        tracing::warn!(workspace_id = %ws.id, %reason, discarded_by_you, "workspace preparation stopped");
        // Also clears a half made worktree or branch, if git left one.
        let _ = worktree_made;
        self.remove_worktree(project, ws, true).await;
        if !discarded_by_you
            && let Err(err) = stores.app.set_workspace_error(&ws.id, Some(reason)).await
        {
            tracing::warn!(err = %sy_log::chain(&err), "could not record the preparation error");
        }
        if let Err(err) = stores
            .store
            .set_workspace_state(Actor::Engine, &ws.id, WorkspaceChange::Discarded)
            .await
        {
            tracing::warn!(err = %sy_log::chain(&err), "could not discard the failed workspace");
        }
        self.cancelled
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .remove(&ws.id);
        self.notify_workspace(&ws.id);
    }

    /// Remove a workspace's worktree and maybe its branch, logging failures.
    async fn remove_worktree(&self, project: &Project, ws: &Workspace, delete_branch: bool) {
        let (repo, path) = (project.repo_path.clone(), ws.worktree_path.clone());
        if let Err(err) = git(&self.git, move |g| g.worktree_remove(&repo, &path)).await {
            tracing::warn!(err = %err.message, "could not remove the worktree");
        }
        if delete_branch {
            let (repo, branch) = (project.repo_path.clone(), ws.branch.clone());
            if let Err(err) = git(&self.git, move |g| g.branch_delete(&repo, &branch)).await {
                tracing::warn!(err = %err.message, "could not delete the branch");
            }
        }
    }

    // ---- workspaces ----

    /// A workspace with its task and project.
    pub async fn workspace(
        &self,
        stores: &Stores,
        id: &WorkspaceId,
    ) -> Result<(Workspace, Task, Project), TaskError> {
        let ws = stores
            .store
            .get_workspace(id)
            .await
            .map_err(|e| store_not_found(e, TaskError::WorkspaceNotFound))?;
        let task = stores
            .store
            .get_task(&ws.task_id)
            .await
            .map_err(|e| store_not_found(e, TaskError::TaskNotFound))?;
        let project = self.project(stores, &ws.project_id).await?;
        Ok((ws, task, project))
    }

    fn open(ws: &Workspace) -> Result<(), TaskError> {
        match ws.state {
            WorkspaceState::Ready => Ok(()),
            WorkspaceState::Preparing => Err(TaskError::NotReady),
            WorkspaceState::Merged => Err(TaskError::WorkspaceClosed("merged")),
            WorkspaceState::Discarded => Err(TaskError::WorkspaceClosed("discarded")),
        }
    }

    /// Every change in the worktree against the base commit (AC-8).
    pub async fn diff(
        &self,
        stores: &Stores,
        id: &WorkspaceId,
    ) -> Result<WorkspaceDiff, TaskError> {
        let (ws, _, project) = self.workspace(stores, id).await?;
        Self::open(&ws)?;
        let (tree, base) = (ws.worktree_path.clone(), ws.base_commit.clone());
        let repo = project.repo_path.clone();
        let branch = ws.branch.clone();
        git(&self.git, move |g| {
            workspace_diff(g, &repo, &tree, &base, &branch)
        })
        .await
        .map_err(TaskError::from)
    }

    /// Stop every live or queued run in a workspace.
    pub async fn stop_runs(&self, stores: &Stores, ws: &WorkspaceId) -> Result<(), TaskError> {
        let runs = stores
            .store
            .list_runs(
                RunFilter::Workspace(ws.clone()),
                ListQuery {
                    after: None,
                    limit: 500,
                },
            )
            .await?;
        let writes = StoreWrites(Arc::clone(&stores.store));
        for run in runs
            .items
            .iter()
            .filter(|r| r.status.is_live() || r.status == crate::model::RunStatus::Queued)
        {
            if let Err(err) = self.agents.stop(&writes, &run.id).await {
                tracing::warn!(run_id = %run.id, err = %err, "could not stop a run");
            }
        }
        Ok(())
    }

    /// Merge a workspace into its project's base branch (AC-9). One that
    /// can't succeed changes nothing and leaves the agent running (spec 0032,
    /// AC-16): it is tried in memory first.
    pub async fn merge(
        &self,
        stores: &Stores,
        id: &WorkspaceId,
        squash: bool,
        message: Option<String>,
        delete_branch: bool,
    ) -> Result<(Workspace, String), TaskError> {
        let _turn = self.turn(id).await;
        let (ws, task, project) = self.workspace(stores, id).await?;
        Self::open(&ws)?;
        // Two merges into one base branch would each undo the other's checks.
        let _base = self.turns.take(project.id.as_str()).await;
        let job = Arc::new(MergeJob::new(&ws, &task, &project, squash, message));
        let check = Arc::clone(&job);
        if let Some(blocked) = git(&self.git, move |g| check.blocked(g)).await? {
            return Err(blocked.into());
        }
        self.stop_runs(stores, id).await?;
        let commit = git(&self.git, move |g| job.run(g)).await??;
        self.remove_worktree(&project, &ws, delete_branch).await;
        let merged = stores
            .store
            .set_workspace_state(
                Actor::User,
                id,
                WorkspaceChange::Merged {
                    commit: commit.clone(),
                },
            )
            .await?
            .value;
        self.notify_workspace(id);
        tracing::info!(workspace_id = %id, squash, "workspace merged");
        Ok((merged, commit))
    }

    /// Merge one workspace of a comparison and discard the others (spec 0019, AC-3).
    pub async fn pick_winner(
        &self,
        stores: &Stores,
        id: &WorkspaceId,
        squash: bool,
    ) -> Result<(Workspace, String, usize), TaskError> {
        let (ws, task, _) = self.workspace(stores, id).await?;
        Self::open(&ws)?;
        let siblings = stores
            .store
            .list_workspaces(
                &task.id,
                ListQuery {
                    after: None,
                    limit: 500,
                },
            )
            .await?
            .items;
        if siblings.len() < crate::model::MIN_COMPARISON {
            return Err(TaskError::Invalid(
                "only a task with two or more workspaces has a winner".into(),
            ));
        }
        // Merge first: a failed merge must leave every workspace as it was.
        let (merged, commit) = self.merge(stores, id, squash, None, true).await?;
        if let Err(err) = stores
            .store
            .set_workspace_outcome(Actor::User, id, crate::model::WorkspaceOutcome::Winner)
            .await
        {
            tracing::warn!(err = %sy_log::chain(&err), "could not mark the winner");
        }
        let mut discarded = 0;
        for other in siblings.iter().filter(|w| w.id != *id) {
            let _ = stores
                .store
                .set_workspace_outcome(
                    Actor::User,
                    &other.id,
                    crate::model::WorkspaceOutcome::NotChosen,
                )
                .await;
            if matches!(
                other.state,
                WorkspaceState::Ready | WorkspaceState::Preparing
            ) {
                match self.discard(stores, &other.id, true).await {
                    Ok(_) => discarded += 1,
                    Err(err) => {
                        tracing::warn!(workspace_id = %other.id, err = %err, "could not discard a losing workspace")
                    }
                }
            }
            self.notify_workspace(&other.id);
        }
        self.notify_workspace(id);
        Ok((merged, commit, discarded))
    }

    /// Discard a workspace: stop its runs, remove the worktree and maybe the
    /// branch (AC-10).
    pub async fn discard(
        &self,
        stores: &Stores,
        id: &WorkspaceId,
        delete_branch: bool,
    ) -> Result<Workspace, TaskError> {
        let _turn = self.turn(id).await;
        let (ws, _, project) = self.workspace(stores, id).await?;
        match ws.state {
            WorkspaceState::Merged => return Err(TaskError::WorkspaceClosed("merged")),
            WorkspaceState::Discarded => return Err(TaskError::WorkspaceClosed("discarded")),
            WorkspaceState::Preparing => {
                self.cancelled
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .insert(id.clone());
            }
            WorkspaceState::Ready => {}
        }
        self.stop_runs(stores, id).await?;
        self.remove_worktree(&project, &ws, delete_branch).await;
        let discarded = stores
            .store
            .set_workspace_state(Actor::User, id, WorkspaceChange::Discarded)
            .await?
            .value;
        self.notify_workspace(id);
        tracing::info!(workspace_id = %id, "workspace discarded");
        Ok(discarded)
    }

    /// Tell the agent something: type it into the live run, or start a new
    /// run that resumes the last session (AC-12). Returns the run and whether
    /// it is new.
    pub async fn follow_up(
        &self,
        stores: &Stores,
        id: &WorkspaceId,
        text: String,
    ) -> Result<(RunId, bool), TaskError> {
        let text = text.trim_end().to_owned();
        if text.trim().is_empty() {
            return Err(TaskError::Invalid("write something for the agent".into()));
        }
        if text.len() > MAX_PROMPT_BYTES {
            return Err(TaskError::Invalid("the message is over 100 KiB".into()));
        }
        let _turn = self.turn(id).await;
        let (ws, _, _) = self.workspace(stores, id).await?;
        Self::open(&ws)?;
        let runs = stores
            .store
            .list_runs(
                RunFilter::Workspace(id.clone()),
                ListQuery {
                    after: None,
                    limit: 500,
                },
            )
            .await?
            .items;
        let agent_runs: Vec<_> = runs.iter().filter(|r| r.kind == RunKind::Agent).collect();
        if let Some(live) = agent_runs.iter().rev().find(|r| r.status.is_live()) {
            self.agents
                .message(&live.id, text)
                .await
                .map_err(|e| TaskError::Invalid(e.to_string()))?;
            return Ok((live.id.clone(), false));
        }
        let resume = agent_runs
            .iter()
            .rev()
            .find_map(|r| r.agent_session_ref.clone().map(|s| (r.id.clone(), s)));
        let supports_resume = self
            .agents
            .adapters()
            .get(&ws.agent_id)
            .is_some_and(|a| a.capabilities().resume);
        let resume = resume.filter(|_| supports_resume);
        let run = self
            .start_agent(stores, &ws, text.clone(), Some(text), resume)
            .await?;
        Ok((run, true))
    }
}

/// The prompt a resumed run continues with (spec 0020, AC-2).
pub const RESUME_PROMPT: &str = "Continue where you left off.";

impl Tasks {
    /// Resume the newest agent session in a workspace (spec 0020, AC-2).
    pub async fn resume(&self, stores: &Stores, id: &WorkspaceId) -> Result<RunId, TaskError> {
        let _turn = self.turn(id).await;
        let (ws, _, _) = self.workspace(stores, id).await?;
        Self::open(&ws)?;
        let runs = stores
            .store
            .list_runs(
                RunFilter::Workspace(id.clone()),
                ListQuery {
                    after: None,
                    limit: 500,
                },
            )
            .await?
            .items;
        let agent_runs: Vec<_> = runs.iter().filter(|r| r.kind == RunKind::Agent).collect();
        if agent_runs.iter().any(|r| r.status.is_live()) {
            return Err(TaskError::Invalid("the agent is still running".into()));
        }
        let supports = self
            .agents
            .adapters()
            .get(&ws.agent_id)
            .is_some_and(|a| a.capabilities().resume);
        if !supports {
            return Err(TaskError::Invalid(
                "this agent can't resume a session; restart it instead".into(),
            ));
        }
        let (run, session) = agent_runs
            .iter()
            .rev()
            .find_map(|r| r.agent_session_ref.clone().map(|s| (r.id.clone(), s)))
            .ok_or_else(|| {
                TaskError::Invalid(
                    "the agent reported no session to resume; restart it instead".into(),
                )
            })?;
        self.start_agent(
            stores,
            &ws,
            RESUME_PROMPT.to_owned(),
            None,
            Some((run, session)),
        )
        .await
    }

    /// Stop any live agent run and start a fresh one with the task's prompt
    /// (spec 0020, AC-2).
    pub async fn restart(&self, stores: &Stores, id: &WorkspaceId) -> Result<RunId, TaskError> {
        let _turn = self.turn(id).await;
        let (ws, task, _) = self.workspace(stores, id).await?;
        Self::open(&ws)?;
        let runs = stores
            .store
            .list_runs(
                RunFilter::Workspace(id.clone()),
                ListQuery {
                    after: None,
                    limit: 500,
                },
            )
            .await?
            .items;
        let writes = StoreWrites(Arc::clone(&stores.store));
        for run in runs.iter().filter(|r| {
            r.kind == RunKind::Agent
                && (r.status.is_live() || r.status == crate::model::RunStatus::Queued)
        }) {
            let _ = self.agents.stop(&writes, &run.id).await;
        }
        // The stop's end sequence must finish before a new agent run may start.
        for _ in 0..80 {
            let live = stores
                .store
                .list_runs(
                    RunFilter::Workspace(id.clone()),
                    ListQuery {
                        after: None,
                        limit: 500,
                    },
                )
                .await?
                .items
                .iter()
                .any(|r| {
                    r.kind == RunKind::Agent
                        && (r.status.is_live() || r.status == crate::model::RunStatus::Queued)
                });
            if !live {
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(250)).await;
        }
        self.start_agent(stores, &ws, task.prompt.clone(), None, None)
            .await
    }
}

/// Build a workspace diff: tracked changes against the base, plus every
/// untracked file, with the caps (AC-8). Blocking.
pub fn workspace_diff(
    g: &dyn Git,
    repo: &str,
    worktree: &str,
    base: &str,
    branch: &str,
) -> Result<WorkspaceDiff, GitError> {
    let (patch, mut truncated) = g.diff_patch(worktree, base, MAX_DIFF_BYTES)?;
    let mut files: Vec<DiffFile> = parse_unified_diff(&patch);
    let mut budget = MAX_DIFF_BYTES.saturating_sub(patch.len());
    for path in g.untracked(worktree)? {
        if files.len() >= MAX_DIFF_FILES || budget == 0 {
            truncated = true;
            break;
        }
        let text = g.untracked_patch(worktree, &path, budget)?;
        budget = budget.saturating_sub(text.len());
        let mut parsed = parse_unified_diff(&text);
        for f in &mut parsed {
            f.untracked = true;
            if f.path.is_empty() {
                f.path.clone_from(&path);
            }
        }
        files.extend(parsed);
    }
    if files.len() > MAX_DIFF_FILES {
        files.truncate(MAX_DIFF_FILES);
        truncated = true;
    }
    files.sort_by(|a, b| a.path.cmp(&b.path));
    let head = g.head(worktree).ok();
    let ahead = g.count_ahead(repo, base, branch).unwrap_or(0);
    Ok(WorkspaceDiff {
        base_commit: base.to_owned(),
        head_commit: head,
        commits_ahead: ahead,
        files,
        truncated,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn titles_should_come_from_the_first_line() {
        assert_eq!(default_title("\n  Fix login\nmore"), "Fix login");
        assert_eq!(default_title(&"x".repeat(100)).chars().count(), 80);
    }
}
