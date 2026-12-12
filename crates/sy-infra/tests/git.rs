#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "test helpers panic on setup failure"
)]

//! `GitCli` against real repositories (spec 0007, AC-9): moving a checkout
//! that has uncommitted changes onto a merge commit; and AC-14: making a
//! plain folder a repository.

use std::path::Path;
use std::process::Command;
use std::sync::Arc;

use sy_core::git::{Advance, FirstCommit, Git as _, GitErrorKind, MergeTree};
use sy_infra::agents::InheritedEnv;
use sy_infra::git::GitCli;

/// A repository on `main` with a merge of `feature` ready but not applied.
/// `feature` changes the last line of `shared.txt` and adds `new.txt`.
struct Repo {
    dir: tempfile::TempDir,
    git: GitCli,
    base: String,
    merge: String,
}

impl Repo {
    fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        run(dir.path(), &["init", "-q", "-b", "main"]);
        run(dir.path(), &["config", "user.name", "Test"]);
        run(dir.path(), &["config", "user.email", "test@example.com"]);
        let lines = |last: &str| format!("first\n{}{last}\n", "middle\n".repeat(10));
        std::fs::write(dir.path().join("shared.txt"), lines("last")).unwrap();
        std::fs::write(dir.path().join("mine.txt"), "mine\n").unwrap();
        std::fs::write(dir.path().join("gone.txt"), "gone\n").unwrap();
        run(dir.path(), &["add", "-A"]);
        run(dir.path(), &["commit", "-qm", "base"]);
        run(dir.path(), &["checkout", "-qb", "feature"]);
        std::fs::write(dir.path().join("shared.txt"), lines("agent")).unwrap();
        std::fs::write(dir.path().join("new.txt"), "agent\n").unwrap();
        run(dir.path(), &["add", "-A"]);
        run(dir.path(), &["commit", "-qm", "feature"]);
        run(dir.path(), &["checkout", "-q", "main"]);

        let git = GitCli::new(Arc::new(InheritedEnv::capture()));
        let path = dir.path().to_str().unwrap().to_owned();
        let base = git.head(&path).unwrap();
        let MergeTree::Clean { tree } = git.merge_tree(&path, "main", "feature").unwrap() else {
            panic!("the fixture merges cleanly");
        };
        let parents = [
            base.clone(),
            git.resolve_commit(&path, "refs/heads/feature").unwrap(),
        ];
        let merge = git.commit_tree(&path, &tree, &parents, "merge").unwrap();
        Self {
            dir,
            git,
            base,
            merge,
        }
    }

    fn advance(&self) -> Advance {
        self.git
            .advance_checkout(self.dir.path().to_str().unwrap(), &self.base, &self.merge)
            .unwrap()
    }

    fn write(&self, name: &str, text: &str) {
        std::fs::write(self.dir.path().join(name), text).unwrap();
    }

    fn read(&self, name: &str) -> String {
        std::fs::read_to_string(self.dir.path().join(name)).unwrap()
    }

    fn git(&self, args: &[&str]) -> String {
        run(self.dir.path(), args)
    }

    /// The branch, status and shared file: everything a refusal must not touch.
    fn state(&self) -> (String, String, String) {
        (
            self.git(&["rev-parse", "main"]),
            self.git(&["status", "--porcelain"]),
            self.read("shared.txt"),
        )
    }
}

fn run(dir: &Path, args: &[&str]) -> String {
    let out = Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(args)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8(out.stdout).unwrap()
}

#[test]
fn unrelated_uncommitted_changes_should_survive_exactly_as_they_were() {
    let repo = Repo::new();
    repo.write("mine.txt", "edited\n");
    repo.write("staged.txt", "staged\n");
    repo.git(&["add", "staged.txt"]);
    std::fs::remove_file(repo.dir.path().join("gone.txt")).unwrap();
    repo.write("untracked image.png", "png");
    let status = repo.git(&["status", "--porcelain"]);

    assert_eq!(repo.advance(), Advance::Done);

    assert_eq!(repo.git(&["rev-parse", "main"]).trim(), repo.merge);
    assert_eq!(repo.git(&["status", "--porcelain"]), status);
    assert_eq!(repo.read("new.txt"), "agent\n");
    assert_eq!(repo.read("mine.txt"), "edited\n");
}

#[test]
fn edits_to_other_lines_of_a_merged_file_should_be_combined() {
    let repo = Repo::new();
    repo.write(
        "shared.txt",
        &repo.read("shared.txt").replace("first", "mine"),
    );

    assert_eq!(repo.advance(), Advance::Done);

    let shared = repo.read("shared.txt");
    assert!(
        shared.starts_with("mine\n") && shared.ends_with("agent\n"),
        "{shared}"
    );
    assert_eq!(repo.git(&["status", "--porcelain"]), " M shared.txt\n");
    assert_eq!(repo.git(&["stash", "list"]), "");
}

#[test]
fn a_clashing_edit_should_block_by_name_and_change_nothing() {
    let repo = Repo::new();
    repo.write(
        "shared.txt",
        &repo.read("shared.txt").replace("last", "mine"),
    );
    let before = repo.state();

    assert_eq!(
        repo.advance(),
        Advance::Blocked {
            paths: vec!["shared.txt".into()]
        }
    );
    assert_eq!(repo.state(), before);
    assert_eq!(repo.git(&["stash", "list"]), "");
}

#[test]
fn an_untracked_or_ignored_file_in_the_way_should_block_by_name() {
    for ignored in [false, true] {
        let repo = Repo::new();
        repo.write("new.txt", "mine\n");
        if ignored {
            repo.write(".git/info/exclude", "new.txt\n");
        }
        let before = repo.state();

        assert_eq!(
            repo.advance(),
            Advance::Blocked {
                paths: vec!["new.txt".into()]
            },
            "ignored: {ignored}"
        );
        assert_eq!(repo.state(), before);
        assert_eq!(repo.read("new.txt"), "mine\n");
    }
}

// ---- initializing a folder (AC-14) ----

/// git for a user whose home is `home`, with this global config.
fn git_for(home: &Path, config: &str) -> GitCli {
    std::fs::write(home.join(".gitconfig"), config).unwrap();
    GitCli::new(Arc::new(InheritedEnv::from_vars(vec![
        ("PATH".into(), std::env::var("PATH").unwrap()),
        ("HOME".into(), home.to_str().unwrap().into()),
        ("GIT_CONFIG_NOSYSTEM".into(), "1".into()),
    ])))
}

const IDENTITY: &str = "[user]\nname = Test\nemail = test@example.com\n";

fn init_with(message: &str) -> FirstCommit {
    FirstCommit {
        branch: "trunk".into(),
        message: message.into(),
        gitignore: vec!["node_modules/".into()],
        exclude: vec!["/own\\ repo/".into()],
    }
}

/// Every entry in a folder, so a test can prove nothing was left behind.
fn entries(dir: &Path) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap().file_name().into_string().unwrap())
        .collect();
    names.sort();
    names
}

#[test]
fn a_plain_folder_should_be_listed_without_writing_to_it_then_committed() {
    let home = tempfile::tempdir().unwrap();
    let git = git_for(
        home.path(),
        &format!("{IDENTITY}[init]\ndefaultBranch = trunk\n"),
    );
    let dir = home.path().join("my project");
    std::fs::create_dir_all(dir.join("node_modules/a")).unwrap();
    std::fs::write(dir.join("node_modules/a/index.js"), "x").unwrap();
    std::fs::write(dir.join("read me.md"), "hi\n").unwrap();
    std::fs::write(dir.join("skip.log"), "log\n").unwrap();
    // No newline at the end: added patterns must still get their own line.
    std::fs::write(dir.join(".gitignore"), "*.log").unwrap();
    // A nested repository with no commit makes a bare `git add -A` fail.
    std::fs::create_dir(dir.join("own repo")).unwrap();
    run(&dir.join("own repo"), &["init", "-q"]);
    std::fs::write(dir.join("own repo/file"), "x").unwrap();
    let path = dir.to_str().unwrap();
    let before = entries(&dir);

    let folder = git.plain_folder(path).unwrap();

    assert_eq!(folder.branch, "trunk");
    assert_eq!(
        folder.files,
        [".gitignore", "node_modules/a/index.js", "read me.md"]
    );
    assert_eq!(folder.nested_repos, ["own repo"]);
    assert_eq!(entries(&dir), before);

    git.init_repo(path, &init_with("First")).unwrap();

    assert_eq!(
        run(&dir, &["ls-tree", "-r", "--name-only", "trunk"]),
        ".gitignore\nread me.md\n"
    );
    assert_eq!(run(&dir, &["log", "--format=%s"]), "First\n");
    assert_eq!(run(&dir, &["status", "--porcelain"]), "");
    assert_eq!(
        std::fs::read_to_string(dir.join(".gitignore")).unwrap(),
        "*.log\nnode_modules/\n"
    );
    assert!(dir.join("own repo/.git").is_dir());
    assert!(git.plain_folder(path).is_err(), "it is a repository now");
}

#[test]
fn a_failed_first_commit_should_put_the_folder_back() {
    let home = tempfile::tempdir().unwrap();
    // No name or email, and git told not to guess one.
    let git = git_for(home.path(), "[user]\nuseConfigOnly = true\n");
    for gitignore in [None, Some("*.log")] {
        let dir = home.path().join(format!("p{}", gitignore.is_some()));
        std::fs::create_dir(&dir).unwrap();
        std::fs::write(dir.join("a.txt"), "a").unwrap();
        if let Some(text) = gitignore {
            std::fs::write(dir.join(".gitignore"), text).unwrap();
        }
        let before = entries(&dir);

        let err = git
            .init_repo(dir.to_str().unwrap(), &init_with("First"))
            .unwrap_err();

        assert!(err.message.contains("tell me who you are"), "{err}");
        assert_eq!(entries(&dir), before);
        assert_eq!(
            std::fs::read_to_string(dir.join(".gitignore")).ok(),
            gitignore.map(str::to_owned)
        );
    }
}

#[test]
fn folders_no_repository_belongs_in_should_be_refused_untouched() {
    let outer = tempfile::tempdir().unwrap();
    let home = outer.path().join("home");
    let broken = home.join("broken");
    let repo = home.join("repo");
    std::fs::create_dir_all(&broken).unwrap();
    std::fs::create_dir_all(repo.join("sub")).unwrap();
    let git = git_for(&home, IDENTITY);
    std::fs::write(broken.join(".git"), "gitdir: /nowhere\n").unwrap();
    run(&repo, &["init", "-q"]);
    for dir in [
        outer.path(),
        &home,
        &broken,
        &repo,
        &repo.join("sub"),
        &home.join("missing"),
    ] {
        let path = dir.to_str().unwrap();
        let err = git.init_repo(path, &init_with("First")).unwrap_err();
        assert_eq!(err.kind, GitErrorKind::NotARepo, "{path}: {err}");
        assert_eq!(
            git.plain_folder(path).unwrap_err().kind,
            GitErrorKind::NotARepo
        );
    }
    assert_eq!(
        std::fs::read_to_string(broken.join(".git")).unwrap(),
        "gitdir: /nowhere\n"
    );
    assert!(repo.join(".git").is_dir());
    assert!(!home.join(".git").exists() && !outer.path().join(".git").exists());
}

/// A repository with no commits on `main`, with packages and a since deleted
/// file already staged, and a force added ignored file.
fn empty_repo(dir: &Path) {
    std::fs::create_dir_all(dir.join("node_modules/a")).unwrap();
    run(dir, &["init", "-q", "-b", "main"]);
    std::fs::write(dir.join(".gitignore"), "*.log\n").unwrap();
    for name in [
        "node_modules/a/index.js",
        "app.js",
        "deleted.js",
        "kept.log",
    ] {
        std::fs::write(dir.join(name), "1\n").unwrap();
    }
    run(dir, &["add", "-A"]);
    run(dir, &["add", "-f", "kept.log"]);
    std::fs::remove_file(dir.join("deleted.js")).unwrap();
    // Edited after staging, which makes a plain `git rm --cached` refuse.
    std::fs::write(dir.join("node_modules/a/index.js"), "2\n").unwrap();
    std::fs::create_dir(dir.join("own repo")).unwrap();
    run(&dir.join("own repo"), &["init", "-q"]);
    std::fs::write(dir.join("own repo/file"), "x").unwrap();
}

#[test]
fn an_empty_repository_should_get_its_first_commit_without_ignored_staged_files() {
    let home = tempfile::tempdir().unwrap();
    let git = git_for(home.path(), IDENTITY);
    let dir = home.path().join("my project");
    empty_repo(&dir);
    let path = dir.to_str().unwrap();
    assert!(!git.repo_info(path).unwrap().has_commits);

    let mut found = git.empty_repo(path).unwrap();

    found.files.sort();
    assert_eq!(found.branch, "main");
    assert_eq!(
        found.files,
        [
            ".gitignore",
            "app.js",
            "kept.log",
            "node_modules/a/index.js"
        ]
    );
    assert_eq!(found.nested_repos, ["own repo"]);

    git.commit_empty_repo(path, &init_with("First")).unwrap();

    assert!(git.repo_info(path).unwrap().has_commits);
    assert_eq!(
        run(&dir, &["ls-tree", "-r", "--name-only", "trunk"]),
        ".gitignore\napp.js\nkept.log\n"
    );
    assert_eq!(run(&dir, &["status", "--porcelain"]), "");
    assert_eq!(run(&dir, &["branch", "--show-current"]), "trunk\n");
    assert!(dir.join("node_modules/a/index.js").exists());
    // A repository with commits is never touched.
    let head = run(&dir, &["rev-parse", "HEAD"]);
    assert!(git.commit_empty_repo(path, &init_with("Again")).is_err());
    assert_eq!(run(&dir, &["rev-parse", "HEAD"]), head);
}

#[test]
fn a_failed_first_commit_should_leave_an_empty_repository_as_it_was() {
    let home = tempfile::tempdir().unwrap();
    let git = git_for(home.path(), "[user]\nuseConfigOnly = true\n");
    let dir = home.path().join("project");
    empty_repo(&dir);
    let state = || {
        (
            run(&dir, &["symbolic-ref", "HEAD"]),
            run(&dir, &["ls-files", "--stage"]),
            std::fs::read_to_string(dir.join(".gitignore")).unwrap(),
            std::fs::read_to_string(dir.join(".git/info/exclude")).unwrap(),
        )
    };
    let before = state();

    let err = git
        .commit_empty_repo(dir.to_str().unwrap(), &init_with("First"))
        .unwrap_err();

    assert!(err.message.contains("tell me who you are"), "{err}");
    assert_eq!(state(), before);
}

#[test]
fn an_empty_repository_in_the_home_folder_should_be_refused() {
    let home = tempfile::tempdir().unwrap();
    let git = git_for(home.path(), IDENTITY);
    run(home.path(), &["init", "-q"]);
    let path = home.path().to_str().unwrap();
    assert!(git.empty_repo(path).is_err());
    assert!(git.commit_empty_repo(path, &init_with("First")).is_err());
    assert!(!git.repo_info(path).unwrap().has_commits);
}

#[test]
fn a_new_orphan_branch_should_not_make_a_repository_count_as_empty() {
    let repo = Repo::new();
    repo.git(&["checkout", "-q", "--orphan", "fresh"]);
    let path = repo.dir.path().to_str().unwrap();
    assert!(repo.git.repo_info(path).unwrap().has_commits);
}
