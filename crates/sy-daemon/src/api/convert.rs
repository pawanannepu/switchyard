//! Core types to wire types for the product methods.

use sy_core::app_store::BoardRow;
use sy_core::git;
use sy_core::model::{DisplayStatus, Project, Run, Task, WorkspaceState, workspace_display_status};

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
        DisplayStatus::WaitingInput => D::WaitingInput,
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

pub fn workspace(row: &BoardRow) -> sy_protocol::Workspace {
    let w = &row.workspace;
    let runs: Vec<Run> = row.latest_agent_run.iter().cloned().collect();
    let paused = row
        .latest_agent_run
        .as_ref()
        .is_some_and(|r| r.status.is_live() && crate::pause::is_paused(&r.id));
    let status = if paused {
        sy_protocol::DisplayStatus::Paused
    } else if row.error.is_some() && w.state == WorkspaceState::Discarded {
        sy_protocol::DisplayStatus::Failed
    } else {
        display(workspace_display_status(w.state, &runs))
    };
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
        status,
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
