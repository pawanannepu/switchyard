//! The generic CLI adapter (spec 0015): any command line agent described by
//! a small JSON config. Status comes from its output (text patterns and a
//! quiet timer); permission prompts are answered by typing.

use serde::{Deserialize, Serialize};
use sy_adapter_api::serde_json::{Value, json};
use sy_adapter_api::{
    AdapterError, AgentAdapter, ApprovalDetail, ApprovalRequest, Capabilities, Decision, Detection,
    ExitInfo, ExitOutcome, HookCall, HookOutcome, HookReply, HookResponse, Launch, LaunchPlan,
    LaunchRequest, LiveStatus, OutputScanner, Probe, ProbeOutcome, ProbeResult, Report, RunDecoder,
    SignedIn, StatusSource, StopPlan, Verdict,
};

/// How the prompt reaches the agent.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PromptMode {
    /// Substituted into the arguments as `{prompt}`.
    #[default]
    Arg,
    /// Typed into the terminal once the agent runs.
    Type,
    /// Not given.
    None,
}

/// How to read the agent's status from its output.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StatusRules {
    /// Output containing any of these means it is working.
    #[serde(default)]
    pub running: Vec<String>,
    /// Output containing any of these means it waits for you.
    #[serde(default)]
    pub waiting: Vec<String>,
    /// Output containing any of these is a permission prompt.
    #[serde(default)]
    pub approval: Vec<String>,
    /// Quiet this long (ms) after output means it waits for you; 0 is off.
    #[serde(default)]
    pub quiet_ms: Option<u32>,
    /// Keys typed to approve (default `y` then Enter).
    #[serde(default)]
    pub approve_keys: Option<String>,
    /// Keys typed to deny (default `n` then Enter).
    #[serde(default)]
    pub deny_keys: Option<String>,
    /// A line starting with this reports the next word as the session ref.
    #[serde(default)]
    pub session_prefix: Option<String>,
}

/// A generic agent's config.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GenericConfig {
    /// Display name.
    pub name: String,
    /// A bare program name on the login `PATH`, or an absolute path.
    pub program: String,
    /// Arguments; may use `{prompt}`, `{model}`, `{cwd}` and `{session}`.
    #[serde(default)]
    pub args: Vec<String>,
    /// How the prompt is given.
    #[serde(default)]
    pub prompt: PromptMode,
    /// Arguments added to resume a session (with `{session}`).
    #[serde(default)]
    pub resume_args: Vec<String>,
    /// Detection's arguments (default `--version`).
    #[serde(default)]
    pub version_args: Option<Vec<String>>,
    /// Extra environment variables.
    #[serde(default)]
    pub env: std::collections::BTreeMap<String, String>,
    /// Status rules.
    #[serde(default)]
    pub status: StatusRules,
    /// Keys typed to stop gracefully (default Ctrl C).
    #[serde(default)]
    pub stop_keys: Option<String>,
    /// Exit codes that mean finished (default `[0]`).
    #[serde(default)]
    pub success_codes: Option<Vec<i32>>,
}

/// The placeholders an argument may use.
const PLACEHOLDERS: &[&str] = &["{prompt}", "{model}", "{cwd}", "{session}"];

impl GenericConfig {
    /// Parse and validate a config's JSON.
    pub fn parse(value: &Value) -> Result<Self, String> {
        let config: Self =
            sy_adapter_api::serde_json::from_value(value.clone()).map_err(|e| e.to_string())?;
        config.validate()?;
        Ok(config)
    }

    /// Check the config's rules.
    pub fn validate(&self) -> Result<(), String> {
        let name = self.name.trim();
        if name.is_empty() || name.chars().count() > 60 {
            return Err("name must be 1 to 60 characters".into());
        }
        let p = self.program.trim();
        let bare_ok = !p.is_empty() && !p.contains('/') && !p.starts_with('-');
        if !(bare_ok || p.starts_with('/')) || p.len() > 1024 {
            return Err("program must be a bare command name or an absolute path".into());
        }
        if self.args.len() > 64 || self.resume_args.len() > 16 {
            return Err("too many arguments (at most 64)".into());
        }
        for arg in self.args.iter().chain(&self.resume_args) {
            if arg.len() > 4096 || arg.contains('\0') {
                return Err("an argument is too long or holds a NUL".into());
            }
            let mut rest = arg.as_str();
            while let Some(start) = rest.find('{') {
                let tail = &rest[start..];
                if let Some(end) = tail.find('}') {
                    let token = &tail[..=end];
                    if token.len() > 2
                        && token[1..token.len() - 1]
                            .chars()
                            .all(|c| c.is_ascii_lowercase())
                        && !PLACEHOLDERS.contains(&token)
                    {
                        return Err(format!(
                            "unknown placeholder {token}; use {}",
                            PLACEHOLDERS.join(", ")
                        ));
                    }
                    rest = &tail[end + 1..];
                } else {
                    break;
                }
            }
        }
        for key in self.env.keys() {
            if key.is_empty() || !key.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') {
                return Err(format!("{key:?} is not a variable name"));
            }
        }
        if self
            .status
            .approval
            .iter()
            .chain(&self.status.running)
            .chain(&self.status.waiting)
            .any(String::is_empty)
        {
            return Err("status patterns can't be empty".into());
        }
        Ok(())
    }
}

/// One generic agent.
#[derive(Debug, Clone)]
pub struct GenericAdapter {
    id: String,
    config: GenericConfig,
}

impl GenericAdapter {
    /// An adapter with this id (`gen_…`) and config.
    pub fn new(id: String, config: GenericConfig) -> Self {
        Self { id, config }
    }

    /// Its config.
    pub fn config(&self) -> &GenericConfig {
        &self.config
    }
}

/// Fill placeholders; `None` when the argument names an empty one.
fn fill(arg: &str, values: &[(&str, &str)]) -> Option<String> {
    let mut out = arg.to_owned();
    for (key, value) in values {
        if out.contains(key) {
            if value.is_empty() {
                return None;
            }
            out = out.replace(key, value);
        }
    }
    Some(out)
}

impl AgentAdapter for GenericAdapter {
    fn id(&self) -> &str {
        &self.id
    }

    fn display_name(&self) -> &str {
        &self.config.name
    }

    fn capabilities(&self) -> Capabilities {
        Capabilities {
            launch: true,
            approvals: !self.config.status.approval.is_empty(),
            resume: !self.config.resume_args.is_empty()
                && self.config.status.session_prefix.is_some(),
            events: false,
            status_source: StatusSource::Patterns,
        }
    }

    fn programs(&self) -> Vec<String> {
        vec![self.config.program.trim().to_owned()]
    }

    fn detection_probes(&self) -> Vec<Probe> {
        vec![Probe {
            program: self.config.program.trim().to_owned(),
            args: self
                .config
                .version_args
                .clone()
                .unwrap_or_else(|| vec!["--version".to_owned()]),
            timeout_ms: 5000,
        }]
    }

    fn interpret_detection(&self, results: &[ProbeResult]) -> Detection {
        match results.first().map(|r| (&r.outcome, &r.stdout)) {
            None | Some((ProbeOutcome::NotFound | ProbeOutcome::Refused, _)) => Detection {
                installed: false,
                signed_in: SignedIn::Unknown,
                version: None,
                hint: Some(format!(
                    "{} was not found on your PATH",
                    self.config.program
                )),
            },
            Some((ProbeOutcome::Exited(_), out)) => Detection {
                installed: true,
                signed_in: SignedIn::Unknown,
                version: String::from_utf8_lossy(out)
                    .split_whitespace()
                    .find(|w| w.chars().next().is_some_and(|c| c.is_ascii_digit()))
                    .map(str::to_owned),
                hint: None,
            },
            Some(_) => Detection {
                installed: true,
                signed_in: SignedIn::Unknown,
                version: None,
                hint: Some("it did not answer its version check".to_owned()),
            },
        }
    }

    fn launch(&self, req: &LaunchRequest) -> Result<Launch, AdapterError> {
        let model = req
            .options
            .get("model")
            .and_then(Value::as_str)
            .unwrap_or_default();
        let prompt = if self.config.prompt == PromptMode::Arg {
            req.prompt.as_str()
        } else {
            ""
        };
        let session = req.resume.as_deref().unwrap_or_default();
        let values = [
            ("{prompt}", prompt),
            ("{model}", model),
            ("{cwd}", req.cwd.as_str()),
            ("{session}", session),
        ];
        let mut args: Vec<String> = Vec::new();
        if req.resume.is_some() {
            args.extend(
                self.config
                    .resume_args
                    .iter()
                    .filter_map(|a| fill(a, &values)),
            );
        }
        args.extend(self.config.args.iter().filter_map(|a| fill(a, &values)));
        let initial_input =
            (self.config.prompt == PromptMode::Type && !req.prompt.trim().is_empty()).then(|| {
                let mut bytes = req.prompt.clone().into_bytes();
                bytes.push(b'\r');
                bytes
            });
        Ok(Launch {
            plan: LaunchPlan {
                program: self.config.program.trim().to_owned(),
                args,
                env_set: self
                    .config
                    .env
                    .iter()
                    .map(|(k, v)| (k.clone(), v.clone()))
                    .collect(),
                env_remove: Vec::new(),
                files: Vec::new(),
                initial_input,
            },
            decoder: Box::new(GenericDecoder {
                rules: self.config.status.clone(),
                stop_keys: self.config.stop_keys.clone(),
                success: self.config.success_codes.clone().unwrap_or_else(|| vec![0]),
                scanner: OutputScanner::new(),
                status: None,
                asking: None,
                next_key: 1,
                session_sent: false,
            }),
        })
    }
}

struct GenericDecoder {
    rules: StatusRules,
    stop_keys: Option<String>,
    success: Vec<i32>,
    scanner: OutputScanner,
    status: Option<LiveStatus>,
    asking: Option<String>,
    next_key: u64,
    session_sent: bool,
}

impl GenericDecoder {
    fn set(&mut self, status: LiveStatus, out: &mut Vec<Report>) {
        if self.status != Some(status) {
            self.status = Some(status);
            out.push(Report::Status(status));
        }
    }

    fn quiet_ms(&self) -> i64 {
        i64::from(self.rules.quiet_ms.unwrap_or(3000))
    }
}

impl RunDecoder for GenericDecoder {
    fn on_output(&mut self, chunk: &[u8], now_ms: i64) -> Vec<Report> {
        let lines = self.scanner.feed(chunk, now_ms);
        let partial = self.scanner.partial().to_owned();
        let all: Vec<&str> = lines
            .iter()
            .map(String::as_str)
            .chain(std::iter::once(partial.as_str()))
            .collect();
        let mut out = Vec::new();
        if !self.session_sent
            && let Some(prefix) = self.rules.session_prefix.clone()
            && let Some(id) = all
                .iter()
                .find_map(|l| l.trim_start().strip_prefix(prefix.as_str()))
                .and_then(|rest| rest.split_whitespace().next())
                .filter(|w| w.len() <= 120 && !w.starts_with('-'))
        {
            self.session_sent = true;
            out.push(Report::SessionRef(id.to_owned()));
        }
        let has = |patterns: &[String]| {
            all.iter()
                .any(|l| patterns.iter().any(|p| l.contains(p.as_str())))
        };
        if self.asking.is_none() && has(&self.rules.approval) {
            let text = all
                .iter()
                .find(|l| self.rules.approval.iter().any(|p| l.contains(p.as_str())))
                .map(|l| l.trim().chars().take(200).collect::<String>())
                .unwrap_or_default();
            let key = format!("perm-{}", self.next_key);
            self.next_key += 1;
            self.asking = Some(key.clone());
            self.set(LiveStatus::WaitingInput, &mut out);
            out.push(Report::ApprovalRequested(ApprovalRequest {
                key,
                summary: text.clone(),
                detail: ApprovalDetail::Other {
                    tool: "prompt".to_owned(),
                    input: json!({ "text": text }),
                },
                raw: json!({ "text": text }),
            }));
        } else if self.asking.is_none() && has(&self.rules.waiting) {
            self.set(LiveStatus::WaitingInput, &mut out);
        } else if self.asking.is_none() && (has(&self.rules.running) || !chunk.is_empty()) {
            self.set(LiveStatus::Running, &mut out);
        }
        out
    }

    fn on_hook(&mut self, _call: &HookCall, _now_ms: i64) -> HookOutcome {
        HookOutcome {
            reports: Vec::new(),
            response: HookResponse::Reply(HookReply::default()),
        }
    }

    fn on_tick(&mut self, now_ms: i64) -> Vec<Report> {
        let mut out = Vec::new();
        let quiet = self.quiet_ms();
        if quiet > 0 && self.asking.is_none() && self.scanner.quiet_since(now_ms, quiet) {
            self.set(LiveStatus::WaitingInput, &mut out);
        }
        out
    }

    fn hold_reply(&mut self, _key: &str, _decision: &Decision) -> HookReply {
        HookReply::default()
    }

    fn input_reply(&mut self, key: &str, decision: &Decision) -> Vec<u8> {
        if self.asking.as_deref() == Some(key) {
            self.asking = None;
        }
        let keys = match decision.verdict {
            Verdict::Approve => self
                .rules
                .approve_keys
                .clone()
                .unwrap_or_else(|| "y\r".to_owned()),
            Verdict::Deny => self
                .rules
                .deny_keys
                .clone()
                .unwrap_or_else(|| "n\r".to_owned()),
        };
        keys.into_bytes()
    }

    fn stop(&mut self) -> StopPlan {
        StopPlan {
            input: self
                .stop_keys
                .clone()
                .unwrap_or_else(|| "\u{3}".to_owned())
                .into_bytes(),
            grace_ms: 3000,
        }
    }

    fn on_exit(&mut self, exit: &ExitInfo) -> ExitOutcome {
        if exit.code.is_some_and(|c| self.success.contains(&c)) {
            ExitOutcome::Finished
        } else {
            ExitOutcome::Failed
        }
    }
}

#[cfg(test)]
mod tests {
    use sy_adapter_api::{PtySize, SignalEndpoint};

    use super::*;

    fn config(json_text: &str) -> GenericConfig {
        GenericConfig::parse(&sy_adapter_api::serde_json::from_str(json_text).unwrap()).unwrap()
    }

    fn request() -> LaunchRequest {
        LaunchRequest {
            run_id: "run_1".into(),
            prompt: "fix it".into(),
            cwd: "/w".into(),
            options: json!({}),
            resume: None,
            launch_dir: "/d".into(),
            signal: SignalEndpoint {
                helper: "/h".into(),
                socket: "/s".into(),
                token: "t".into(),
            },
            size: PtySize { cols: 80, rows: 24 },
        }
    }

    #[test]
    fn placeholders_should_fill_and_empty_ones_should_drop() {
        let a = GenericAdapter::new(
            "gen_1".into(),
            config(r#"{"name":"pk","program":"pk","args":["--model={model}","{prompt}"]}"#),
        );
        let l = a.launch(&request()).unwrap();
        assert_eq!(l.plan.args, ["fix it"]);
    }

    #[test]
    fn unknown_placeholders_and_relative_programs_should_be_refused() {
        let bad = [
            r#"{"name":"x","program":"bin/x"}"#,
            r#"{"name":"x","program":"x","args":["{secret}"]}"#,
        ];
        assert!(bad.iter().all(|b| {
            GenericConfig::parse(&sy_adapter_api::serde_json::from_str(b).unwrap()).is_err()
        }));
    }

    #[test]
    fn typed_prompts_should_be_initial_input() {
        let a = GenericAdapter::new(
            "gen_1".into(),
            config(r#"{"name":"pk","program":"pk","prompt":"type"}"#),
        );
        assert_eq!(
            a.launch(&request()).unwrap().plan.initial_input,
            Some(b"fix it\r".to_vec())
        );
    }
}
