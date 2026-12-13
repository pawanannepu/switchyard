//! How the engine customises each workspace launch: project defaults for
//! the agent's options (spec 0011), the sandbox policy (spec 0010), setup
//! and run scripts (spec 0012), the workspace environment and project
//! variables and secrets (spec 0013), and the queue (spec 0022).

use std::sync::Arc;
use std::time::Duration;

use serde_json::{Value, json};
use sy_core::agents::ports::{LoginEnv, Sandbox};
use sy_core::agents::{AgentRuns, SandboxPolicy, StartError, StartRun, StoreWrites};
use sy_core::git::Git;
use sy_core::ids::RunId;
use sy_core::model::{JsonValue, Project, RunKind, RunStatus, Workspace};
use sy_core::ports::{ListQuery, RunFilter};
use sy_core::scripts::{self, ProjectScripts, REPO_CONFIG, ScriptAdapter, ScriptDef};
use sy_core::tasks::{LaunchHooks, Stores, start_size};

/// The OS sandbox for agent processes, where there is one (spec 0010).
pub fn sandbox() -> Option<Arc<dyn Sandbox>> {
    if let Some(s) = sy_infra::sandbox::MacSandbox::detect() {
        return Some(Arc::new(s));
    }
    sy_infra::sandbox::BwrapSandbox::detect().map(|s| Arc::new(s) as Arc<dyn Sandbox>)
}

/// Agent config and cache dirs under your home, writable in the sandbox.
const AGENT_HOME_DIRS: &[&str] = &[
    ".claude",
    ".codex",
    ".gemini",
    ".config",
    ".local",
    ".cache",
    ".npm",
    ".bun",
    ".pnpm-store",
    ".yarn",
    ".cargo/registry",
    ".cargo/git",
    ".rustup/tmp",
    "go/pkg",
    ".gradle",
    ".m2",
    ".opencode",
    ".switchyard/worktrees",
];

/// Agents that confine their own commands with the OS sandbox, which can't
/// nest: the engine doesn't wrap them in its outer sandbox (spec 0014).
const SELF_SANDBOXED: &[&str] = &["codex"];

/// The permission modes a project may default to (spec 0011, AC-4).
const PERMISSION_MODES: &[&str] = &["default", "acceptEdits", "plan", "bypassPermissions"];

/// Setup scripts get this long unless `scripts.setup_timeout_ms` says otherwise.
const SETUP_TIMEOUT: Duration = Duration::from_secs(20 * 60);
/// Largest repository config file read.
const REPO_CONFIG_BYTES: u64 = 256 * 1024;

/// Which runs a project variable reaches (spec 0013).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EnvTarget {
    /// Agent runs.
    Agents,
    /// Setup and run scripts.
    Scripts,
}

/// A project setting as a JSON value, if set.
pub fn project_value(
    values: &std::collections::BTreeMap<String, JsonValue>,
    key: &str,
) -> Option<Value> {
    values.get(key).map(crate::wire::json)
}

/// Fill in what the task didn't set from the project's defaults: the
/// permission mode and where approvals are answered (spec 0011, AC-4).
pub fn apply_project_defaults(
    options: &mut Value,
    values: &std::collections::BTreeMap<String, JsonValue>,
) {
    let Some(map) = options.as_object_mut() else {
        return;
    };
    if !map.contains_key("permission_mode")
        && let Some(JsonValue::String(mode)) = values.get("approvals.default_mode")
        && PERMISSION_MODES.contains(&mode.as_str())
    {
        map.insert("permission_mode".into(), Value::String(mode.clone()));
    }
    if !map.contains_key("approvals") {
        let route = match values.get("approvals.route") {
            Some(JsonValue::String(r)) if r == "terminal" => "terminal",
            _ => "inbox",
        };
        map.insert("approvals".into(), Value::String(route.into()));
    }
}

/// The switchyard MCP server for agent managed workspaces (spec 0028); the
/// adapter fills in this run's socket and token at launch.
fn add_switchyard_server(options: &mut Value, helper: &str) {
    let Some(map) = options.as_object_mut() else {
        return;
    };
    let servers = map.entry("mcp_servers").or_insert_with(|| json!({}));
    if let Some(servers) = servers.as_object_mut() {
        servers.insert(
            "switchyard".into(),
            json!({
                "type": "stdio",
                "command": helper,
                "args": [],
                "env": {
                    "SWITCHYARD_SIGNAL_SOCKET": sy_adapter_api::SIGNAL_SOCKET_PLACEHOLDER,
                    "SWITCHYARD_SIGNAL_TOKEN": sy_adapter_api::SIGNAL_TOKEN_PLACEHOLDER,
                },
            }),
        );
    }
}

/// A stable port hint for a workspace: 4100 to 13090, step 10 (spec 0012, AC-5).
pub fn workspace_port(id: &str) -> u32 {
    let hash = id.bytes().fold(2_166_136_261_u32, |h, b| {
        (h ^ u32::from(b)).wrapping_mul(16_777_619)
    });
    4100 + (hash % 900) * 10
}

/// The engine's launch steps.
pub struct EngineHooks {
    git: Arc<dyn Git>,
    sandboxed: bool,
    agents: Arc<AgentRuns>,
    login: Arc<dyn LoginEnv>,
    env: Arc<dyn crate::envvars::EnvSource>,
    /// `sy-mcp`'s absolute path (spec 0028).
    mcp_helper: String,
}

impl EngineHooks {
    /// The engine's launch hooks.
    pub fn new(
        git: Arc<dyn Git>,
        sandboxed: bool,
        agents: Arc<AgentRuns>,
        login: Arc<dyn LoginEnv>,
        env: Arc<dyn crate::envvars::EnvSource>,
        mcp_helper: String,
    ) -> Arc<Self> {
        Arc::new(Self {
            git,
            sandboxed,
            agents,
            login,
            env,
            mcp_helper,
        })
    }

    async fn project(&self, stores: &Stores, ws: &Workspace) -> Result<Project, String> {
        stores
            .store
            .get_project(&ws.project_id)
            .await
            .map_err(|e| format!("could not read the project: {e}"))
    }

    async fn settings(
        &self,
        stores: &Stores,
        ws: &Workspace,
    ) -> Result<std::collections::BTreeMap<String, JsonValue>, String> {
        Ok(stores
            .store
            .project_settings(&ws.project_id)
            .await
            .map_err(|e| format!("could not read project settings: {e}"))?
            .values)
    }

    async fn sandbox_policy(
        &self,
        project: &Project,
        settings: &std::collections::BTreeMap<String, JsonValue>,
        ws: &Workspace,
    ) -> Result<Option<SandboxPolicy>, String> {
        if !self.sandboxed
            || matches!(
                settings.get("sandbox.enabled"),
                Some(JsonValue::Bool(false))
            )
            || SELF_SANDBOXED.contains(&ws.agent_id.as_str())
        {
            return Ok(None);
        }
        let git = Arc::clone(&self.git);
        let repo = project.repo_path.clone();
        let common = tokio::task::spawn_blocking(move || git.common_dir(&repo))
            .await
            .map_err(|e| e.to_string())?
            .unwrap_or_else(|_| format!("{}/.git", project.repo_path));
        let mut writable = vec![ws.worktree_path.clone(), common];
        let mut prefixes = Vec::new();
        if let Ok(home) = std::env::var("HOME") {
            writable.extend(AGENT_HOME_DIRS.iter().map(|d| format!("{home}/{d}")));
            prefixes.push(format!("{home}/.claude.json"));
        }
        if let Some(Value::Array(extra)) = project_value(settings, "sandbox.writable") {
            writable.extend(
                extra
                    .iter()
                    .filter_map(Value::as_str)
                    .filter(|p| p.starts_with('/'))
                    .map(str::to_owned),
            );
        }
        Ok(Some(SandboxPolicy {
            writable,
            writable_prefixes: prefixes,
        }))
    }

    /// The workspace variables every run gets, plus the project's variables
    /// and secrets for this target (spec 0012, AC-5; spec 0013).
    async fn environment(
        &self,
        stores: &Stores,
        project: &Project,
        ws: &Workspace,
        target: EnvTarget,
    ) -> Result<Vec<(String, String)>, String> {
        let mut env = vec![
            ("SWITCHYARD_WORKSPACE_ID".to_owned(), ws.id.to_string()),
            ("SWITCHYARD_BRANCH".to_owned(), ws.branch.clone()),
            ("SWITCHYARD_ROOT_PATH".to_owned(), project.repo_path.clone()),
            (
                "SWITCHYARD_PORT".to_owned(),
                workspace_port(ws.id.as_str()).to_string(),
            ),
        ];
        env.extend(self.env.variables(stores, &project.id, target).await?);
        Ok(env)
    }

    /// Your login shell (absolute), for scripts.
    async fn shell(&self) -> String {
        let login = self.login.snapshot().await;
        login
            .get("SHELL")
            .filter(|s| s.starts_with('/') && std::path::Path::new(s).is_file())
            .map(str::to_owned)
            .or_else(|| {
                ["/bin/zsh", "/bin/bash", "/bin/sh"]
                    .iter()
                    .find(|p| std::path::Path::new(p).is_file())
                    .map(|p| (*p).to_owned())
            })
            .unwrap_or_else(|| "/bin/sh".to_owned())
    }

    /// A project's scripts as a worktree (or the main checkout) sees them.
    pub async fn scripts(
        &self,
        stores: &Stores,
        project: &Project,
        dir: &str,
    ) -> Result<ProjectScripts, String> {
        let settings = stores
            .store
            .project_settings(&project.id)
            .await
            .map_err(|e| format!("could not read project settings: {e}"))?
            .values;
        let path = std::path::Path::new(dir).join(REPO_CONFIG);
        let repo = tokio::task::spawn_blocking(move || match std::fs::metadata(&path) {
            Ok(meta) if meta.is_file() && meta.len() <= REPO_CONFIG_BYTES => {
                std::fs::read_to_string(&path).ok()
            }
            _ => None,
        })
        .await
        .ok()
        .flatten();
        Ok(scripts::resolve(&settings, repo.as_deref()))
    }

    /// Start one script as a run in a workspace.
    pub async fn start_script(
        &self,
        stores: &Stores,
        ws: &Workspace,
        kind: RunKind,
        script: &ScriptDef,
    ) -> Result<RunId, String> {
        let project = self.project(stores, ws).await?;
        let settings = self.settings(stores, ws).await?;
        let size = start_size(&self.agents);
        let mut run = StartRun::new(ws.clone(), script.command.clone(), size);
        run.kind = kind;
        run.input = Some(script.name.clone());
        run.options = Some(json!({}));
        run.adapter = Some(Arc::new(ScriptAdapter::new(self.shell().await)));
        run.sandbox = self.sandbox_policy(&project, &settings, ws).await?;
        run.extra_env = self
            .environment(stores, &project, ws, EnvTarget::Scripts)
            .await?;
        self.agents
            .start(Arc::new(StoreWrites(Arc::clone(&stores.store))), run)
            .await
            .map_err(|e| e.to_string())
    }

    /// Wait for a run to end, stopping it after `timeout`.
    async fn wait_for_end(
        &self,
        stores: &Stores,
        run: &RunId,
        timeout: Duration,
    ) -> Result<sy_core::model::Run, String> {
        let deadline = tokio::time::Instant::now() + timeout;
        loop {
            let row = stores
                .store
                .get_run(run)
                .await
                .map_err(|e| format!("could not read the setup run: {e}"))?;
            if row.status.is_terminal() {
                return Ok(row);
            }
            if tokio::time::Instant::now() >= deadline {
                let _ = self
                    .agents
                    .stop(&StoreWrites(Arc::clone(&stores.store)), run)
                    .await;
                return Err("timed out".to_owned());
            }
            tokio::time::sleep(Duration::from_millis(250)).await;
        }
    }

    /// The live run of a run script in a workspace, if any.
    pub async fn live_script_run(
        &self,
        stores: &Stores,
        ws: &Workspace,
        name: &str,
    ) -> Option<RunId> {
        let runs = stores
            .store
            .list_runs(
                RunFilter::Workspace(ws.id.clone()),
                ListQuery {
                    after: None,
                    limit: 500,
                },
            )
            .await
            .ok()?;
        runs.items
            .iter()
            .rev()
            .find(|r| {
                r.kind == RunKind::RunScript
                    && r.input.as_deref() == Some(name)
                    && (r.status.is_live() || r.status == RunStatus::Queued)
            })
            .map(|r| r.id.clone())
    }
}

#[async_trait::async_trait]
impl LaunchHooks for EngineHooks {
    async fn prepare(&self, stores: &Stores, workspace: &Workspace) -> Result<(), String> {
        let project = self.project(stores, workspace).await?;
        let scripts = self
            .scripts(stores, &project, &workspace.worktree_path)
            .await?;
        let settings = self.settings(stores, workspace).await?;
        let timeout = settings
            .get("scripts.setup_timeout_ms")
            .and_then(JsonValue::as_u64)
            .map_or(SETUP_TIMEOUT, Duration::from_millis);
        for script in &scripts.setup {
            let run = self
                .start_script(stores, workspace, RunKind::Setup, script)
                .await?;
            let ended = self
                .wait_for_end(stores, &run, timeout)
                .await
                .map_err(|why| format!("Setup script {} {why}", script.name))?;
            if ended.status != RunStatus::Finished {
                let detail = ended
                    .exit_code
                    .map_or_else(|| ended.status.as_str().to_owned(), |c| format!("exit {c}"));
                return Err(format!(
                    "Setup script {} failed ({detail}); its output is in the Terminal tab",
                    script.name
                ));
            }
        }
        Ok(())
    }

    async fn customize(
        &self,
        stores: &Stores,
        workspace: &Workspace,
        run: &mut StartRun,
    ) -> Result<(), String> {
        let mut options: Value = serde_json::from_str(&workspace.agent_options)
            .map_err(|e| format!("agent options are not valid JSON: {e}"))?;
        let project = self.project(stores, workspace).await?;
        let settings = self.settings(stores, workspace).await?;
        apply_project_defaults(&mut options, &settings);
        let env = self
            .environment(stores, &project, workspace, EnvTarget::Agents)
            .await?;
        crate::extensions::apply(stores, &project, &env, &mut options).await?;
        if matches!(
            settings.get("agent.workspace_control"),
            Some(JsonValue::Bool(true))
        ) {
            add_switchyard_server(&mut options, &self.mcp_helper);
        }
        run.options = Some(options);
        run.sandbox = self.sandbox_policy(&project, &settings, workspace).await?;
        run.extra_env = env;
        Ok(())
    }

    async fn start(
        &self,
        agents: &Arc<AgentRuns>,
        stores: &Stores,
        run: StartRun,
    ) -> Result<RunId, StartError> {
        crate::queue::start(agents, stores, run).await
    }
}
