//! Line level review (spec 0017): reject hunks, edit files, comments.

use std::sync::Arc;

use serde_json::Value;
use sy_core::git;
use sy_core::model::WorkspaceState;
use sy_core::review::{CommentState, CommentWithLines, Side, follow_up_text, reject_patch};
use sy_infra::worktree_files::{self, FileError};
use sy_protocol::{
    Empty, ErrorCode, ReviewCommentAddParams, ReviewCommentRef, ReviewCommentUpdateParams,
    ReviewCommentsResult, RpcError, WorkspaceFile, WorkspaceFileParams, WorkspaceFileWriteParams,
    WorkspaceFollowUpResult, WorkspaceHunkParams, WorkspaceRef,
};

use super::workspaces::workspace_id;
use super::{invalid, require_confirm, stores, task_error};
use crate::dispatch::{ok, params, store_error};
use crate::engine::Engine;
use crate::wire;

fn file_error(e: FileError) -> RpcError {
    match e {
        FileError::Outside | FileError::Unsupported(_) => invalid(e.to_string()),
        FileError::Changed => RpcError::new(ErrorCode::GitFailed, e.to_string()),
        FileError::Io(m) => RpcError::new(ErrorCode::InternalError, m),
    }
}

async fn open_workspace(
    engine: &Arc<Engine>,
    id: &sy_protocol::WorkspaceId,
) -> Result<sy_core::model::Workspace, RpcError> {
    let id = workspace_id(id)?;
    let stores = stores(engine)?;
    let (ws, _, _) = engine
        .tasks
        .workspace(&stores, &id)
        .await
        .map_err(task_error)?;
    if ws.state != WorkspaceState::Ready {
        return Err(RpcError::new(
            ErrorCode::WorkspaceClosed,
            "the workspace isn't open for review",
        ));
    }
    Ok(ws)
}

fn core_hunk(h: &sy_protocol::DiffHunk) -> git::DiffHunk {
    git::DiffHunk {
        header: h.header.clone(),
        old_start: h.old_start,
        old_lines: h.old_lines,
        new_start: h.new_start,
        new_lines: h.new_lines,
        lines: h
            .lines
            .iter()
            .map(|l| git::DiffLine {
                kind: match l.kind {
                    sy_protocol::DiffLineKind::Context => git::LineKind::Context,
                    sy_protocol::DiffLineKind::Add => git::LineKind::Add,
                    sy_protocol::DiffLineKind::Del => git::LineKind::Del,
                },
                old_no: l.old_no,
                new_no: l.new_no,
                text: l.text.clone(),
                no_newline: l.no_newline,
            })
            .collect(),
    }
}

pub async fn hunk(engine: &Arc<Engine>, raw: Value) -> Result<Value, RpcError> {
    let p: WorkspaceHunkParams = params(raw)?;
    require_confirm(p.confirm)?;
    let ws = open_workspace(engine, &p.workspace_id).await?;
    let change = match p.change {
        sy_protocol::DiffChange::Added => git::DiffChange::Added,
        sy_protocol::DiffChange::Modified => git::DiffChange::Modified,
        sy_protocol::DiffChange::Deleted => git::DiffChange::Deleted,
        sy_protocol::DiffChange::Renamed => git::DiffChange::Renamed,
    };
    let lines: Option<Vec<usize>> = p.lines.map(|l| l.into_iter().map(|i| i as usize).collect());
    let patch = reject_patch(
        &p.path,
        p.old_path.as_deref(),
        change,
        &core_hunk(&p.hunk),
        lines.as_deref(),
    )
    .map_err(invalid)?;
    let git = Arc::clone(engine.tasks.git());
    let tree = ws.worktree_path.clone();
    tokio::task::spawn_blocking(move || git.apply_patch(&tree, &patch, true))
        .await
        .map_err(|e| RpcError::new(ErrorCode::InternalError, e.to_string()))?
        .map_err(|e| {
            RpcError::new(
                ErrorCode::GitFailed,
                format!("couldn't undo that change; the file may have changed since you loaded the diff. Refresh and try again. ({})", e.message),
            )
        })?;
    tracing::info!(workspace_id = %ws.id, "hunk rejected");
    ok(&Empty {})
}

pub async fn file_read(engine: &Arc<Engine>, raw: Value) -> Result<Value, RpcError> {
    let p: WorkspaceFileParams = params(raw)?;
    let ws = open_workspace(engine, &p.workspace_id).await?;
    let (root, path) = (ws.worktree_path.clone(), p.path.clone());
    let (content, hash) = tokio::task::spawn_blocking(move || worktree_files::read(&root, &path))
        .await
        .map_err(|e| RpcError::new(ErrorCode::InternalError, e.to_string()))?
        .map_err(file_error)?;
    ok(&WorkspaceFile {
        path: p.path,
        content,
        hash,
    })
}

pub async fn file_write(engine: &Arc<Engine>, raw: Value) -> Result<Value, RpcError> {
    let p: WorkspaceFileWriteParams = params(raw)?;
    let ws = open_workspace(engine, &p.workspace_id).await?;
    let (root, path, content, expected) = (
        ws.worktree_path.clone(),
        p.path.clone(),
        p.content.clone(),
        p.expected_hash,
    );
    let hash = tokio::task::spawn_blocking(move || {
        worktree_files::write(&root, &path, &content, &expected)
    })
    .await
    .map_err(|e| RpcError::new(ErrorCode::InternalError, e.to_string()))?
    .map_err(file_error)?;
    ok(&WorkspaceFile {
        path: p.path,
        content: p.content,
        hash,
    })
}

fn comment_dto(c: &sy_core::review::ReviewComment) -> sy_protocol::ReviewComment {
    sy_protocol::ReviewComment {
        id: c.id.clone(),
        workspace_id: sy_protocol::WorkspaceId(c.workspace_id.to_string()),
        path: c.path.clone(),
        line_start: c.line_start,
        line_end: c.line_end,
        side: match c.side {
            Side::Old => sy_protocol::CommentSide::Old,
            Side::New => sy_protocol::CommentSide::New,
        },
        body: c.body.clone(),
        state: match c.state {
            CommentState::Draft => sy_protocol::CommentState::Draft,
            CommentState::Sent => sy_protocol::CommentState::Sent,
            CommentState::Resolved => sy_protocol::CommentState::Resolved,
        },
        sent_in_run_id: c.sent_in_run_id.as_ref().map(wire::run_id),
        created_at: c.created_at,
    }
}

pub async fn comments(engine: &Arc<Engine>, raw: Value) -> Result<Value, RpcError> {
    let p: WorkspaceRef = params(raw)?;
    let id = workspace_id(&p.workspace_id)?;
    let stores = stores(engine)?;
    let list = stores
        .app
        .list_comments(&id)
        .await
        .map_err(|e| store_error(&e))?;
    ok(&ReviewCommentsResult {
        comments: list.iter().map(comment_dto).collect(),
    })
}

pub async fn comment_add(engine: &Arc<Engine>, raw: Value) -> Result<Value, RpcError> {
    let p: ReviewCommentAddParams = params(raw)?;
    if p.body.trim().is_empty() || p.body.len() > 16 * 1024 {
        return Err(invalid("a comment is 1 byte to 16 KiB of text"));
    }
    if p.line_start == 0 || p.line_end < p.line_start || p.path.is_empty() {
        return Err(invalid("a comment needs a file and a line range"));
    }
    let ws = open_workspace(engine, &p.workspace_id).await?;
    let stores = stores(engine)?;
    let side = match p.side {
        sy_protocol::CommentSide::Old => Side::Old,
        sy_protocol::CommentSide::New => Side::New,
    };
    let c = stores
        .app
        .add_comment(
            &ws.id,
            &p.path,
            (p.line_start, p.line_end),
            side,
            &ws.base_commit,
            p.body.trim(),
        )
        .await
        .map_err(|e| store_error(&e))?;
    ok(&comment_dto(&c))
}

pub async fn comment_update(engine: &Arc<Engine>, raw: Value) -> Result<Value, RpcError> {
    let p: ReviewCommentUpdateParams = params(raw)?;
    let stores = stores(engine)?;
    let state = p.state.map(|s| match s {
        sy_protocol::CommentState::Draft => CommentState::Draft,
        sy_protocol::CommentState::Sent => CommentState::Sent,
        sy_protocol::CommentState::Resolved => CommentState::Resolved,
    });
    let c = stores
        .app
        .update_comment(&p.comment_id, p.body, state)
        .await
        .map_err(|e| store_error(&e))?;
    ok(&comment_dto(&c))
}

pub async fn comment_delete(engine: &Arc<Engine>, raw: Value) -> Result<Value, RpcError> {
    let p: ReviewCommentRef = params(raw)?;
    let stores = stores(engine)?;
    stores
        .app
        .delete_comment(&p.comment_id)
        .await
        .map_err(|e| store_error(&e))?;
    ok(&Empty {})
}

pub async fn send(engine: &Arc<Engine>, raw: Value) -> Result<Value, RpcError> {
    let p: WorkspaceRef = params(raw)?;
    let ws = open_workspace(engine, &p.workspace_id).await?;
    let stores = stores(engine)?;
    let drafts: Vec<_> = stores
        .app
        .list_comments(&ws.id)
        .await
        .map_err(|e| store_error(&e))?
        .into_iter()
        .filter(|c| c.state == CommentState::Draft)
        .collect();
    if drafts.is_empty() {
        return Err(invalid("there are no draft comments to send"));
    }
    let mut with_lines = Vec::with_capacity(drafts.len());
    for c in &drafts {
        let quoted = if c.side == Side::New {
            let (root, path) = (ws.worktree_path.clone(), c.path.clone());
            tokio::task::spawn_blocking(move || worktree_files::read(&root, &path))
                .await
                .ok()
                .and_then(Result::ok)
                .map(|(text, _)| {
                    text.lines()
                        .skip(c.line_start.saturating_sub(1) as usize)
                        .take((c.line_end - c.line_start + 1) as usize)
                        .map(str::to_owned)
                        .collect()
                })
                .unwrap_or_default()
        } else {
            Vec::new()
        };
        with_lines.push(CommentWithLines { comment: c, quoted });
    }
    let text = follow_up_text(&with_lines);
    let (run, started) = engine
        .tasks
        .follow_up(&stores, &ws.id, text)
        .await
        .map_err(task_error)?;
    let ids: Vec<String> = drafts.iter().map(|c| c.id.clone()).collect();
    stores
        .app
        .mark_comments_sent(&ids, &run)
        .await
        .map_err(|e| store_error(&e))?;
    ok(&WorkspaceFollowUpResult {
        run_id: wire::run_id(&run),
        started,
    })
}
