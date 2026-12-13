//! The `Git` port (spec 0007) and the pure parts of working with git: the
//! unified diff parser, branch and path naming.
//!
//! `sy-infra` implements [`Git`] on the system `git` CLI. Every method is
//! blocking; use cases call it through `spawn_blocking`.

/// What went wrong running git.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GitErrorKind {
    /// The path is not inside a git work tree.
    NotARepo,
    /// git is not installed (or is the Xcode shim with no tools).
    Missing,
    /// git ran past its timeout.
    TimedOut,
    /// git exited with an error.
    Failed,
}

/// A git failure, with git's own message (first lines of stderr).
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("{message}")]
pub struct GitError {
    /// The kind.
    pub kind: GitErrorKind,
    /// git's words.
    pub message: String,
}

impl GitError {
    /// A failure with this message.
    pub fn failed(message: impl Into<String>) -> Self {
        Self {
            kind: GitErrorKind::Failed,
            message: message.into(),
        }
    }
}

/// What `repo_info` found about a path.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RepoInfo {
    /// The work tree's top level directory.
    pub toplevel: String,
    /// The branch the main checkout is on, when on one.
    pub current_branch: Option<String>,
    /// The branch `origin/HEAD` points at, when set.
    pub origin_head: Option<String>,
    /// Whether it has any commit. After a bare `git init` it has none.
    pub has_commits: bool,
}

/// What a folder's first commit would hold: a folder outside any git
/// repository, or a repository with no commits.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Uncommitted {
    /// The branch it goes on by default: the repository's current one, or
    /// the one git is configured to start new repositories on.
    pub branch: String,
    /// Files a first commit would take, relative to the folder. Files the
    /// folder's own ignore rules leave out are not here.
    pub files: Vec<String>,
    /// Folders inside it that are git repositories themselves.
    pub nested_repos: Vec<String>,
}

/// How to make a folder's first commit.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FirstCommit {
    /// The first branch.
    pub branch: String,
    /// The first commit's message.
    pub message: String,
    /// Patterns to add to the folder's `.gitignore`.
    pub gitignore: Vec<String>,
    /// Patterns to leave out without writing a file in the folder
    /// (`.git/info/exclude`).
    pub exclude: Vec<String>,
}

/// The result of a merge computed without touching any work tree.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MergeTree {
    /// It merges cleanly into this tree.
    Clean {
        /// The merged tree's id.
        tree: String,
    },
    /// These paths conflict.
    Conflicts {
        /// The conflicting paths.
        paths: Vec<String>,
    },
}

/// What moving a checkout with uncommitted changes onto a new commit did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Advance {
    /// The checkout is on the new commit, with its uncommitted changes kept.
    Done,
    /// These uncommitted files clash with the new commit. Nothing changed.
    Blocked {
        /// The clashing paths.
        paths: Vec<String>,
    },
}

/// The system `git`, driven with argument arrays. Blocking.
pub trait Git: Send + Sync {
    /// Facts about the repository holding `path`. `NotARepo` for a path
    /// outside any work tree, or a bare repository.
    fn repo_info(&self, path: &str) -> Result<RepoInfo, GitError>;
    /// What a repository made in `path` would hold. Writes nothing there.
    /// Fails when `path` is not a folder, is already in a repository, or is
    /// one no repository belongs in (the home folder or above it).
    fn plain_folder(&self, path: &str) -> Result<Uncommitted, GitError>;
    /// Make a repository in a plain folder and commit its files. On failure
    /// the folder is put back as it was.
    fn init_repo(&self, path: &str, first: &FirstCommit) -> Result<(), GitError>;
    /// What a first commit in a repository without one would hold. Writes
    /// nothing. `repo` is its top level; the home folder is refused.
    fn empty_repo(&self, repo: &str) -> Result<Uncommitted, GitError>;
    /// Commit everything in a repository that has no commits, switching it
    /// to the given branch. On failure its branch, index, `.gitignore` and
    /// exclude file are put back as they were.
    fn commit_empty_repo(&self, repo: &str, first: &FirstCommit) -> Result<(), GitError>;
    /// The commit a revision names (`<rev>^{commit}`).
    fn resolve_commit(&self, repo: &str, rev: &str) -> Result<String, GitError>;
    /// Local branch names, sorted.
    fn branches(&self, repo: &str) -> Result<Vec<String>, GitError>;
    /// `git worktree add -b <branch> <path> <commit>`.
    fn worktree_add(
        &self,
        repo: &str,
        path: &str,
        branch: &str,
        commit: &str,
    ) -> Result<(), GitError>;
    /// `git worktree remove --force <path>`, then `git worktree prune`. A
    /// worktree that is already gone is fine.
    fn worktree_remove(&self, repo: &str, path: &str) -> Result<(), GitError>;
    /// `git branch -D <branch>`. A branch that is already gone is fine.
    fn branch_delete(&self, repo: &str, branch: &str) -> Result<(), GitError>;
    /// Whether a work tree has uncommitted changes (untracked files count).
    fn is_dirty(&self, worktree: &str) -> Result<bool, GitError>;
    /// The patch of every tracked change in the work tree against `base`,
    /// cut at `max_bytes`. Returns the text and whether it was cut.
    fn diff_patch(
        &self,
        worktree: &str,
        base: &str,
        max_bytes: usize,
    ) -> Result<(String, bool), GitError>;
    /// How much the work tree changed against `base`, untracked files
    /// included. Cheap enough to ask for often.
    fn diff_stat(&self, worktree: &str, base: &str) -> Result<DiffStat, GitError>;
    /// Untracked files that are not ignored.
    fn untracked(&self, worktree: &str) -> Result<Vec<String>, GitError>;
    /// The patch adding one untracked file, cut at `max_bytes`.
    fn untracked_patch(
        &self,
        worktree: &str,
        path: &str,
        max_bytes: usize,
    ) -> Result<String, GitError>;
    /// The commit `HEAD` is at.
    fn head(&self, worktree: &str) -> Result<String, GitError>;
    /// How many commits `to` has that `from` doesn't.
    fn count_ahead(&self, repo: &str, from: &str, to: &str) -> Result<u32, GitError>;
    /// `git add -A` then commit, when anything changed. Returns whether it committed.
    fn commit_all(&self, worktree: &str, message: &str) -> Result<bool, GitError>;
    /// The work tree as it is now, uncommitted files included, as a commit on
    /// top of `HEAD` that no branch points at. The work tree, its index and
    /// every branch stay as they are.
    fn snapshot(&self, worktree: &str) -> Result<String, GitError>;
    /// `git merge-tree --write-tree <base> <theirs>`, both revisions.
    fn merge_tree(&self, repo: &str, base: &str, theirs: &str) -> Result<MergeTree, GitError>;
    /// `git commit-tree` with these parents and message. Returns the commit.
    fn commit_tree(
        &self,
        repo: &str,
        tree: &str,
        parents: &[String],
        message: &str,
    ) -> Result<String, GitError>;
    /// `git update-ref <name> <new> <old>`: fails if the ref is not at `old`.
    fn update_ref(&self, repo: &str, name: &str, new: &str, old: &str) -> Result<(), GitError>;
    /// The work tree (main checkout or a linked worktree) that has `branch`
    /// checked out, if any.
    fn worktree_of_branch(&self, repo: &str, branch: &str) -> Result<Option<String>, GitError>;
    /// Merge `branch` into the checked out branch of `checkout` (`git merge
    /// --no-ff`, or `--squash` plus a commit). Returns the new `HEAD`.
    fn merge_in_checkout(
        &self,
        checkout: &str,
        branch: &str,
        squash: bool,
        message: &str,
    ) -> Result<String, GitError>;
    /// Fast forward the checked out branch of `checkout` from `from` (its
    /// `HEAD`) to its descendant `to`, keeping the checkout's uncommitted
    /// changes. Edits to files the commits also change are combined when they
    /// don't clash; otherwise nothing changes and the result names them.
    fn advance_checkout(&self, checkout: &str, from: &str, to: &str) -> Result<Advance, GitError>;
    /// The uncommitted files of `checkout` that would block
    /// [`Git::advance_checkout`]. Changes nothing.
    fn advance_blockers(
        &self,
        checkout: &str,
        from: &str,
        to: &str,
    ) -> Result<Vec<String>, GitError>;
    /// `git apply` a patch to a work tree (`--reverse` to undo it; `cached`
    /// for the index only). Feature 20's hunk accept and reject.
    fn apply_patch(&self, worktree: &str, patch: &str, reverse: bool) -> Result<(), GitError>;
    /// Run a read only git subcommand in a work tree and return stdout
    /// (`log`, `show`). Only the names in [`READ_ONLY_COMMANDS`] are allowed.
    fn read(&self, worktree: &str, args: &[String]) -> Result<String, GitError>;
    /// Push a branch to a remote (feature 28).
    fn push(&self, worktree: &str, remote: &str, branch: &str) -> Result<String, GitError>;
    /// The remotes and their fetch URLs.
    fn remotes(&self, repo: &str) -> Result<Vec<(String, String)>, GitError>;
    /// `git --version`'s version number, such as `2.47.1`.
    fn version(&self) -> Result<String, GitError>;
    /// The repository's shared git dir (objects and refs), absolute.
    fn common_dir(&self, repo: &str) -> Result<String, GitError>;
    /// Remove a work tree's `index.lock` if it is older than `max_age_ms`
    /// (an agent killed mid commit, spec 0010). Returns whether one went.
    fn clear_stale_lock(&self, worktree: &str, max_age_ms: u64) -> Result<bool, GitError>;
}

/// How much changed.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct DiffStat {
    /// Files changed, added or removed.
    pub files: u32,
    /// Lines added.
    pub additions: u32,
    /// Lines removed.
    pub deletions: u32,
}

/// git subcommands [`Git::read`] may run.
pub const READ_ONLY_COMMANDS: &[&str] = &["log", "show", "rev-list", "diff", "status", "ls-files"];

// ---- diff model ----

/// How a file changed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DiffChange {
    /// New.
    Added,
    /// Edited.
    Modified,
    /// Removed.
    Deleted,
    /// Moved.
    Renamed,
}

/// A diff line's kind.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LineKind {
    /// Unchanged.
    Context,
    /// Added.
    Add,
    /// Removed.
    Del,
}

/// One diff line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiffLine {
    /// Its kind.
    pub kind: LineKind,
    /// Old line number.
    pub old_no: Option<u32>,
    /// New line number.
    pub new_no: Option<u32>,
    /// The text without the marker.
    pub text: String,
    /// No newline at end of file after this line.
    pub no_newline: bool,
}

/// One hunk.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiffHunk {
    /// The `@@` line.
    pub header: String,
    /// First old line.
    pub old_start: u32,
    /// Old line count.
    pub old_lines: u32,
    /// First new line.
    pub new_start: u32,
    /// New line count.
    pub new_lines: u32,
    /// Its lines.
    pub lines: Vec<DiffLine>,
}

/// One changed file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiffFile {
    /// Current path (old path for a deletion).
    pub path: String,
    /// Old path, for a rename.
    pub old_path: Option<String>,
    /// How it changed.
    pub change: DiffChange,
    /// Binary content.
    pub binary: bool,
    /// Lines added.
    pub additions: u32,
    /// Lines removed.
    pub deletions: u32,
    /// Untracked in the work tree.
    pub untracked: bool,
    /// Hunks.
    pub hunks: Vec<DiffHunk>,
}

/// A whole workspace diff.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorkspaceDiff {
    /// The base commit.
    pub base_commit: String,
    /// The branch head.
    pub head_commit: Option<String>,
    /// Commits ahead of base.
    pub commits_ahead: u32,
    /// Files, sorted by path.
    pub files: Vec<DiffFile>,
    /// Cut at a cap.
    pub truncated: bool,
}

/// Undo git's C style quoting of a path (`"a\tb"`), if quoted.
pub fn unquote_path(raw: &str) -> String {
    let Some(inner) = raw.strip_prefix('"').and_then(|r| r.strip_suffix('"')) else {
        return raw.to_owned();
    };
    let mut bytes = Vec::with_capacity(inner.len());
    let mut chars = inner.bytes().peekable();
    while let Some(b) = chars.next() {
        if b != b'\\' {
            bytes.push(b);
            continue;
        }
        match chars.next() {
            Some(b'n') => bytes.push(b'\n'),
            Some(b't') => bytes.push(b'\t'),
            Some(b'r') => bytes.push(b'\r'),
            Some(b'"') => bytes.push(b'"'),
            Some(b'\\') => bytes.push(b'\\'),
            Some(d @ b'0'..=b'7') => {
                let mut value = u32::from(d - b'0');
                for _ in 0..2 {
                    if let Some(&n @ b'0'..=b'7') = chars.peek() {
                        value = value * 8 + u32::from(n - b'0');
                        chars.next();
                    }
                }
                bytes.push(u8::try_from(value).unwrap_or(b'?'));
            }
            Some(other) => bytes.push(other),
            None => {}
        }
    }
    String::from_utf8_lossy(&bytes).into_owned()
}

fn strip_side(raw: &str, prefix: &str) -> Option<String> {
    let path = unquote_path(raw.trim_end_matches('\t').trim_end());
    if path == "/dev/null" {
        return None;
    }
    Some(
        path.strip_prefix(prefix)
            .map_or(path.clone(), str::to_owned),
    )
}

fn parse_range(text: &str) -> (u32, u32) {
    let mut parts = text.splitn(2, ',');
    let start = parts.next().and_then(|s| s.parse().ok()).unwrap_or(0);
    let count = parts.next().map_or(1, |c| c.parse().unwrap_or(0));
    (start, count)
}

fn parse_hunk_header(line: &str) -> Option<(u32, u32, u32, u32)> {
    let rest = line.strip_prefix("@@ -")?;
    let (old, rest) = rest.split_once(" +")?;
    let (new, _) = rest.split_once(" @@")?;
    let (os, ol) = parse_range(old);
    let (ns, nl) = parse_range(new);
    Some((os, ol, ns, nl))
}

/// Paths from a `diff --git a/X b/Y` line, when unquoted and unambiguous.
fn paths_from_header(line: &str) -> (Option<String>, Option<String>) {
    let Some(rest) = line.strip_prefix("diff --git ") else {
        return (None, None);
    };
    if let Some(inner) = rest.strip_prefix('"') {
        if let Some(end) = inner.find("\" ").map(|i| i + 2) {
            let a = unquote_path(&rest[..end]);
            let b = unquote_path(rest[end..].trim());
            return (
                a.strip_prefix("a/").map(str::to_owned),
                b.strip_prefix("b/").map(str::to_owned),
            );
        }
        return (None, None);
    }
    match rest.split_once(" b/") {
        Some((a, b)) => (
            a.strip_prefix("a/").map(str::to_owned),
            Some(unquote_path(b)),
        ),
        None => (None, None),
    }
}

/// Parse `git diff` output (with `a/` and `b/` prefixes) into files.
pub fn parse_unified_diff(patch: &str) -> Vec<DiffFile> {
    let mut files: Vec<DiffFile> = Vec::new();
    let mut old_no = 0_u32;
    let mut new_no = 0_u32;
    let mut in_hunk = false;

    for line in patch.split('\n') {
        if line.starts_with("diff --git ") {
            let (a, b) = paths_from_header(line);
            files.push(DiffFile {
                path: b.clone().or(a.clone()).unwrap_or_default(),
                old_path: a,
                change: DiffChange::Modified,
                binary: false,
                additions: 0,
                deletions: 0,
                untracked: false,
                hunks: Vec::new(),
            });
            in_hunk = false;
            continue;
        }
        let Some(file) = files.last_mut() else {
            continue;
        };
        if line.starts_with("@@ ") {
            if let Some((os, ol, ns, nl)) = parse_hunk_header(line) {
                file.hunks.push(DiffHunk {
                    header: line.to_owned(),
                    old_start: os,
                    old_lines: ol,
                    new_start: ns,
                    new_lines: nl,
                    lines: Vec::new(),
                });
                old_no = os;
                new_no = ns;
                in_hunk = true;
            }
            continue;
        }
        if in_hunk {
            let Some(hunk) = file.hunks.last_mut() else {
                continue;
            };
            match line.as_bytes().first() {
                Some(b' ') => {
                    hunk.lines.push(DiffLine {
                        kind: LineKind::Context,
                        old_no: Some(old_no),
                        new_no: Some(new_no),
                        text: line[1..].to_owned(),
                        no_newline: false,
                    });
                    old_no += 1;
                    new_no += 1;
                }
                Some(b'+') => {
                    hunk.lines.push(DiffLine {
                        kind: LineKind::Add,
                        old_no: None,
                        new_no: Some(new_no),
                        text: line[1..].to_owned(),
                        no_newline: false,
                    });
                    file.additions += 1;
                    new_no += 1;
                }
                Some(b'-') => {
                    hunk.lines.push(DiffLine {
                        kind: LineKind::Del,
                        old_no: Some(old_no),
                        new_no: None,
                        text: line[1..].to_owned(),
                        no_newline: false,
                    });
                    file.deletions += 1;
                    old_no += 1;
                }
                Some(b'\\') => {
                    if let Some(last) = hunk.lines.last_mut() {
                        last.no_newline = true;
                    }
                }
                None => {}
                _ => in_hunk = false,
            }
            if in_hunk {
                continue;
            }
        }
        if line.starts_with("new file mode") {
            file.change = DiffChange::Added;
            file.old_path = None;
        } else if line.starts_with("deleted file mode") {
            file.change = DiffChange::Deleted;
        } else if let Some(from) = line.strip_prefix("rename from ") {
            file.change = DiffChange::Renamed;
            file.old_path = Some(unquote_path(from));
        } else if let Some(to) = line.strip_prefix("rename to ") {
            file.change = DiffChange::Renamed;
            file.path = unquote_path(to);
        } else if line.starts_with("Binary files ") || line.starts_with("GIT binary patch") {
            file.binary = true;
        } else if let Some(a) = line.strip_prefix("--- ") {
            if let Some(p) = strip_side(a, "a/") {
                file.old_path = Some(p);
            }
        } else if let Some(b) = line.strip_prefix("+++ ") {
            match strip_side(b, "b/") {
                Some(p) => file.path = p,
                None => file.change = DiffChange::Deleted,
            }
        }
    }
    for file in &mut files {
        match file.change {
            DiffChange::Renamed => {}
            DiffChange::Deleted => {
                if let Some(old) = file.old_path.take() {
                    file.path = old;
                }
            }
            DiffChange::Added | DiffChange::Modified => file.old_path = None,
        }
    }
    files
}

// ---- a new repository's first commit ----

/// A `.gitignore` line worth adding before a folder's first commit.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IgnoreSuggestion {
    /// The pattern.
    pub pattern: String,
    /// How many of the folder's files it leaves out.
    pub files: usize,
}

/// Folders tools generate and can rebuild.
const GENERATED_DIRS: &[&str] = &[
    "node_modules",
    ".venv",
    "__pycache__",
    ".next",
    ".turbo",
    ".gradle",
];

/// Patterns for files that don't belong in a commit (installed packages,
/// build output, `.env` secrets), from the files really there.
pub fn suggest_ignores(files: &[String]) -> Vec<IgnoreSuggestion> {
    let cargo_targets: Vec<String> = files
        .iter()
        .filter_map(|f| f.strip_suffix("Cargo.toml"))
        .filter(|dir| dir.is_empty() || dir.ends_with('/'))
        .map(|dir| format!("{dir}target/"))
        .collect();
    let mut out: Vec<IgnoreSuggestion> = Vec::new();
    for file in files {
        let (dirs, name) = file.rsplit_once('/').unwrap_or(("", file));
        let pattern = if let Some(dir) = dirs.split('/').find(|d| GENERATED_DIRS.contains(d)) {
            format!("{dir}/")
        } else if let Some(target) = cargo_targets.iter().find(|t| file.starts_with(*t)) {
            anchored_ignore(target)
        } else if name == ".DS_Store" || is_env_file(name) {
            name.to_owned()
        } else {
            continue;
        };
        match out.iter_mut().find(|s| s.pattern == pattern) {
            Some(s) => s.files += 1,
            None => out.push(IgnoreSuggestion { pattern, files: 1 }),
        }
    }
    out
}

/// `.env` and its variants, but not the templates meant to be shared.
fn is_env_file(name: &str) -> bool {
    name == ".env"
        || name.strip_prefix(".env.").is_some_and(|kind| {
            !["example", "sample", "template", "dist"]
                .iter()
                .any(|shared| kind.ends_with(shared))
                && kind
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'))
        })
}

/// An ignore pattern for exactly this path, relative to the repository.
pub fn anchored_ignore(path: &str) -> String {
    let mut out = String::from("/");
    for c in path.chars() {
        if matches!(c, '\\' | '*' | '?' | '[' | ' ') {
            out.push('\\');
        }
        out.push(c);
    }
    out
}

// ---- naming ----

/// A branch or folder friendly slug: lowercase ASCII letters and digits
/// joined by `-`, at most `max` characters, never empty.
pub fn slugify(text: &str, max: usize) -> String {
    let mut out = String::new();
    let mut dash = false;
    for c in text.chars() {
        if c.is_ascii_alphanumeric() {
            if dash && !out.is_empty() {
                out.push('-');
            }
            dash = false;
            out.push(c.to_ascii_lowercase());
            if out.len() >= max {
                break;
            }
        } else {
            dash = true;
        }
    }
    let trimmed = out.trim_end_matches('-');
    if trimmed.is_empty() {
        "task".to_owned()
    } else {
        trimmed.to_owned()
    }
}

/// The last 4 hex characters of an id, for short unique suffixes.
pub fn short_suffix(id: &str) -> &str {
    let len = id.len();
    &id[len.saturating_sub(4)..]
}

/// Whether text is a safe git branch name (a strict subset of `git
/// check-ref-format --branch`): letters, digits and `/._-`, no `..`, no
/// leading `-` or `/`, no trailing `/` or `.lock`, at most 200 bytes.
pub fn is_safe_branch(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 200
        && !name.starts_with(['-', '/', '.'])
        && !name.ends_with(['/', '.'])
        && !name.ends_with(".lock")
        && !name.contains("..")
        && !name.contains("//")
        && !name.contains("@{")
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '/' | '.' | '_' | '-'))
}

/// Whether text is a ref a user may give as a base (a branch, tag, or
/// commit): safe branch characters plus `~^`, never starting with `-`.
pub fn is_safe_rev(rev: &str) -> bool {
    !rev.is_empty()
        && rev.len() <= 200
        && !rev.starts_with('-')
        && !rev.contains("..")
        && rev
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '/' | '.' | '_' | '-' | '~' | '^'))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_modified_and_an_added_file_should_parse() {
        let patch = "diff --git a/src/a.rs b/src/a.rs\nindex 1..2 100644\n--- a/src/a.rs\n+++ b/src/a.rs\n@@ -1,2 +1,2 @@\n fn a() {}\n-old\n+new\ndiff --git a/new.txt b/new.txt\nnew file mode 100644\n--- /dev/null\n+++ b/new.txt\n@@ -0,0 +1 @@\n+hello\n\\ No newline at end of file\n";
        let files = parse_unified_diff(patch);
        assert_eq!(files.len(), 2);
        assert_eq!(files[0].path, "src/a.rs");
        assert_eq!((files[0].additions, files[0].deletions), (1, 1));
        assert_eq!(files[0].hunks[0].lines[2].new_no, Some(2));
        assert_eq!(files[1].change, DiffChange::Added);
        assert!(files[1].hunks[0].lines[0].no_newline);
    }

    #[test]
    fn a_rename_and_a_deletion_should_keep_their_paths() {
        let patch = "diff --git a/old.md b/new.md\nsimilarity index 100%\nrename from old.md\nrename to new.md\ndiff --git a/gone.txt b/gone.txt\ndeleted file mode 100644\n--- a/gone.txt\n+++ /dev/null\n@@ -1 +0,0 @@\n-bye\n";
        let files = parse_unified_diff(patch);
        assert_eq!(
            (
                files[0].change,
                files[0].path.as_str(),
                files[0].old_path.as_deref()
            ),
            (DiffChange::Renamed, "new.md", Some("old.md"))
        );
        assert_eq!(
            (files[1].change, files[1].path.as_str()),
            (DiffChange::Deleted, "gone.txt")
        );
    }

    #[test]
    fn ignores_should_be_suggested_only_for_generated_and_secret_files_that_exist() {
        let files = [
            "src/main.rs",
            "Cargo.toml",
            "target/debug/app",
            "web/node_modules/a/index.js",
            "web/node_modules/b/index.js",
            "docs/target/notes.md",
            ".env",
            "web/.env.local",
            "web/.env.example",
            "my app/Cargo.toml",
            "my app/target/x",
        ]
        .map(str::to_owned);
        let found: Vec<(String, usize)> = suggest_ignores(&files)
            .into_iter()
            .map(|s| (s.pattern, s.files))
            .collect();
        assert_eq!(
            found,
            [
                ("/target/", 1),
                ("node_modules/", 2),
                (".env", 1),
                (".env.local", 1),
                ("/my\\ app/target/", 1)
            ]
            .map(|(p, n)| (p.to_owned(), n))
        );
        assert_eq!(suggest_ignores(&["README.md".to_owned()]), []);
    }

    #[test]
    fn slugs_and_branches_should_be_safe() {
        assert_eq!(slugify("Fix the Login bug!", 40), "fix-the-login-bug");
        assert_eq!(slugify("???", 40), "task");
        assert!(is_safe_branch("switchyard/fix-1a2b"));
        assert!(!is_safe_branch("-x"));
        assert!(!is_safe_rev("--upload-pack=x"));
        assert_eq!(unquote_path("\"a\\tb\""), "a\tb");
    }
}
