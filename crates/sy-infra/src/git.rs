//! `GitCli`: sy-core's `Git` port on the system `git` CLI (spec 0007, AC-11).
//!
//! Every call is an argument array, never a shell string, with the login
//! environment plus `GIT_TERMINAL_PROMPT=0`, `LC_ALL=C` and
//! `GIT_OPTIONAL_LOCKS=0`, a timeout that kills the whole process group,
//! and output capped.

use std::collections::BTreeMap;
use std::io::Write as _;
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};
use std::path::Path;
use std::process::Command;
use std::sync::{Arc, OnceLock};
use std::time::Duration;

use sy_adapter_api::ProbeOutcome;
use sy_core::agents::ports::LoginEnv;
use sy_core::git::{Git, GitError, GitErrorKind, MergeTree, READ_ONLY_COMMANDS, RepoInfo};

use crate::agents::FALLBACK_PATH;
use crate::agents::process::run_capped;

/// How long one git call may take.
const TIMEOUT: Duration = Duration::from_secs(60);
/// How long a push may take.
const PUSH_TIMEOUT: Duration = Duration::from_secs(180);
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
}

fn not_a_repo(message: impl Into<String>) -> GitError {
    GitError {
        kind: GitErrorKind::NotARepo,
        message: message.into(),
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
        Ok(RepoInfo {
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

    fn merge_tree(&self, repo: &str, base: &str, branch: &str) -> Result<MergeTree, GitError> {
        let branch_ref = format!("refs/heads/{branch}");
        let out = self.run(
            repo,
            &[
                "merge-tree",
                "--write-tree",
                "--name-only",
                "--no-messages",
                base,
                &branch_ref,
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
