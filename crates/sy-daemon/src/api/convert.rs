//! Core types to wire types for the product methods.

use sy_core::app_store::BoardRow;
use sy_core::git;
use sy_core::model::{DisplayStatus, Project, Run, Task, WorkspaceState, workspace_display_status};

use crate::engine::Engine;
use crate::wire;

pub fn project(p: &Project) -> sy_protocol::Project {
    sy_protocol::Project {
        id: sy_protocol::ProjectId(p.id.to_string()),
        name: p.name.clone(),
        repo_path: p.repo_path.clone(),
        base_branch: p.base_branch.clone(),
        created_at: p.created_at,
        archived_at: p.archived_at,
    }
}

pub fn task(t: &Task, template_id: Option<String>) -> sy_protocol::Task {
    sy_protocol::Task {
        id: sy_protocol::TaskId(t.id.to_string()),
        project_id: sy_protocol::ProjectId(t.project_id.to_string()),
        title: t.title.clone(),
        prompt: t.prompt.clone(),
        base_ref: t.base_ref.clone(),
        parent_task_id: t
            .parent_task_id
            .as_ref()
            .map(|id| sy_protocol::TaskId(id.to_string())),
        template_id,
        created_at: t.created_at,
        archived_at: t.archived_at,
    }
}

pub fn run(r: &Run) -> sy_protocol::RunSummary {
    sy_protocol::RunSummary {
        id: wire::run_id(&r.id),
        kind: wire::run_kind(r.kind),
        status: wire::status(r.status),
        input: r.input.clone(),
        resumes_run_id: r.resumes_run_id.as_ref().map(wire::run_id),
        resumable: r.agent_session_ref.is_some(),
        queued_at: r.queued_at,
        started_at: r.started_at,
        ended_at: r.ended_at,
        exit_code: r.exit_code,
        end_reason: r.end_reason.map(|e| e.as_str().to_owned()),
        log_bytes: r.log_bytes,
        log_state: r.log_state.as_str().to_owned(),
        script_id: (r.kind != sy_core::model::RunKind::Agent)
            .then(|| r.input.clone())
            .flatten(),
    }
}

pub fn display(status: DisplayStatus) -> sy_protocol::DisplayStatus {
    use sy_protocol::DisplayStatus as D;
    match status {
        DisplayStatus::NeedsApproval => D::NeedsApproval,
        DisplayStatus::NeedsAnswer => D::NeedsAnswer,
        DisplayStatus::AgentError => D::AgentError,
        DisplayStatus::WaitingInput => D::WaitingInput,
        DisplayStatus::TurnDone => D::TurnDone,
        DisplayStatus::Paused => D::Paused,
        DisplayStatus::Failed => D::Failed,
        DisplayStatus::Running => D::Running,
        DisplayStatus::Starting => D::Starting,
        DisplayStatus::Queued => D::Queued,
        DisplayStatus::Preparing => D::Preparing,
        DisplayStatus::Lost => D::Lost,
        DisplayStatus::Finished => D::Finished,
        DisplayStatus::Stopped => D::Stopped,
        DisplayStatus::Idle => D::Idle,
        DisplayStatus::Merged => D::Merged,
        DisplayStatus::Discarded => D::Discarded,
    }
}

/// A failed preparation never got a worktree: there is nothing to do about it
/// but know it, so it needs you only until you looked.
fn preparation_failed(row: &BoardRow) -> bool {
    row.error.is_some() && row.workspace.state == WorkspaceState::Discarded
}

pub fn workspace(engine: &Engine, row: &BoardRow) -> sy_protocol::Workspace {
    let w = &row.workspace;
    let latest = row.latest_agent_run.as_ref();
    let activity = latest
        .filter(|r| r.status.is_live())
        .and_then(|r| engine.agents.activity(&r.id));
    let status = if preparation_failed(row) {
        DisplayStatus::Failed
    } else {
        workspace_display_status(
            w.state,
            latest.map_or(&[], std::slice::from_ref),
            activity.as_ref(),
        )
    };
    let needs_you = status.needs_you() && (!preparation_failed(row) || row.attention_at.is_some());
    let detail = match &activity {
        Some(a) => a.detail.clone(),
        None => latest.and_then(end_detail),
    };
    let changes = engine.changes.get(&w.id);
    let progress = activity.as_ref().and_then(|a| a.progress.as_ref());
    sy_protocol::Workspace {
        id: sy_protocol::WorkspaceId(w.id.to_string()),
        task_id: sy_protocol::TaskId(w.task_id.to_string()),
        project_id: sy_protocol::ProjectId(w.project_id.to_string()),
        title: row.task.title.clone(),
        agent_id: w.agent_id.clone(),
        agent_options: serde_json::from_str(&w.agent_options).unwrap_or(serde_json::Value::Null),
        branch: w.branch.clone(),
        worktree_path: w.worktree_path.clone(),
        base_commit: w.base_commit.clone(),
        state: wire::workspace_state(w.state),
        outcome: w.outcome.map(wire::outcome),
        merged_commit: w.merged_commit.clone(),
        error: row.error.clone(),
        status: display(status),
        needs_you,
        detail,
        status_since: activity
            .as_ref()
            .map(|a| a.since)
            .or(latest.and_then(|r| r.ended_at)),
        pending_approvals: activity.as_ref().map_or(0, |a| a.pending),
        progress: progress.map(|p| sy_protocol::TaskProgress {
            done: p.done,
            total: p.total,
            current: p.current.clone(),
        }),
        changes: changes.map(|c| sy_protocol::ChangeStats {
            files: c.files,
            additions: c.additions,
            deletions: c.deletions,
        }),
        latest_run: row.latest_agent_run.as_ref().map(run),
        live_run_id: row.live_run_id.as_ref().map(wire::run_id),
        siblings: row.siblings,
        attention_at: row.attention_at,
        ci: row.ci.clone(),
        created_by_workspace: row
            .created_by
            .as_ref()
            .map(|w| sy_protocol::WorkspaceId(w.to_string())),
        created_at: w.created_at,
        closed_at: w.closed_at,
    }
}

/// Why an agent's last run ended, when that isn't plain from its status.
fn end_detail(run: &Run) -> Option<String> {
    use sy_core::model::{EndReason, RunStatus};
    if run.status != RunStatus::Failed {
        return None;
    }
    let why = run.end_detail.as_deref();
    Some(match (run.end_reason, why, run.exit_code) {
        (Some(EndReason::SpawnFailed), Some(why), _) => format!("Could not start: {why}"),
        (Some(EndReason::SpawnFailed), None, _) => "The agent could not be started".to_owned(),
        (Some(EndReason::LimitExceeded), Some(why), _) => format!("Stopped by a limit: {why}"),
        (Some(EndReason::LimitExceeded), None, _) => "Stopped by a run limit".to_owned(),
        (Some(EndReason::SupervisorError), ..) => "switchyard lost track of the agent".to_owned(),
        (_, Some(why), _) => why.to_owned(),
        (_, None, Some(code)) => format!("The agent exited with code {code}"),
        (_, None, None) => "The agent was ended by a signal".to_owned(),
    })
}

fn change(c: git::DiffChange) -> sy_protocol::DiffChange {
    match c {
        git::DiffChange::Added => sy_protocol::DiffChange::Added,
        git::DiffChange::Modified => sy_protocol::DiffChange::Modified,
        git::DiffChange::Deleted => sy_protocol::DiffChange::Deleted,
        git::DiffChange::Renamed => sy_protocol::DiffChange::Renamed,
    }
}

fn line_kind(k: git::LineKind) -> sy_protocol::DiffLineKind {
    match k {
        git::LineKind::Context => sy_protocol::DiffLineKind::Context,
        git::LineKind::Add => sy_protocol::DiffLineKind::Add,
        git::LineKind::Del => sy_protocol::DiffLineKind::Del,
    }
}

pub fn diff_file(f: &git::DiffFile) -> sy_protocol::DiffFile {
    sy_protocol::DiffFile {
        path: f.path.clone(),
        old_path: f.old_path.clone(),
        change: change(f.change),
        binary: f.binary,
        additions: f.additions,
        deletions: f.deletions,
        untracked: f.untracked,
        hunks: f
            .hunks
            .iter()
            .map(|h| sy_protocol::DiffHunk {
                header: h.header.clone(),
                old_start: h.old_start,
                old_lines: h.old_lines,
                new_start: h.new_start,
                new_lines: h.new_lines,
                lines: h
                    .lines
                    .iter()
                    .map(|l| sy_protocol::DiffLine {
                        kind: line_kind(l.kind),
                        old_no: l.old_no,
                        new_no: l.new_no,
                        text: l.text.clone(),
                        no_newline: l.no_newline,
                    })
                    .collect(),
            })
            .collect(),
    }
}

pub fn diff(d: &git::WorkspaceDiff) -> sy_protocol::WorkspaceDiff {
    sy_protocol::WorkspaceDiff {
        base_commit: d.base_commit.clone(),
        head_commit: d.head_commit.clone(),
        commits_ahead: d.commits_ahead,
        files: d.files.iter().map(diff_file).collect(),
        truncated: d.truncated,
    }
}

#[cfg(test)]
mod tests {
    use sy_core::ids::{RunId, WorkspaceId};
    use sy_core::model::{EndReason, LogState, Run, RunKind, RunStatus};

    use super::end_detail;

    fn ended(reason: EndReason, code: Option<i32>, detail: Option<&str>) -> Run {
        Run {
            id: RunId::new(),
            workspace_id: WorkspaceId::new(),
            kind: RunKind::Agent,
            input: None,
            resumes_run_id: None,
            agent_session_ref: None,
            status: RunStatus::Failed,
            exit_code: code,
            end_reason: Some(reason),
            end_detail: detail.map(str::to_owned),
            pid: None,
            pgid: None,
            pid_started_at: None,
            queued_at: 1,
            started_at: None,
            ended_at: Some(2),
            log_bytes: 0,
            log_state: LogState::Present,
        }
    }

    #[test]
    fn a_failed_agent_should_say_why_as_far_as_it_is_known() {
        for (run, says) in [
            (
                ended(EndReason::SpawnFailed, None, Some("no such program")),
                "Could not start: no such program",
            ),
            (
                ended(EndReason::SpawnFailed, None, None),
                "The agent could not be started",
            ),
            (
                ended(EndReason::LimitExceeded, None, Some("No output for 30 min")),
                "Stopped by a limit: No output for 30 min",
            ),
            (
                ended(EndReason::Exited, Some(2), Some("error: unknown option")),
                "error: unknown option",
            ),
            (
                ended(EndReason::Exited, Some(2), None),
                "The agent exited with code 2",
            ),
            (
                ended(EndReason::Exited, None, None),
                "The agent was ended by a signal",
            ),
        ] {
            assert_eq!(end_detail(&run).as_deref(), Some(says));
        }
    }

    #[test]
    fn an_agent_that_did_not_fail_should_need_no_reason() {
        let mut run = ended(EndReason::Exited, Some(0), None);
        run.status = RunStatus::Finished;
        assert_eq!(end_detail(&run), None);
    }
}
