//! The GitHub CLI (`gh`) and headless agent runs for pull requests and CI
//! (spec 0024). switchyard holds no forge token: `gh` uses its own sign in.
//! Every call is an argument array with the login environment and a timeout.

use std::collections::BTreeMap;
use std::process::Command;
use std::sync::Arc;
use std::time::Duration;

use sy_adapter_api::ProbeOutcome;
use sy_core::agents::ports::LoginEnv;

use crate::agents::process::run_capped;
use crate::agents::{FALLBACK_PATH, resolve_on_path};

/// What one call produced.
#[derive(Debug, Clone)]
pub struct Output {
    /// The exit code, when it exited.
    pub code: Option<i32>,
    /// Its stdout.
    pub stdout: String,
    /// Its stderr.
    pub stderr: String,
}

impl Output {
    /// Exited 0.
    pub fn ok(&self) -> bool {
        self.code == Some(0)
    }

    /// The first lines of stderr, for people.
    pub fn message(&self) -> String {
        let text: Vec<&str> = self
            .stderr
            .lines()
            .filter(|l| !l.trim().is_empty())
            .take(6)
            .collect();
        if text.is_empty() {
            format!("exited with {:?}", self.code)
        } else {
            text.join("\n")
        }
    }
}

/// Runs `gh` and agent CLIs with the login environment.
pub struct Forge {
    login: Arc<dyn LoginEnv>,
}

impl Forge {
    /// A forge driver.
    pub fn new(login: Arc<dyn LoginEnv>) -> Self {
        Self { login }
    }

    fn env(&self) -> BTreeMap<String, String> {
        let mut env: BTreeMap<String, String> = self
            .login
            .current()
            .map(|s| s.exposed().into_iter().collect())
            .unwrap_or_default();
        env.entry("PATH".into())
            .or_insert_with(|| FALLBACK_PATH.into());
        if let Ok(home) = std::env::var("HOME") {
            env.entry("HOME".into()).or_insert(home);
        }
        env.insert("GH_PROMPT_DISABLED".into(), "1".into());
        env.insert("GH_NO_UPDATE_NOTIFIER".into(), "1".into());
        env.insert("NO_COLOR".into(), "1".into());
        env.insert("GIT_TERMINAL_PROMPT".into(), "0".into());
        env
    }

    /// Whether a program is on the login `PATH`.
    pub fn has(&self, program: &str) -> bool {
        let env = self.env();
        env.get("PATH")
            .and_then(|p| resolve_on_path(p, program))
            .is_some()
    }

    /// Run a program found on the login `PATH`, in `dir`. Blocking.
    pub fn run(
        &self,
        program: &str,
        args: &[&str],
        dir: &str,
        timeout: Duration,
    ) -> Result<Output, String> {
        let env = self.env();
        let path = env
            .get("PATH")
            .and_then(|p| resolve_on_path(p, program))
            .ok_or_else(|| format!("{program} was not found on your PATH"))?;
        let mut cmd = Command::new(path);
        cmd.args(args).current_dir(dir).env_clear().envs(env);
        let out = run_capped(cmd, timeout, 4 * 1024 * 1024);
        match out.outcome {
            ProbeOutcome::Exited(exit) => Ok(Output {
                code: exit.code,
                stdout: String::from_utf8_lossy(&out.stdout).into_owned(),
                stderr: String::from_utf8_lossy(&out.stderr).into_owned(),
            }),
            ProbeOutcome::TimedOut => Err(format!("{program} took too long")),
            other => Err(format!("could not run {program}: {other:?}")),
        }
    }

    /// `gh` is installed, and signed in.
    pub fn gh_status(&self, dir: &str) -> (bool, bool) {
        if !self.has("gh") {
            return (false, false);
        }
        let signed_in = self
            .run(
                "gh",
                &["auth", "status", "--active"],
                dir,
                Duration::from_secs(15),
            )
            .is_ok_and(|o| o.ok());
        (true, signed_in)
    }
}
