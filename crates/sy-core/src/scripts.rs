//! Setup and run scripts (spec 0012).
//!
//! A project's scripts come from two places, merged: the project settings
//! (`scripts.setup`, `scripts.run`, versioned with every other project
//! setting) and an optional repository file, `.switchyard/config.json`,
//! shared with your team. A script is a command line you wrote; the engine
//! runs it with your login shell's `-c`, in the worktree, through the same
//! run machinery as an agent (a PTY, a saved log, a live terminal), using
//! the built in [`ScriptAdapter`].

use std::collections::BTreeMap;

use sy_adapter_api::serde_json::{self, Value};
use sy_adapter_api::{
    AdapterError, AgentAdapter, Capabilities, Decision, Detection, ExitInfo, ExitOutcome, HookCall,
    HookOutcome, HookReply, HookResponse, Launch, LaunchPlan, LaunchRequest, Probe, ProbeResult,
    Report, RunDecoder, SignedIn, StatusSource, StopPlan,
};

use crate::model::JsonValue;

/// The repository file teams can commit.
pub const REPO_CONFIG: &str = ".switchyard/config.json";
/// Longest script command, in bytes.
pub const MAX_COMMAND_BYTES: usize = 16 * 1024;
/// Most run scripts a project has.
pub const MAX_SCRIPTS: usize = 50;

/// Where a script was defined.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScriptSource {
    /// Project settings in switchyard.
    Settings,
    /// The repository's `.switchyard/config.json`.
    Repo,
}

/// One script.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScriptDef {
    /// Its name, unique within its kind.
    pub name: String,
    /// The command line.
    pub command: String,
    /// Where it came from.
    pub source: ScriptSource,
}

/// A project's scripts.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ProjectScripts {
    /// Run in order in every new worktree before the agent starts.
    pub setup: Vec<ScriptDef>,
    /// Started from the workspace on demand (a dev server, tests).
    pub run: Vec<ScriptDef>,
}

fn valid_command(command: &str) -> bool {
    !command.trim().is_empty() && command.len() <= MAX_COMMAND_BYTES && !command.contains('\0')
}

fn valid_name(name: &str) -> bool {
    !name.trim().is_empty() && name.chars().count() <= 60 && !name.chars().any(char::is_control)
}

fn setup_list(value: &Value, source: ScriptSource) -> Vec<ScriptDef> {
    let commands: Vec<String> = match value {
        Value::String(s) => vec![s.clone()],
        Value::Array(items) => items
            .iter()
            .filter_map(|v| v.as_str().map(str::to_owned))
            .collect(),
        _ => Vec::new(),
    };
    commands
        .into_iter()
        .filter(|c| valid_command(c))
        .enumerate()
        .map(|(i, command)| ScriptDef {
            name: format!("setup {}", i + 1),
            command,
            source,
        })
        .collect()
}

fn run_list(value: &Value, source: ScriptSource) -> Vec<ScriptDef> {
    let pairs: Vec<(String, String)> = match value {
        Value::Array(items) => items
            .iter()
            .filter_map(|item| {
                Some((
                    item.get("name")?.as_str()?.to_owned(),
                    item.get("command")?.as_str()?.to_owned(),
                ))
            })
            .collect(),
        Value::Object(map) => map
            .iter()
            .filter_map(|(k, v)| Some((k.clone(), v.as_str()?.to_owned())))
            .collect(),
        _ => Vec::new(),
    };
    pairs
        .into_iter()
        .filter(|(n, c)| valid_name(n) && valid_command(c))
        .take(MAX_SCRIPTS)
        .map(|(name, command)| ScriptDef {
            name: name.trim().to_owned(),
            command,
            source,
        })
        .collect()
}

fn to_json(value: &JsonValue) -> Value {
    serde_json::to_value(value).unwrap_or(Value::Null)
}

/// The scripts a project has: the repository file's first, then the project
/// settings', a settings script replacing a repository one of the same name.
/// A settings `scripts.setup` replaces the repository's setup entirely.
pub fn resolve(settings: &BTreeMap<String, JsonValue>, repo_file: Option<&str>) -> ProjectScripts {
    let repo: Value = repo_file
        .and_then(|text| serde_json::from_str(text).ok())
        .unwrap_or(Value::Null);
    let mut setup = repo
        .get("setup")
        .map(|v| setup_list(v, ScriptSource::Repo))
        .unwrap_or_default();
    if let Some(v) = settings
        .get("scripts.setup")
        .map(to_json)
        .filter(|v| !v.is_null())
    {
        setup = setup_list(&v, ScriptSource::Settings);
    }
    let mut run = repo
        .get("scripts")
        .map(|v| run_list(v, ScriptSource::Repo))
        .unwrap_or_default();
    if let Some(v) = settings.get("scripts.run").map(to_json) {
        for script in run_list(&v, ScriptSource::Settings) {
            run.retain(|s| s.name != script.name);
            run.push(script);
        }
    }
    ProjectScripts { setup, run }
}

/// The built in adapter that runs one script with a shell (`<shell> -c <command>`).
#[derive(Debug, Clone)]
pub struct ScriptAdapter {
    shell: String,
}

impl ScriptAdapter {
    /// A script adapter using this absolute shell path.
    pub fn new(shell: String) -> Self {
        Self { shell }
    }
}

impl AgentAdapter for ScriptAdapter {
    fn id(&self) -> &str {
        "script"
    }

    fn display_name(&self) -> &str {
        "Script"
    }

    fn capabilities(&self) -> Capabilities {
        Capabilities {
            launch: true,
            approvals: false,
            resume: false,
            events: false,
            status_source: StatusSource::ExitOnly,
        }
    }

    fn programs(&self) -> Vec<String> {
        vec![self.shell.clone()]
    }

    fn detection_probes(&self) -> Vec<Probe> {
        Vec::new()
    }

    fn interpret_detection(&self, _results: &[ProbeResult]) -> Detection {
        Detection {
            installed: true,
            signed_in: SignedIn::Unknown,
            version: None,
            hint: None,
        }
    }

    fn launch(&self, req: &LaunchRequest) -> Result<Launch, AdapterError> {
        if !valid_command(&req.prompt) {
            return Err(AdapterError::InvalidOptions(
                "the script is empty or too long".into(),
            ));
        }
        Ok(Launch {
            plan: LaunchPlan {
                program: self.shell.clone(),
                args: vec!["-c".to_owned(), req.prompt.clone()],
                env_set: Vec::new(),
                env_remove: Vec::new(),
                files: Vec::new(),
                initial_input: None,
            },
            decoder: Box::new(ScriptDecoder),
        })
    }
}

/// A script's status is only its exit.
struct ScriptDecoder;

impl RunDecoder for ScriptDecoder {
    fn on_output(&mut self, _chunk: &[u8], _now_ms: i64) -> Vec<Report> {
        Vec::new()
    }

    fn on_hook(&mut self, _call: &HookCall, _now_ms: i64) -> HookOutcome {
        HookOutcome {
            reports: Vec::new(),
            response: HookResponse::Reply(HookReply::default()),
        }
    }

    fn on_tick(&mut self, _now_ms: i64) -> Vec<Report> {
        Vec::new()
    }

    fn hold_reply(&mut self, _key: &str, _decision: &Decision) -> HookReply {
        HookReply::default()
    }

    fn input_reply(&mut self, _key: &str, _decision: &Decision) -> Vec<Vec<u8>> {
        Vec::new()
    }

    fn stop(&mut self) -> StopPlan {
        StopPlan {
            input: b"\x03".to_vec(),
            grace_ms: 2000,
        }
    }

    fn on_exit(&mut self, exit: &ExitInfo) -> ExitOutcome {
        if exit.code == Some(0) {
            ExitOutcome::Finished
        } else {
            ExitOutcome::Failed
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_should_override_the_repo_file() {
        let repo = r#"{"setup":"npm ci","scripts":[{"name":"dev","command":"npm run dev"},{"name":"test","command":"npm test"}]}"#;
        let mut settings = BTreeMap::new();
        settings.insert(
            "scripts.run".to_owned(),
            JsonValue::Array(vec![JsonValue::Object(BTreeMap::from([
                ("name".to_owned(), JsonValue::String("dev".into())),
                ("command".to_owned(), JsonValue::String("pnpm dev".into())),
            ]))]),
        );
        let s = resolve(&settings, Some(repo));
        assert_eq!(s.setup[0].command, "npm ci");
        assert_eq!(
            s.run
                .iter()
                .find(|r| r.name == "dev")
                .map(|r| r.command.as_str()),
            Some("pnpm dev")
        );
        assert_eq!(s.run.len(), 2);
    }
}
