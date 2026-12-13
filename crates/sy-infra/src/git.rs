//! `GitCli`: sy-core's `Git` port on the system `git` CLI (spec 0007, AC-11).
//!
//! Every call is an argument array, never a shell string, with the login
//! environment plus `GIT_TERMINAL_PROMPT=0`, `LC_ALL=C` and
//! `GIT_OPTIONAL_LOCKS=0`, a timeout that kills the whole process group,
//! and output capped.

use std::collections::{BTreeMap, HashSet};
use std::io::Write as _;
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};
use std::path::Path;
use std::process::Command;
use std::sync::{Arc, OnceLock};
use std::time::Duration;

use sy_adapter_api::ProbeOutcome;
use sy_core::agents::ports::LoginEnv;
use sy_core::git::{
    Advance, DiffStat, FirstCommit, Git, GitError, GitErrorKind, MergeTree, READ_ONLY_COMMANDS,
    RepoInfo, Uncommitted, is_safe_branch,
};

use crate::agents::FALLBACK_PATH;
use crate::agents::process::run_capped;

/// How long one git call may take.
const TIMEOUT: Duration = Duration::from_secs(60);
/// How long a push may take.
const PUSH_TIMEOUT: Duration = Duration::from_secs(180);
/// How long listing a plain folder may take: someone is waiting in a dialog.
const LIST_TIMEOUT: Duration = Duration::from_secs(10);
/// How long a first commit may take.
const FIRST_COMMIT_TIMEOUT: Duration = Duration::from_secs(180);
/// An `index.lock` older than this is left over from a killed agent (spec 0010, AC-6).
const STALE_LOCK_MS: u64 = 10_000;
/// Output kept per stream, unless a call asks for more.
const OUTPUT_CAP: usize = 16 * 1024 * 1024;

/// What one git call produced.
struct Output {
    code: Option<i32>,
    stdout: Vec<u8>,
    stderr: Vec<u8>,
}

impl Output {
    fn ok(&self) -> bool {
        self.code == Some(0)
    }

    fn text(&self) -> String {
        String::from_utf8_lossy(&self.stdout).into_owned()
    }

    fn line(&self) -> String {
        self.text()
            .lines()
            .next()
            .unwrap_or_default()
            .trim()
            .to_owned()
    }

    fn message(&self) -> String {
        let err = String::from_utf8_lossy(&self.stderr);
        let text: Vec<&str> = err
            .lines()
            .filter(|l| !l.trim().is_empty())
            .take(6)
            .collect();
        if text.is_empty() {
            format!(
                "git exited with code {}",
                self.code.map_or("?".to_owned(), |c| c.to_string())
            )
        } else {
            text.join("\n")
        }
    }
}

/// The system git, with the login environment.
pub struct GitCli {
    login: Arc<dyn LoginEnv>,
    /// Whether `/usr/bin/git` is real (Xcode tools installed), checked once.
    shim_ok: OnceLock<bool>,
}

impl GitCli {
    /// A git driver that finds `git` on the login `PATH`.
    pub fn new(login: Arc<dyn LoginEnv>) -> Self {
        Self {
            login,
            shim_ok: OnceLock::new(),
        }
    }

    fn env(&self) -> (String, BTreeMap<String, String>) {
        let mut env: BTreeMap<String, String> = self
            .login
            .current()
            .map(|s| s.exposed().into_iter().collect())
            .unwrap_or_default();
        if !env.contains_key("PATH") {
            env.insert("PATH".into(), FALLBACK_PATH.into());
        }
        if !env.contains_key("HOME")
            && let Ok(home) = std::env::var("HOME")
        {
            env.insert("HOME".into(), home);
        }
        env.insert("GIT_TERMINAL_PROMPT".into(), "0".into());
        env.insert("LC_ALL".into(), "C".into());
        env.insert("GIT_OPTIONAL_LOCKS".into(), "0".into());
        env.insert("GIT_PAGER".into(), "cat".into());
        env.remove("GIT_DIR");
        env.remove("GIT_WORK_TREE");
        env.remove("GIT_INDEX_FILE");
        let path = env.get("PATH").cloned().unwrap_or_default();
        let program =
            crate::agents::resolve_on_path(&path, "git").unwrap_or_else(|| "git".to_owned());
        (program, env)
    }

    fn check_shim(&self, program: &str) -> Result<(), GitError> {
        if program != "/usr/bin/git" || !cfg!(target_os = "macos") {
            return Ok(());
        }
        let ok = *self.shim_ok.get_or_init(|| {
            let mut cmd = Command::new("/usr/bin/xcode-select");
            cmd.arg("-p").env_clear();
            let out = run_capped(cmd, Duration::from_secs(5), 4096);
            matches!(out.outcome, ProbeOutcome::Exited(e) if e.code == Some(0))
        });
        if ok {
            Ok(())
        } else {
            Err(GitError {
                kind: GitErrorKind::Missing,
                message:
                    "git is missing: install the Xcode Command Line Tools (xcode-select --install)"
                        .into(),
            })
        }
    }

    fn run_in(
        &self,
        dir: &str,
        args: &[&str],
        timeout: Duration,
        cap: usize,
    ) -> Result<Output, GitError> {
        self.run_with(dir, args, None, timeout, cap)
    }

    /// One git call, maybe on another index than the work tree's own.
    fn run_with(
        &self,
        dir: &str,
        args: &[&str],
        index: Option<&Path>,
        timeout: Duration,
        cap: usize,
    ) -> Result<Output, GitError> {
        let (program, env) = self.env();
        self.check_shim(&program)?;
        let mut cmd = Command::new(&program);
        cmd.arg("-C")
            .arg(dir)
            .args([
                "-c",
                "core.quotepath=off",
                "-c",
                "color.ui=false",
                "-c",
                "advice.detachedHead=false",
            ])
            .args(args)
            .current_dir(if Path::new(dir).is_dir() { dir } else { "/" })
            .env_clear()
            .envs(env);
        if let Some(index) = index {
            cmd.env("GIT_INDEX_FILE", index);
        }
        let out = run_capped(cmd, timeout, cap);
        match out.outcome {
            ProbeOutcome::Exited(exit) => Ok(Output {
                code: exit.code,
                stdout: out.stdout,
                stderr: out.stderr,
            }),
            ProbeOutcome::TimedOut => Err(GitError {
                kind: GitErrorKind::TimedOut,
                message: format!("git {} took too long", args.first().copied().unwrap_or("")),
            }),
            ProbeOutcome::SpawnError(e) => Err(GitError {
                kind: GitErrorKind::Missing,
                message: format!("could not run git: {e}"),
            }),
            ProbeOutcome::NotFound | ProbeOutcome::Refused => Err(GitError {
                kind: GitErrorKind::Missing,
                message: "git was not found".into(),
            }),
        }
    }

    fn run(&self, dir: &str, args: &[&str]) -> Result<Output, GitError> {
        self.run_in(dir, args, TIMEOUT, OUTPUT_CAP)
    }

    /// Run and require success; returns stdout.
    fn must(&self, dir: &str, args: &[&str]) -> Result<String, GitError> {
        let out = self.run(dir, args)?;
        if out.ok() {
            Ok(out.text())
        } else {
            Err(GitError::failed(out.message()))
        }
    }

    /// `git merge-tree --write-tree` of two revisions.
    fn merge_revs(&self, repo: &str, ours: &str, theirs: &str) -> Result<MergeTree, GitError> {
        let out = self.run(
            repo,
            &[
                "merge-tree",
                "--write-tree",
                "--name-only",
                "--no-messages",
                ours,
                theirs,
            ],
        )?;
        let text = out.text();
        let mut lines = text.lines();
        let tree = lines.next().unwrap_or_default().trim().to_owned();
        match out.code {
            Some(0) if !tree.is_empty() => Ok(MergeTree::Clean { tree }),
            Some(1) => Ok(MergeTree::Conflicts {
                paths: lines
                    .take_while(|l| !l.is_empty())
                    .map(str::to_owned)
                    .collect(),
            }),
            _ => Err(GitError::failed(format!(
                "{} (switchyard needs git 2.38 or newer to merge)",
                out.message()
            ))),
        }
    }

    /// Fast forward a checkout to `to`. git refuses, changing nothing, when
    /// that would overwrite an uncommitted, untracked or ignored file.
    fn fast_forward(&self, checkout: &str, to: &str, autostash: &str) -> Result<Output, GitError> {
        self.run(
            checkout,
            &[
                "merge",
                "--ff-only",
                "--no-overwrite-ignore",
                "--quiet",
                autostash,
                to,
            ],
        )
    }

    /// Require a folder one repository could sensibly cover, and return its
    /// real path.
    fn require_project_folder(&self, path: &str) -> Result<std::path::PathBuf, GitError> {
        let dir = Path::new(path);
        if !dir.is_absolute() || !dir.is_dir() {
            return Err(not_a_repo(format!("{path} is not a folder")));
        }
        let real = std::fs::canonicalize(dir)
            .map_err(|e| GitError::failed(format!("could not open {path}: {e}")))?;
        let home = self.env().1.get("HOME").map(std::path::PathBuf::from);
        let home = home.map(|h| std::fs::canonicalize(&h).unwrap_or(h));
        if real.parent().is_none() || home.is_some_and(|h| h.starts_with(&real)) {
            return Err(not_a_repo(format!(
                "{path} holds far more than one project; choose a folder inside it"
            )));
        }
        Ok(real)
    }

    /// Require a folder that is outside every repository and fit to become one.
    fn require_plain(&self, path: &str) -> Result<(), GitError> {
        let real = self.require_project_folder(path)?;
        // Only git's own "there is none here or above" makes a folder plain.
        // A repository git won't open (another owner, a broken `.git`) must
        // never be initialized over.
        let out = self.run(path, &["rev-parse", "--git-dir"])?;
        if out.ok() {
            return Err(not_a_repo(format!(
                "{path} is a bare repository or git's own folder; choose a work tree"
            )));
        }
        let none_found =
            String::from_utf8_lossy(&out.stderr).contains("not a git repository (or any");
        if !none_found || std::fs::symlink_metadata(real.join(".git")).is_ok() {
            return Err(not_a_repo(format!(
                "git can't open the repository in {path}: {}",
                out.message()
            )));
        }
        Ok(())
    }

    /// List a folder's files with `ls-files` and these arguments, split from
    /// the repositories inside it.
    fn list_uncommitted(
        &self,
        path: &str,
        branch: String,
        args: &[&str],
    ) -> Result<Uncommitted, GitError> {
        let too_big =
            || GitError::failed(format!("{path} has too many files to make one repository"));
        let out = self
            .run_in(path, args, LIST_TIMEOUT, OUTPUT_CAP)
            .map_err(|e| match e.kind {
                GitErrorKind::TimedOut => too_big(),
                _ => e,
            })?;
        if !out.ok() {
            return Err(GitError::failed(out.message()));
        }
        if out.stdout.len() >= OUTPUT_CAP {
            return Err(too_big());
        }
        // git lists a repository inside the folder as one entry ending in `/`.
        let (nested, files): (Vec<String>, Vec<String>) = out
            .text()
            .split('\0')
            .filter(|p| !p.is_empty())
            .map(str::to_owned)
            .partition(|p| p.ends_with('/'));
        Ok(Uncommitted {
            branch,
            files,
            nested_repos: nested
                .iter()
                .map(|p| p.trim_end_matches('/').to_owned())
                .collect(),
        })
    }

    /// A path inside the repository's git dir, wherever that is.
    fn git_path(&self, repo: &str, name: &str) -> Result<std::path::PathBuf, GitError> {
        let text = self.must(repo, &["rev-parse", "--git-path", name])?;
        Ok(Path::new(repo).join(text.trim_end_matches('\n')))
    }

    /// Write the ignore rules, then stage and commit everything. May fail
    /// halfway; callers put the folder back.
    fn commit_everything(&self, path: &str, first: &FirstCommit) -> Result<(), GitError> {
        let write = |file: &Path, lines: &[String]| {
            append_lines(file, lines)
                .map_err(|e| GitError::failed(format!("could not write {}: {e}", file.display())))
        };
        write(&self.git_path(path, "info/exclude")?, &first.exclude)?;
        write(&Path::new(path).join(".gitignore"), &first.gitignore)?;
        for args in [
            &["add", "-A"][..],
            &["commit", "--quiet", "--allow-empty", "-m", &first.message][..],
        ] {
            let out = self.run_in(path, args, FIRST_COMMIT_TIMEOUT, OUTPUT_CAP)?;
            if !out.ok() {
                return Err(GitError::failed(out.message()));
            }
        }
        Ok(())
    }

    /// Unstage files these patterns match: ignore rules alone don't apply to
    /// a file that is already staged. The files stay on disk.
    fn unstage_ignored(&self, repo: &str, patterns: &[String]) -> Result<(), GitError> {
        if patterns.is_empty() {
            return Ok(());
        }
        let mut args = vec!["ls-files", "--cached", "--ignored", "-z"];
        for p in patterns {
            args.extend(["-x", p]);
        }
        let staged = self.must(repo, &args)?;
        if staged.is_empty() {
            return Ok(());
        }
        let list = temp_file(&staged)?;
        let from = format!("--pathspec-from-file={}", list.display());
        let result = self.must(
            repo,
            &[
                "--literal-pathspecs",
                "rm",
                "--cached",
                "--force",
                "--quiet",
                &from,
                "--pathspec-file-nul",
            ],
        );
        let _ = std::fs::remove_file(&list);
        result.map(|_| ())
    }

    /// Files `from..to` adds that already sit untracked (or ignored) in the checkout.
    fn untracked_in_the_way(
        &self,
        checkout: &str,
        from: &str,
        to: &str,
    ) -> Result<Vec<String>, GitError> {
        let added = self.must(
            checkout,
            &[
                "diff",
                "--name-only",
                "--no-renames",
                "--diff-filter=A",
                "-z",
                from,
                to,
            ],
        )?;
        let index = self.must(checkout, &["ls-files", "-z"])?;
        let tracked: HashSet<&str> = index.split('\0').collect();
        Ok(added
            .split('\0')
            .filter(|p| !p.is_empty() && !tracked.contains(p))
            .filter(|p| {
                std::fs::symlink_metadata(Path::new(checkout).join(p)).is_ok_and(|m| !m.is_dir())
            })
            .map(str::to_owned)
            .collect())
    }
}

/// Untracked files whose lines are counted; more only count as files.
const STAT_FILES: usize = 500;
/// Largest untracked file whose lines are counted, in bytes.
const STAT_FILE_BYTES: u64 = 1024 * 1024;

/// Lines in a small text file; 0 for anything else.
fn count_lines(file: &Path) -> u32 {
    let small =
        std::fs::symlink_metadata(file).is_ok_and(|m| m.is_file() && m.len() <= STAT_FILE_BYTES);
    let Some(bytes) = small.then(|| std::fs::read(file).ok()).flatten() else {
        return 0;
    };
    if bytes.contains(&0) {
        return 0;
    }
    let ends = bytes.iter().filter(|b| **b == b'\n').count();
    let last = usize::from(bytes.last().is_some_and(|b| *b != b'\n'));
    u32::try_from(ends + last).unwrap_or(u32::MAX)
}

fn not_a_repo(message: impl Into<String>) -> GitError {
    GitError {
        kind: GitErrorKind::NotARepo,
        message: message.into(),
    }
}

/// Add lines to the end of a file, making it if needed. No lines, no file.
fn append_lines(file: &Path, lines: &[String]) -> std::io::Result<()> {
    if lines.is_empty() {
        return Ok(());
    }
    if let Some(dir) = file.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let mut text = match std::fs::read(file) {
        Ok(bytes) => bytes,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Vec::new(),
        Err(e) => return Err(e),
    };
    if !text.is_empty() && !text.ends_with(b"\n") {
        text.push(b'\n');
    }
    for line in lines {
        text.extend_from_slice(line.as_bytes());
        text.push(b'\n');
    }
    std::fs::write(file, text)
}

/// Files as they were (`None`: not there), to put back if a step fails.
struct Saved(Vec<(std::path::PathBuf, Option<Vec<u8>>)>);

impl Saved {
    fn new(files: impl IntoIterator<Item = std::path::PathBuf>) -> Result<Self, GitError> {
        files
            .into_iter()
            .map(|file| match std::fs::read(&file) {
                Ok(bytes) => Ok((file, Some(bytes))),
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok((file, None)),
                Err(e) => Err(GitError::failed(format!(
                    "could not read {}: {e}",
                    file.display()
                ))),
            })
            .collect::<Result<_, _>>()
            .map(Self)
    }

    fn restore(&self) {
        for (file, before) in &self.0 {
            if std::fs::read(file).ok() == *before {
                continue;
            }
            let put_back = match before {
                Some(bytes) => std::fs::write(file, bytes),
                None => std::fs::remove_file(file),
            };
            if let Err(err) = put_back {
                tracing::warn!(%err, "could not put a file back after a failed first commit");
            }
        }
    }
}

/// A private temp folder, removed when dropped.
struct TempDir(std::path::PathBuf);

impl TempDir {
    fn new() -> Result<Self, GitError> {
        let name = format!("switchyard-{}-{}", std::process::id(), uuid_like());
        let path = std::env::temp_dir().join(name);
        std::fs::DirBuilder::new()
            .mode(0o700)
            .create(&path)
            .map_err(|e| GitError::failed(format!("could not make a temp folder: {e}")))?;
        Ok(Self(path))
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// Write `text` to a private temp file and return its path.
fn temp_file(text: &str) -> Result<std::path::PathBuf, GitError> {
    let dir = std::env::temp_dir();
    let name = format!("switchyard-{}-{}.patch", std::process::id(), uuid_like());
    let path = dir.join(name);
    let mut file = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(&path)
        .map_err(|e| GitError::failed(format!("could not write a temp patch: {e}")))?;
    file.write_all(text.as_bytes())
        .map_err(|e| GitError::failed(format!("could not write a temp patch: {e}")))?;
    Ok(path)
}

fn uuid_like() -> String {
    let mut bytes = [0_u8; 8];
    let _ = getrandom::fill(&mut bytes);
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

impl Git for GitCli {
    fn repo_info(&self, path: &str) -> Result<RepoInfo, GitError> {
        let dir = Path::new(path);
        if !dir.is_dir() {
            return Err(not_a_repo(format!("{path} is not a folder")));
        }
        let out = self.run(
            path,
            &["rev-parse", "--is-bare-repository", "--show-toplevel"],
        )?;
        if !out.ok() {
            return Err(not_a_repo(format!("{path} is not inside a git repository")));
        }
        let text = out.text();
        let mut lines = text.lines();
        if lines.next() == Some("true") {
            return Err(not_a_repo(
                "bare repositories have no work tree to branch from",
            ));
        }
        let top = lines
            .next()
            .filter(|l| !l.is_empty())
            .ok_or_else(|| not_a_repo(format!("{path} is not inside a git work tree")))?;
        let toplevel = std::fs::canonicalize(top)
            .map(|p| p.to_string_lossy().into_owned())
            .unwrap_or_else(|_| top.to_owned());
        let current = self.run(&toplevel, &["symbolic-ref", "--quiet", "--short", "HEAD"])?;
        let origin = self.run(
            &toplevel,
            &[
                "symbolic-ref",
                "--quiet",
                "--short",
                "refs/remotes/origin/HEAD",
            ],
        )?;
        let has_commits = self
            .run(&toplevel, &["rev-parse", "--verify", "--quiet", "HEAD"])?
            .ok()
            || !self
                .must(&toplevel, &["for-each-ref", "--count=1"])?
                .is_empty();
        Ok(RepoInfo {
            has_commits,
            current_branch: current
                .ok()
                .then(|| current.line())
                .filter(|b| !b.is_empty()),
            origin_head: origin
                .ok()
                .then(|| origin.line())
                .and_then(|b| b.strip_prefix("origin/").map(str::to_owned)),
            toplevel,
        })
    }

    fn plain_folder(&self, path: &str) -> Result<Uncommitted, GitError> {
        self.require_plain(path)?;
        let configured = self.run(path, &["config", "--get", "init.defaultBranch"])?;
        let branch = Some(configured.line())
            .filter(|b| configured.ok() && is_safe_branch(b))
            .unwrap_or_else(|| "main".to_owned());
        // An empty repository elsewhere, pointed at the folder, lets git apply
        // its own ignore rules without writing anything there.
        let temp = TempDir::new()?;
        let temp_path = temp.0.to_string_lossy().into_owned();
        self.must(&temp_path, &["init", "--quiet"])?;
        let git_dir = format!("--git-dir={temp_path}/.git");
        self.list_uncommitted(
            path,
            branch,
            &[
                &git_dir,
                "--work-tree=.",
                "ls-files",
                "--others",
                "--exclude-standard",
                "-z",
            ],
        )
    }

    fn init_repo(&self, path: &str, first: &FirstCommit) -> Result<(), GitError> {
        self.require_plain(path)?;
        let saved = Saved::new([Path::new(path).join(".gitignore")])?;
        self.must(path, &["init", "--quiet", "-b", &first.branch])
            .and_then(|_| self.commit_everything(path, first))
            .inspect_err(|_| {
                // `require_plain` saw no `.git` here, so this one is ours.
                let _ = std::fs::remove_dir_all(Path::new(path).join(".git"));
                saved.restore();
            })
    }

    fn empty_repo(&self, repo: &str) -> Result<Uncommitted, GitError> {
        let root = self.require_project_folder(repo)?;
        let branch = self
            .must(repo, &["symbolic-ref", "--short", "HEAD"])?
            .trim()
            .to_owned();
        let mut found = self.list_uncommitted(
            repo,
            branch,
            &[
                "ls-files",
                "--cached",
                "--others",
                "--exclude-standard",
                "-z",
            ],
        )?;
        // The index may hold files since deleted, which won't be committed,
        // and submodules, which are folders.
        found
            .files
            .retain(|f| std::fs::symlink_metadata(root.join(f)).is_ok_and(|m| !m.is_dir()));
        Ok(found)
    }

    fn commit_empty_repo(&self, repo: &str, first: &FirstCommit) -> Result<(), GitError> {
        let root = self.require_project_folder(repo)?;
        if self.repo_info(repo)?.has_commits {
            return Err(GitError::failed(format!("{repo} already has commits")));
        }
        self.clear_stale_lock(repo, STALE_LOCK_MS)?;
        let head = self.must(repo, &["symbolic-ref", "HEAD"])?;
        let saved = Saved::new([
            root.join(".gitignore"),
            self.git_path(repo, "info/exclude")?,
            self.git_path(repo, "index")?,
        ])?;
        let target = format!("refs/heads/{}", first.branch);
        self.must(repo, &["symbolic-ref", "HEAD", &target])
            .and_then(|_| self.unstage_ignored(repo, &first.gitignore))
            .and_then(|()| self.commit_everything(repo, first))
            .inspect_err(|_| {
                saved.restore();
                let _ = self.run(repo, &["symbolic-ref", "HEAD", head.trim()]);
            })
    }

    fn resolve_commit(&self, repo: &str, rev: &str) -> Result<String, GitError> {
        let spec = format!("{rev}^{{commit}}");
        let out = self.run(
            repo,
            &[
                "rev-parse",
                "--verify",
                "--quiet",
                "--end-of-options",
                &spec,
            ],
        )?;
        if out.ok() && !out.line().is_empty() {
            Ok(out.line())
        } else {
            Err(GitError::failed(format!(
                "{rev} is not a branch, tag or commit in this repository"
            )))
        }
    }

    fn branches(&self, repo: &str) -> Result<Vec<String>, GitError> {
        let text = self.must(
            repo,
            &[
                "for-each-ref",
                "--format=%(refname:short)",
                "--sort=refname",
                "refs/heads",
            ],
        )?;
        Ok(text
            .lines()
            .map(str::to_owned)
            .filter(|l| !l.is_empty())
            .collect())
    }

    fn worktree_add(
        &self,
        repo: &str,
        path: &str,
        branch: &str,
        commit: &str,
    ) -> Result<(), GitError> {
        if let Some(parent) = Path::new(path).parent() {
            std::fs::DirBuilder::new()
                .recursive(true)
                .mode(0o700)
                .create(parent)
                .map_err(|e| {
                    GitError::failed(format!("could not create {}: {e}", parent.display()))
                })?;
        }
        if Path::new(path).exists() {
            return Err(GitError::failed(format!("{path} already exists")));
        }
        self.must(
            repo,
            &["worktree", "add", "--quiet", "-b", branch, path, commit],
        )
        .map(|_| ())
    }

    fn worktree_remove(&self, repo: &str, path: &str) -> Result<(), GitError> {
        if !Path::new(path).exists() {
            let _ = self.run(repo, &["worktree", "prune"]);
            return Ok(());
        }
        let out = self.run(repo, &["worktree", "remove", "--force", "--force", path])?;
        let _ = self.run(repo, &["worktree", "prune"]);
        if out.ok() || !Path::new(path).exists() {
            Ok(())
        } else {
            Err(GitError::failed(out.message()))
        }
    }

    fn branch_delete(&self, repo: &str, branch: &str) -> Result<(), GitError> {
        let out = self.run(repo, &["branch", "-D", branch])?;
        if out.ok() || String::from_utf8_lossy(&out.stderr).contains("not found") {
            Ok(())
        } else {
            Err(GitError::failed(out.message()))
        }
    }

    fn is_dirty(&self, worktree: &str) -> Result<bool, GitError> {
        let text = self.must(
            worktree,
            &["status", "--porcelain=v1", "--untracked-files=normal"],
        )?;
        Ok(!text.trim().is_empty())
    }

    fn diff_patch(
        &self,
        worktree: &str,
        base: &str,
        max_bytes: usize,
    ) -> Result<(String, bool), GitError> {
        let out = self.run_in(
            worktree,
            &[
                "diff",
                "--no-color",
                "--no-ext-diff",
                "--no-textconv",
                "-M",
                "--src-prefix=a/",
                "--dst-prefix=b/",
                base,
                "--",
            ],
            TIMEOUT,
            max_bytes + 1,
        )?;
        if !out.ok() {
            return Err(GitError::failed(out.message()));
        }
        let mut text = out.text();
        let cut = text.len() > max_bytes;
        if cut {
            let mut end = max_bytes.min(text.len());
            while !text.is_char_boundary(end) {
                end -= 1;
            }
            let end = text[..end].rfind("\ndiff --git ").map_or(end, |i| i + 1);
            text.truncate(end);
        }
        Ok((text, cut))
    }

    fn diff_stat(&self, worktree: &str, base: &str) -> Result<DiffStat, GitError> {
        let tracked = self.must(
            worktree,
            &[
                "diff",
                "--numstat",
                "--no-ext-diff",
                "--no-textconv",
                "-M",
                base,
                "--",
            ],
        )?;
        let mut stat = DiffStat::default();
        for line in tracked.lines() {
            // A binary file counts as `-` lines.
            let mut fields = line.split('\t').map(|n| n.parse::<u32>().unwrap_or(0));
            stat.files += 1;
            stat.additions = stat.additions.saturating_add(fields.next().unwrap_or(0));
            stat.deletions = stat.deletions.saturating_add(fields.next().unwrap_or(0));
        }
        for (i, path) in self.untracked(worktree)?.iter().enumerate() {
            stat.files += 1;
            if i < STAT_FILES {
                let lines = count_lines(&Path::new(worktree).join(path));
                stat.additions = stat.additions.saturating_add(lines);
            }
        }
        Ok(stat)
    }

    fn untracked(&self, worktree: &str) -> Result<Vec<String>, GitError> {
        let text = self.must(
            worktree,
            &["ls-files", "--others", "--exclude-standard", "-z"],
        )?;
        Ok(text
            .split('\0')
            .filter(|p| !p.is_empty())
            .map(str::to_owned)
            .collect())
    }

    fn untracked_patch(
        &self,
        worktree: &str,
        path: &str,
        max_bytes: usize,
    ) -> Result<String, GitError> {
        let out = self.run_in(
            worktree,
            &[
                "diff",
                "--no-color",
                "--no-index",
                "--src-prefix=a/",
                "--dst-prefix=b/",
                "--",
                "/dev/null",
                path,
            ],
            TIMEOUT,
            max_bytes + 1,
        )?;
        // `--no-index` exits 1 when the files differ, which they always do.
        if out.code != Some(0) && out.code != Some(1) {
            return Err(GitError::failed(out.message()));
        }
        let mut text = out.text();
        if text.len() > max_bytes {
            text.truncate(text[..max_bytes.min(text.len())].rfind('\n').unwrap_or(0));
        }
        Ok(text)
    }

    fn head(&self, worktree: &str) -> Result<String, GitError> {
        Ok(self
            .must(worktree, &["rev-parse", "HEAD"])?
            .trim()
            .to_owned())
    }

    fn count_ahead(&self, repo: &str, from: &str, to: &str) -> Result<u32, GitError> {
        let range = format!("{from}..refs/heads/{to}");
        let text = self.must(repo, &["rev-list", "--count", &range])?;
        Ok(text.trim().parse().unwrap_or(0))
    }

    fn commit_all(&self, worktree: &str, message: &str) -> Result<bool, GitError> {
        self.clear_stale_lock(worktree, STALE_LOCK_MS)?;
        self.must(worktree, &["add", "-A"])?;
        let staged = self.run(worktree, &["diff", "--cached", "--quiet"])?;
        if staged.ok() {
            return Ok(false);
        }
        self.must(worktree, &["commit", "--quiet", "-m", message])?;
        Ok(true)
    }

    fn snapshot(&self, worktree: &str) -> Result<String, GitError> {
        let dir = TempDir::new()?;
        let index = dir.0.join("index");
        // Starting from the work tree's own index, files it knows to be
        // unchanged are not read again.
        match std::fs::copy(self.git_path(worktree, "index")?, &index) {
            Ok(_) => {}
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => {
                return Err(GitError::failed(format!("could not read git's index: {e}")));
            }
        }
        let on_copy = |args: &[&str]| {
            let out = self.run_with(worktree, args, Some(&index), TIMEOUT, OUTPUT_CAP)?;
            if out.ok() {
                Ok(out.line())
            } else {
                Err(GitError::failed(out.message()))
            }
        };
        on_copy(&["add", "-A"])?;
        let tree = on_copy(&["write-tree"])?;
        let head = self.head(worktree)?;
        self.commit_tree(worktree, &tree, &[head], "switchyard: work in progress")
    }

    fn merge_tree(&self, repo: &str, base: &str, theirs: &str) -> Result<MergeTree, GitError> {
        self.merge_revs(repo, base, theirs)
    }

    fn commit_tree(
        &self,
        repo: &str,
        tree: &str,
        parents: &[String],
        message: &str,
    ) -> Result<String, GitError> {
        let mut args: Vec<&str> = vec!["commit-tree", tree];
        for p in parents {
            args.push("-p");
            args.push(p);
        }
        args.push("-m");
        args.push(message);
        Ok(self.must(repo, &args)?.trim().to_owned())
    }

    fn update_ref(&self, repo: &str, name: &str, new: &str, old: &str) -> Result<(), GitError> {
        self.must(
            repo,
            &["update-ref", "-m", "switchyard: merge", name, new, old],
        )
        .map(|_| ())
    }

    fn worktree_of_branch(&self, repo: &str, branch: &str) -> Result<Option<String>, GitError> {
        let text = self.must(repo, &["worktree", "list", "--porcelain"])?;
        let want = format!("branch refs/heads/{branch}");
        let mut current: Option<String> = None;
        for line in text.lines() {
            if let Some(path) = line.strip_prefix("worktree ") {
                current = Some(path.to_owned());
            } else if line == want {
                return Ok(current);
            }
        }
        Ok(None)
    }

    fn merge_in_checkout(
        &self,
        checkout: &str,
        branch: &str,
        squash: bool,
        message: &str,
    ) -> Result<String, GitError> {
        if squash {
            let out = self.run(checkout, &["merge", "--squash", branch])?;
            if !out.ok() {
                let _ = self.run(checkout, &["reset", "--merge"]);
                return Err(GitError::failed(out.message()));
            }
            let commit = self.run(checkout, &["commit", "--quiet", "-m", message])?;
            if !commit.ok() {
                let _ = self.run(checkout, &["reset", "--merge"]);
                return Err(GitError::failed(commit.message()));
            }
        } else {
            let out = self.run(
                checkout,
                &["merge", "--no-ff", "--no-edit", "-m", message, branch],
            )?;
            if !out.ok() {
                let _ = self.run(checkout, &["merge", "--abort"]);
                return Err(GitError::failed(out.message()));
            }
        }
        self.head(checkout)
    }

    fn advance_checkout(&self, checkout: &str, from: &str, to: &str) -> Result<Advance, GitError> {
        // A fast forward leaves every file the commits don't touch alone,
        // staged or not, so most uncommitted changes never get in the way.
        let plain = self.fast_forward(checkout, to, "--no-autostash")?;
        if plain.ok() {
            return Ok(Advance::Done);
        }
        // Try the combination in memory first, so an autostash that would
        // leave conflict markers in the user's files is never started.
        let paths = self.advance_blockers(checkout, from, to)?;
        if !paths.is_empty() {
            return Ok(Advance::Blocked { paths });
        }
        let out = self.fast_forward(checkout, to, "--autostash")?;
        if out.ok() {
            Ok(Advance::Done)
        } else {
            Err(GitError::failed(out.message()))
        }
    }

    fn advance_blockers(
        &self,
        checkout: &str,
        from: &str,
        to: &str,
    ) -> Result<Vec<String>, GitError> {
        let paths = self.untracked_in_the_way(checkout, from, to)?;
        if !paths.is_empty() {
            return Ok(paths);
        }
        // `stash create` only writes a commit object: the stash list, index
        // and files stay as they are. It prints nothing when nothing is dirty.
        let local = self.must(checkout, &["stash", "create"])?.trim().to_owned();
        if local.is_empty() {
            return Ok(Vec::new());
        }
        match self.merge_revs(checkout, to, &local)? {
            MergeTree::Clean { .. } => Ok(Vec::new()),
            MergeTree::Conflicts { paths } => Ok(paths),
        }
    }

    fn apply_patch(&self, worktree: &str, patch: &str, reverse: bool) -> Result<(), GitError> {
        self.clear_stale_lock(worktree, STALE_LOCK_MS)?;
        let file = temp_file(patch)?;
        let path = file.to_string_lossy().into_owned();
        let mut args = vec!["apply", "--recount", "--whitespace=nowarn"];
        if reverse {
            args.push("--reverse");
        }
        args.push(&path);
        let result = self.must(worktree, &args).map(|_| ());
        let _ = std::fs::remove_file(&file);
        result
    }

    fn read(&self, worktree: &str, args: &[String]) -> Result<String, GitError> {
        let Some(first) = args.first() else {
            return Err(GitError::failed("no git command"));
        };
        if !READ_ONLY_COMMANDS.contains(&first.as_str()) {
            return Err(GitError::failed(format!("git {first} is not allowed here")));
        }
        let refs: Vec<&str> = args.iter().map(String::as_str).collect();
        self.must(worktree, &refs)
    }

    fn push(&self, worktree: &str, remote: &str, branch: &str) -> Result<String, GitError> {
        let spec = format!("{branch}:{branch}");
        let out = self.run_in(
            worktree,
            &["push", "--porcelain", "-u", remote, &spec],
            PUSH_TIMEOUT,
            OUTPUT_CAP,
        )?;
        if out.ok() {
            Ok(out.text())
        } else {
            Err(GitError::failed(out.message()))
        }
    }

    fn version(&self) -> Result<String, GitError> {
        let text = self.must("/", &["--version"])?;
        text.split_whitespace()
            .find(|w| w.chars().next().is_some_and(|c| c.is_ascii_digit()))
            .map(str::to_owned)
            .ok_or_else(|| GitError::failed("git --version gave no version"))
    }

    fn common_dir(&self, repo: &str) -> Result<String, GitError> {
        let text = self.must(
            repo,
            &["rev-parse", "--path-format=absolute", "--git-common-dir"],
        )?;
        let dir = text.trim();
        Ok(std::fs::canonicalize(dir)
            .map(|p| p.to_string_lossy().into_owned())
            .unwrap_or_else(|_| dir.to_owned()))
    }

    fn clear_stale_lock(&self, worktree: &str, max_age_ms: u64) -> Result<bool, GitError> {
        let text = self.must(
            worktree,
            &["rev-parse", "--path-format=absolute", "--git-dir"],
        )?;
        let lock = Path::new(text.trim()).join("index.lock");
        let Ok(meta) = std::fs::metadata(&lock) else {
            return Ok(false);
        };
        let age = meta
            .modified()
            .ok()
            .and_then(|m| m.elapsed().ok())
            .map_or(u128::MAX, |d| d.as_millis());
        if age < u128::from(max_age_ms) {
            return Ok(false);
        }
        std::fs::remove_file(&lock)
            .map_err(|e| GitError::failed(format!("could not remove a stale git lock: {e}")))?;
        tracing::info!("removed a stale git index lock");
        Ok(true)
    }

    fn remotes(&self, repo: &str) -> Result<Vec<(String, String)>, GitError> {
        let text = self.must(repo, &["remote", "-v"])?;
        let mut out: Vec<(String, String)> = Vec::new();
        for line in text.lines() {
            let mut parts = line.split_whitespace();
            if let (Some(name), Some(url), Some("(fetch)")) =
                (parts.next(), parts.next(), parts.next())
            {
                out.push((name.to_owned(), url.to_owned()));
            }
        }
        Ok(out)
    }
}
