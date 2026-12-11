//! Line level review (spec 0017): the partial patch that undoes a hunk or
//! some of its lines, review comments, and the follow up they become.

use crate::git::{DiffChange, DiffHunk, LineKind};
use crate::ids::{RunId, WorkspaceId};

/// The patch that, applied in reverse to the work tree, undoes `hunk` (or
/// only the lines at `selected` indexes). Unselected added lines become
/// context (they stay); unselected removed lines are dropped (they stay gone).
pub fn reject_patch(
    path: &str,
    old_path: Option<&str>,
    change: DiffChange,
    hunk: &DiffHunk,
    selected: Option<&[usize]>,
) -> Result<String, String> {
    if path.is_empty() || path.contains('\n') || path.contains('\0') {
        return Err("bad path".into());
    }
    let chosen = |i: usize| selected.is_none_or(|s| s.contains(&i));
    let mut body = String::new();
    let mut changed = false;
    for (i, line) in hunk.lines.iter().enumerate() {
        let marker = match (line.kind, chosen(i)) {
            (LineKind::Context, _) | (LineKind::Add, false) => ' ',
            (LineKind::Del, false) => continue,
            (LineKind::Add, true) => {
                changed = true;
                '+'
            }
            (LineKind::Del, true) => {
                changed = true;
                '-'
            }
        };
        body.push(marker);
        body.push_str(&line.text);
        body.push('\n');
        if line.no_newline {
            body.push_str("\\ No newline at end of file\n");
        }
    }
    if !changed {
        return Err("choose at least one added or removed line".into());
    }
    let whole = selected.is_none();
    let old = old_path.unwrap_or(path);
    let (minus, plus) = match change {
        DiffChange::Added if whole => ("/dev/null".to_owned(), format!("b/{path}")),
        DiffChange::Deleted if whole => (format!("a/{path}"), "/dev/null".to_owned()),
        _ => (format!("a/{old}"), format!("b/{path}")),
    };
    let mut patch = format!("diff --git a/{old} b/{path}\n");
    if whole && change == DiffChange::Added {
        patch.push_str("new file mode 100644\n");
    }
    if whole && change == DiffChange::Deleted {
        patch.push_str("deleted file mode 100644\n");
    }
    patch.push_str(&format!("--- {minus}\n+++ {plus}\n"));
    // `--recount` fixes the counts; the starts anchor the hunk.
    patch.push_str(&format!(
        "@@ -{},{} +{},{} @@\n",
        hunk.old_start, hunk.old_lines, hunk.new_start, hunk.new_lines
    ));
    patch.push_str(&body);
    Ok(patch)
}

/// Which side of the diff a comment is on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Side {
    /// The base.
    Old,
    /// The workspace.
    New,
}

/// A review comment's state.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CommentState {
    /// Not sent yet.
    Draft,
    /// Sent to the agent.
    Sent,
    /// Done with.
    Resolved,
}

impl CommentState {
    /// The column text.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Draft => "draft",
            Self::Sent => "sent",
            Self::Resolved => "resolved",
        }
    }

    /// Parse the column text.
    pub fn parse(text: &str) -> Option<Self> {
        match text {
            "draft" => Some(Self::Draft),
            "sent" => Some(Self::Sent),
            "resolved" => Some(Self::Resolved),
            _ => None,
        }
    }
}

/// A review comment.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReviewComment {
    /// Its id (`rvc_`).
    pub id: String,
    /// Its workspace.
    pub workspace_id: WorkspaceId,
    /// The file.
    pub path: String,
    /// First line.
    pub line_start: u32,
    /// Last line.
    pub line_end: u32,
    /// Which side the lines are on.
    pub side: Side,
    /// The commit it was written against.
    pub commit: String,
    /// The text.
    pub body: String,
    /// Its state.
    pub state: CommentState,
    /// The run it was sent in.
    pub sent_in_run_id: Option<RunId>,
    /// Created, Unix ms.
    pub created_at: i64,
    /// Changed, Unix ms.
    pub updated_at: i64,
}

/// A comment with the lines it is about, for the follow up text.
pub struct CommentWithLines<'a> {
    /// The comment.
    pub comment: &'a ReviewComment,
    /// The lines it refers to, as text.
    pub quoted: Vec<String>,
}

/// One follow up message carrying every comment (spec 0017, AC-4).
pub fn follow_up_text(comments: &[CommentWithLines<'_>]) -> String {
    let mut out = String::from("Please address these review comments:\n");
    for (i, c) in comments.iter().enumerate() {
        let lines = if c.comment.line_start == c.comment.line_end {
            format!("line {}", c.comment.line_start)
        } else {
            format!("lines {}-{}", c.comment.line_start, c.comment.line_end)
        };
        out.push_str(&format!("\n{}. {} ({lines}):\n", i + 1, c.comment.path));
        for q in c.quoted.iter().take(12) {
            out.push_str(&format!("   > {q}\n"));
        }
        for line in c.comment.body.lines() {
            out.push_str(&format!("   {line}\n"));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::git::DiffLine;

    fn line(kind: LineKind, text: &str) -> DiffLine {
        DiffLine {
            kind,
            old_no: None,
            new_no: None,
            text: text.into(),
            no_newline: false,
        }
    }

    #[test]
    fn a_partial_reject_should_keep_unselected_lines() {
        let hunk = DiffHunk {
            header: "@@ -1,2 +1,2 @@".into(),
            old_start: 1,
            old_lines: 2,
            new_start: 1,
            new_lines: 2,
            lines: vec![
                line(LineKind::Del, "a"),
                line(LineKind::Del, "b"),
                line(LineKind::Add, "A"),
                line(LineKind::Add, "B"),
            ],
        };
        let p = reject_patch("f.txt", None, DiffChange::Modified, &hunk, Some(&[0, 2])).unwrap();
        assert!(p.ends_with("-a\n+A\n B\n"), "{p}");
    }
}
