//! Commit, push, pull requests and CI checks through your own `gh` (spec 0024).

use std::sync::Arc;
use std::time::Duration;

use serde_json::Value;
use sy_core::app_store::{CheckRow, PullRequestRow};
use sy_core::model::{Project, Task, Workspace, WorkspaceState};
use sy_core::tasks::Stores;
use sy_protocol::{
    CiCheck, Empty, ErrorCode, PrChanged, PrCreateParams, PrDraft, PrFixCheckParams, PrPushParams,
    PrStatus, PullRequest, RpcError, WorkspaceCommitParams, WorkspaceCommitResult,
    WorkspaceFollowUpResult, WorkspaceRef, methods, notification_line,
};

use super::workspaces::workspace_id;
use super::{invalid, require_confirm, stores, task_error};
use crate::dispatch::{ok, params, store_error};
use crate::engine::Engine;
use crate::wire;

/// How often open pull requests are checked (AC-6).
const POLL: Duration = Duration::from_secs(60);
/// The most diff text a draft prompt carries.
const DRAFT_DIFF_BYTES: usize = 60 * 1024;
/// The most log a fix follow up carries.
const LOG_BYTES: usize = 20 * 1024;

fn internal(message: impl std::fmt::Display) -> RpcError {
    RpcError::new(ErrorCode::InternalError, message.to_string())
}

fn git_failed(message: impl std::fmt::Display) -> RpcError {
    RpcError::new(ErrorCode::GitFailed, message.to_string())
}

async fn context(
    engine: &Arc<Engine>,
    id: &sy_protocol::WorkspaceId,
) -> Result<(Stores, Workspace, Task, Project), RpcError> {
    let id = workspace_id(id)?;
    let stores = stores(engine)?;
    let (ws, task, project) = engine
        .tasks
        .workspace(&stores, &id)
        .await
        .map_err(task_error)?;
    Ok((stores, ws, task, project))
}

fn require_open(ws: &Workspace) -> Result<(), RpcError> {
    if ws.state == WorkspaceState::Ready {
        Ok(())
    } else {
        Err(RpcError::new(
            ErrorCode::WorkspaceClosed,
            "the workspace has no worktree any more",
        ))
    }
}

async fn blocking<T: Send + 'static>(
    f: impl FnOnce() -> T + Send + 'static,
) -> Result<T, RpcError> {
    tokio::task::spawn_blocking(f).await.map_err(internal)
}

/// The forge page to open a pull request by hand.
pub fn compare_url(remote_url: &str, branch: &str, base: &str) -> Option<String> {
    let trimmed = remote_url.trim_end_matches(".git");
    let path = if let Some(rest) = trimmed.strip_prefix("git@") {
        let (host, path) = rest.split_once(':')?;
        format!("https://{host}/{path}")
    } else if trimmed.starts_with("https://") {
        trimmed
            .split_once('@')
            .map_or_else(|| trimmed.to_owned(), |(_, rest)| format!("https://{rest}"))
    } else {
        return None;
    };
    if path.contains("gitlab") {
        Some(format!(
            "{path}/-/merge_requests/new?merge_request[source_branch]={branch}&merge_request[target_branch]={base}"
        ))
    } else {
        Some(format!("{path}/compare/{base}...{branch}?expand=1"))
    }
}

fn dto(row: &PullRequestRow, checks: &[CheckRow]) -> PullRequest {
    PullRequest {
        workspace_id: sy_protocol::WorkspaceId(row.workspace_id.to_string()),
        remote: row.remote.clone(),
        number: row.number,
        url: row.url.clone(),
        title: row.title.clone(),
        state: row.state.clone(),
        checks: checks
            .iter()
            .map(|c| CiCheck {
                name: c.name.clone(),
                status: c.status.clone(),
                conclusion: c.conclusion.clone(),
                url: c.details_url.clone(),
            })
            .collect(),
        updated_at: row.updated_at,
    }
}

async fn status(
    engine: &Arc<Engine>,
    stores: &Stores,
    ws: &Workspace,
    project: &Project,
) -> Result<PrStatus, RpcError> {
    let git = Arc::clone(engine.tasks.git());
    let (repo, tree, base, branch) = (
        project.repo_path.clone(),
        ws.worktree_path.clone(),
        ws.base_commit.clone(),
        ws.branch.clone(),
    );
    let open = ws.state == WorkspaceState::Ready;
    let (remotes, dirty, ahead) = blocking(move || {
        let remotes = git.remotes(&repo).unwrap_or_default();
        let dirty = open && git.is_dirty(&tree).unwrap_or(false);
        let ahead = git.count_ahead(&repo, &base, &branch).unwrap_or(0);
        (remotes, dirty, ahead)
    })
    .await?;
    let forge = Arc::clone(&engine.forge);
    let dir = project.repo_path.clone();
    let (gh_installed, gh_signed_in) = blocking(move || forge.gh_status(&dir)).await?;
    let pull_request = match stores
        .app
        .pull_request(&ws.id)
        .await
        .map_err(|e| store_error(&e))?
    {
        Some(row) => {
            let checks = stores
                .app
                .checks(&row.id)
                .await
                .map_err(|e| store_error(&e))?;
            Some(dto(&row, &checks))
        }
        None => None,
    };
    let compare_url = remotes
        .iter()
        .find(|(n, _)| n == "origin")
        .or(remotes.first())
        .and_then(|(_, url)| compare_url(url, &ws.branch, &project.base_branch));
    Ok(PrStatus {
        pull_request,
        remotes: remotes
            .into_iter()
            .map(|(name, url)| sy_protocol::RemoteInfo { name, url })
            .collect(),
        gh_installed,
        gh_signed_in,
        dirty,
        commits_ahead: ahead,
        compare_url,
    })
}

pub async fn get(engine: &Arc<Engine>, raw: Value) -> Result<Value, RpcError> {
    let p: WorkspaceRef = params(raw)?;
    let (stores, ws, _, project) = context(engine, &p.workspace_id).await?;
    ok(&status(engine, &stores, &ws, &project).await?)
}

pub async fn commit(engine: &Arc<Engine>, raw: Value) -> Result<Value, RpcError> {
    let p: WorkspaceCommitParams = params(raw)?;
    let message = p.message.trim().to_owned();
    if message.is_empty() || message.len() > 64 * 1024 {
        return Err(invalid("write a commit message"));
    }
    let _turn = engine.tasks.turn(&workspace_id(&p.workspace_id)?).await;
    let (_, ws, _, _) = context(engine, &p.workspace_id).await?;
    require_open(&ws)?;
    let git = Arc::clone(engine.tasks.git());
    let tree = ws.worktree_path.clone();
    let (committed, head) = blocking(move || -> Result<(bool, String), String> {
        let committed = git.commit_all(&tree, &message).map_err(|e| e.message)?;
        Ok((committed, git.head(&tree).map_err(|e| e.message)?))
    })
    .await?
    .map_err(git_failed)?;
    engine.tasks.notify_workspace(&ws.id);
    ok(&WorkspaceCommitResult { committed, head })
}

/// A title and description from Claude Code headless, or a template.
pub async fn draft(engine: &Arc<Engine>, raw: Value) -> Result<Value, RpcError> {
    let p: WorkspaceRef = params(raw)?;
    let (_, ws, task, _) = context(engine, &p.workspace_id).await?;
    require_open(&ws)?;
    let git = Arc::clone(engine.tasks.git());
    let (tree, base) = (ws.worktree_path.clone(), ws.base_commit.clone());
    let (log, stat, diff) = blocking(move || {
        let range = format!("{base}..HEAD");
        let log = git
            .read(&tree, &["log".into(), "--format=- %s".into(), range])
            .unwrap_or_default();
        let stat = git
            .read(&tree, &["diff".into(), "--stat".into(), base.clone()])
            .unwrap_or_default();
        let mut diff = git.read(&tree, &["diff".into(), base]).unwrap_or_default();
        if diff.len() > DRAFT_DIFF_BYTES {
            let mut end = DRAFT_DIFF_BYTES;
            while !diff.is_char_boundary(end) {
                end -= 1;
            }
            diff.truncate(end);
            diff.push_str("\n… (cut)");
        }
        (log, stat, diff)
    })
    .await?;
    let template = || PrDraft {
        title: task.title.clone(),
        body: format!(
            "## Summary\n\n{}\n\n## Changes\n\n{}\n\n```\n{}\n```\n",
            task.prompt.lines().take(8).collect::<Vec<_>>().join("\n"),
            if log.trim().is_empty() {
                "- Uncommitted changes in the worktree".to_owned()
            } else {
                log.trim().to_owned()
            },
            stat.trim()
        ),
        source: "template".into(),
    };
    if !engine.forge.has("claude") {
        return ok(&template());
    }
    let prompt = format!(
        "Write a pull request title and description for these changes.\n\
         Reply with only the title on the first line, then a blank line, then the description in Markdown \
         (a short summary, then the notable changes as a list). No preamble.\n\n\
         The task was:\n{}\n\nCommits:\n{}\n\nFiles:\n{}\n\nDiff:\n{}",
        task.prompt, log, stat, diff
    );
    let forge = Arc::clone(&engine.forge);
    let dir = ws.worktree_path.clone();
    let out = blocking(move || {
        forge.run(
            "claude",
            &[
                "-p",
                &prompt,
                "--output-format",
                "text",
                "--permission-mode",
                "plan",
            ],
            &dir,
            Duration::from_secs(120),
        )
    })
    .await?;
    match out {
        Ok(o) if o.ok() && !o.stdout.trim().is_empty() => {
            let text = o.stdout.trim();
            let (title, body) = text.split_once('\n').unwrap_or((text, ""));
            let title = title
                .trim()
                .trim_start_matches('#')
                .trim()
                .trim_start_matches("Title:")
                .trim();
            ok(&PrDraft {
                title: title.chars().take(200).collect(),
                body: body.trim().to_owned(),
                source: "agent".into(),
            })
        }
        _ => ok(&template()),
    }
}

pub async fn push(engine: &Arc<Engine>, raw: Value) -> Result<Value, RpcError> {
    let p: PrPushParams = params(raw)?;
    require_confirm(p.confirm)?;
    let (_, ws, _, project) = context(engine, &p.workspace_id).await?;
    require_open(&ws)?;
    let remote = p.remote.unwrap_or_else(|| "origin".into());
    let git = Arc::clone(engine.tasks.git());
    let (repo, tree, branch) = (
        project.repo_path.clone(),
        ws.worktree_path.clone(),
        ws.branch.clone(),
    );
    blocking(move || -> Result<(), String> {
        let remotes = git.remotes(&repo).map_err(|e| e.message)?;
        if !remotes.iter().any(|(n, _)| *n == remote) {
            return Err(format!("this repository has no remote named {remote}"));
        }
        git.push(&tree, &remote, &branch)
            .map(|_| ())
            .map_err(|e| e.message)
    })
    .await?
    .map_err(git_failed)?;
    tracing::info!(workspace_id = %ws.id, "branch pushed");
    ok(&Empty {})
}

fn state_of(text: &str) -> String {
    match text.to_ascii_uppercase().as_str() {
        "MERGED" => "merged".into(),
        "CLOSED" => "closed".into(),
        _ => "open".into(),
    }
}

pub async fn create(engine: &Arc<Engine>, raw: Value) -> Result<Value, RpcError> {
    let p: PrCreateParams = params(raw)?;
    let title = p.title.trim().to_owned();
    if title.is_empty() || title.len() > 256 || p.body.len() > 64 * 1024 {
        return Err(invalid(
            "a pull request needs a title (at most 256 bytes) and a description under 64 KiB",
        ));
    }
    let (stores, ws, _, project) = context(engine, &p.workspace_id).await?;
    require_open(&ws)?;
    let forge = Arc::clone(&engine.forge);
    let (dir, branch, base, body, draft) = (
        ws.worktree_path.clone(),
        ws.branch.clone(),
        project.base_branch.clone(),
        p.body,
        p.draft,
    );
    let view = blocking(move || -> Result<Value, String> {
        let (installed, signed_in) = forge.gh_status(&dir);
        if !installed {
            return Err("the GitHub CLI (gh) isn't installed: brew install gh".into());
        }
        if !signed_in {
            return Err("the GitHub CLI isn't signed in: run gh auth login".into());
        }
        let mut args = vec![
            "pr", "create", "--head", &branch, "--base", &base, "--title", &title, "--body", &body,
        ];
        if draft {
            args.push("--draft");
        }
        let out = forge.run("gh", &args, &dir, Duration::from_secs(90))?;
        if !out.ok() {
            return Err(out.message());
        }
        let url = out
            .stdout
            .lines()
            .rev()
            .find(|l| l.starts_with("https://"))
            .unwrap_or_default()
            .trim()
            .to_owned();
        let view = forge.run(
            "gh",
            &["pr", "view", &url, "--json", "number,url,state,title"],
            &dir,
            Duration::from_secs(30),
        )?;
        serde_json::from_str(&view.stdout).map_err(|e| format!("gh pr view: {e}"))
    })
    .await?
    .map_err(|e| RpcError::new(ErrorCode::GitFailed, e))?;
    let row = stores
        .app
        .save_pull_request(PullRequestRow {
            id: String::new(),
            workspace_id: ws.id.clone(),
            remote: p.remote.unwrap_or_else(|| "origin".into()),
            number: view.get("number").and_then(Value::as_i64).unwrap_or(0),
            url: view
                .get("url")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_owned(),
            title: view
                .get("title")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_owned(),
            body: String::new(),
            state: state_of(view.get("state").and_then(Value::as_str).unwrap_or("OPEN")),
            created_at: 0,
            updated_at: 0,
        })
        .await
        .map_err(|e| store_error(&e))?;
    refresh_one(engine, &stores, &row, &ws).await;
    engine.tasks.notify_workspace(&ws.id);
    ok(&status(engine, &stores, &ws, &project).await?)
}

/// Read a pull request's state and checks from `gh`; broadcast a change.
async fn refresh_one(engine: &Arc<Engine>, stores: &Stores, row: &PullRequestRow, ws: &Workspace) {
    let forge = Arc::clone(&engine.forge);
    let dir = if std::path::Path::new(&ws.worktree_path).is_dir() {
        ws.worktree_path.clone()
    } else {
        match stores.store.get_project(&ws.project_id).await {
            Ok(p) => p.repo_path,
            Err(_) => return,
        }
    };
    let url = row.url.clone();
    let fetched = tokio::task::spawn_blocking(move || {
        let view = forge
            .run(
                "gh",
                &["pr", "view", &url, "--json", "state,title"],
                &dir,
                Duration::from_secs(30),
            )
            .ok()
            .filter(|o| o.ok())
            .and_then(|o| serde_json::from_str::<Value>(&o.stdout).ok());
        let checks = forge
            .run(
                "gh",
                &["pr", "checks", &url, "--json", "name,state,bucket,link"],
                &dir,
                Duration::from_secs(30),
            )
            .ok()
            .and_then(|o| serde_json::from_str::<Vec<Value>>(&o.stdout).ok());
        (view, checks)
    })
    .await;
    let Ok((view, checks)) = fetched else { return };
    let mut changed = false;
    if let Some(view) = view {
        let state = state_of(view.get("state").and_then(Value::as_str).unwrap_or("OPEN"));
        let title = view
            .get("title")
            .and_then(Value::as_str)
            .unwrap_or(&row.title)
            .to_owned();
        if state != row.state || title != row.title {
            let mut next = row.clone();
            next.state = state;
            next.title = title;
            changed |= stores.app.save_pull_request(next).await.is_ok();
        }
    }
    if let Some(checks) = checks {
        let rows = checks
            .iter()
            .map(|c| CheckRow {
                name: c
                    .get("name")
                    .and_then(Value::as_str)
                    .unwrap_or("check")
                    .to_owned(),
                status: c
                    .get("bucket")
                    .and_then(Value::as_str)
                    .unwrap_or("pending")
                    .to_owned(),
                conclusion: c.get("state").and_then(Value::as_str).map(str::to_owned),
                details_url: c
                    .get("link")
                    .and_then(Value::as_str)
                    .filter(|l| l.starts_with("https://"))
                    .map(str::to_owned),
            })
            .collect();
        changed |= stores
            .app
            .replace_checks(&row.id, rows)
            .await
            .unwrap_or(false);
    }
    if changed && let Ok(Some(now)) = stores.app.pull_request(&ws.id).await {
        let checks = stores.app.checks(&now.id).await.unwrap_or_default();
        engine.broadcast(&notification_line(
            methods::PR_CHANGED,
            &PrChanged {
                pull_request: dto(&now, &checks),
            },
        ));
        engine.tasks.notify_workspace(&ws.id);
    }
}

pub async fn refresh(engine: &Arc<Engine>, raw: Value) -> Result<Value, RpcError> {
    let p: WorkspaceRef = params(raw)?;
    let (stores, ws, _, project) = context(engine, &p.workspace_id).await?;
    if let Some(row) = stores
        .app
        .pull_request(&ws.id)
        .await
        .map_err(|e| store_error(&e))?
    {
        refresh_one(engine, &stores, &row, &ws).await;
    }
    ok(&status(engine, &stores, &ws, &project).await?)
}

pub async fn fix_check(engine: &Arc<Engine>, raw: Value) -> Result<Value, RpcError> {
    let p: PrFixCheckParams = params(raw)?;
    let (stores, ws, _, _) = context(engine, &p.workspace_id).await?;
    require_open(&ws)?;
    let row = stores
        .app
        .pull_request(&ws.id)
        .await
        .map_err(|e| store_error(&e))?
        .ok_or_else(|| invalid("this workspace has no pull request"))?;
    let check = stores
        .app
        .checks(&row.id)
        .await
        .map_err(|e| store_error(&e))?
        .into_iter()
        .find(|c| c.name == p.check)
        .ok_or_else(|| invalid(format!("no check named {}", p.check)))?;
    let run_id = check
        .details_url
        .as_deref()
        .and_then(|u| u.split("/runs/").nth(1))
        .and_then(|rest| rest.split('/').next())
        .filter(|id| id.chars().all(|c| c.is_ascii_digit()))
        .map(str::to_owned);
    let log = match run_id {
        Some(id) => {
            let (forge, dir) = (Arc::clone(&engine.forge), ws.worktree_path.clone());
            blocking(move || {
                forge.run(
                    "gh",
                    &["run", "view", &id, "--log-failed"],
                    &dir,
                    Duration::from_secs(60),
                )
            })
            .await?
            .ok()
            .map(|o| o.stdout)
            .unwrap_or_default()
        }
        None => String::new(),
    };
    let tail = if log.len() > LOG_BYTES {
        let mut start = log.len() - LOG_BYTES;
        while !log.is_char_boundary(start) {
            start += 1;
        }
        format!("… (cut)\n{}", &log[start..])
    } else {
        log
    };
    let mut text = format!(
        "The CI check \"{}\" failed on the pull request ({}).",
        check.name, row.url
    );
    if tail.trim().is_empty() {
        text.push_str(" Its log wasn't available here; check the details page and fix the cause.");
    } else {
        text.push_str(&format!(
            " Here is the end of its log:\n\n```\n{}\n```\n\nPlease find and fix the cause.",
            tail.trim()
        ));
    }
    let (run, started) = engine
        .tasks
        .follow_up(&stores, &ws.id, text)
        .await
        .map_err(task_error)?;
    ok(&WorkspaceFollowUpResult {
        run_id: wire::run_id(&run),
        started,
    })
}

/// Refresh every open pull request every minute (AC-6).
pub fn spawn_poller(engine: &Arc<Engine>) {
    let weak = Arc::downgrade(engine);
    tokio::spawn(async move {
        let mut tick = tokio::time::interval(POLL);
        tick.tick().await;
        loop {
            tick.tick().await;
            let Some(engine) = weak.upgrade() else { return };
            let Some(stores) = engine.stores() else {
                continue;
            };
            let Ok(open) = stores.app.open_pull_requests().await else {
                continue;
            };
            if open.is_empty() || !engine.forge.has("gh") {
                continue;
            }
            for row in open {
                if let Ok(ws) = stores.store.get_workspace(&row.workspace_id).await {
                    refresh_one(&engine, &stores, &row, &ws).await;
                }
            }
        }
    });
}
