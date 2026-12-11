//! The Claude Code adapter (spec 0003 detection, spec 0007 launch).
//!
//! Claude Code runs interactive in the run's terminal through its own CLI:
//! `claude --settings <launch dir>/settings.json [flags] -- <prompt>`. The
//! settings file adds hooks that call `sy-signal`, which is how the engine
//! learns the agent's status, its session (for resume), what it did, and
//! its permission requests (feature 12). The adapter never reads Claude's
//! login tokens or any of its files: detection asks the CLI.

use sy_adapter_api::serde_json::{self, Value, json};
use sy_adapter_api::{
    AdapterError, AgentAdapter, AgentEvent, ApprovalDetail, ApprovalRequest, Capabilities,
    Decision, Detection, ExitInfo, ExitOutcome, FileChange, HookCall, HookOutcome, HookReply,
    HookResponse, Launch, LaunchFile, LaunchPlan, LaunchRequest, LiveStatus, MessageRole,
    OutputScanner, Probe, ProbeOutcome, ProbeResult, Report, RunDecoder, SignedIn, StatusSource,
    StopPlan, UsageReport, Verdict, hook_command,
};

const PROGRAM: &str = "claude";
const NO_ANSWER: &str = "claude --version did not answer";
const SETTINGS_FILE: &str = "settings.json";
const MCP_FILE: &str = "mcp.json";
/// Longest message text journaled from a hook, in bytes.
const MESSAGE_BYTES: usize = 16 * 1024;
/// How long Claude waits on a held permission hook, in seconds.
const PERMISSION_TIMEOUT_S: u64 = 3600;

/// Hook names (the `--hook` value each settings entry passes to `sy-signal`).
mod hooks {
    pub const SESSION_START: &str = "session_start";
    pub const PROMPT: &str = "prompt";
    pub const STOP: &str = "stop";
    pub const NOTIFY: &str = "notify";
    pub const POST_TOOL: &str = "post_tool";
    pub const PERMISSION: &str = "permission";
    pub const STATUS_LINE: &str = "status_line";
}

/// Permission modes Claude Code accepts with `--permission-mode`.
pub const PERMISSION_MODES: &[&str] = &["default", "acceptEdits", "plan", "bypassPermissions"];

/// Drives Claude Code through its official CLI.
#[derive(Debug, Default, Clone, Copy)]
pub struct ClaudeAdapter;

/// `workspace.agent_options` for Claude Code. Unknown keys are ignored.
#[derive(Debug, Default, PartialEq)]
struct Options {
    model: Option<String>,
    permission_mode: Option<String>,
    /// `inbox` routes permission requests to switchyard's approvals inbox;
    /// anything else leaves them in Claude's own terminal prompt.
    approvals_inbox: bool,
    /// MCP servers to pass (`{ "name": { "command": …, "args": [], "env": {} } }`).
    mcp_servers: Option<Value>,
    /// Report usage through Claude's status line hook (feature 27).
    usage: bool,
    /// Plugins to enable (`name@marketplace`, spec 0027).
    plugins: Vec<String>,
}

fn safe_word(text: &str) -> bool {
    !text.is_empty()
        && text.len() <= 100
        && !text.starts_with('-')
        && text
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-' | ':' | '[' | ']'))
}

fn parse_options(value: &Value) -> Result<Options, AdapterError> {
    let bad = |m: &str| AdapterError::InvalidOptions(m.to_owned());
    let Some(map) = value.as_object() else {
        return if value.is_null() {
            Ok(Options::default())
        } else {
            Err(bad("Claude Code options must be an object"))
        };
    };
    let text = |key: &str| -> Result<Option<String>, AdapterError> {
        match map.get(key) {
            None | Some(Value::Null) => Ok(None),
            Some(Value::String(s)) if s.is_empty() => Ok(None),
            Some(Value::String(s)) => Ok(Some(s.clone())),
            Some(_) => Err(bad(&format!("{key} must be text"))),
        }
    };
    let model = text("model")?;
    if model.as_deref().is_some_and(|m| !safe_word(m)) {
        return Err(bad("model must be a model name such as opus or sonnet"));
    }
    let permission_mode = text("permission_mode")?;
    if let Some(mode) = &permission_mode
        && !PERMISSION_MODES.contains(&mode.as_str())
    {
        return Err(bad(
            "permission_mode must be default, acceptEdits, plan or bypassPermissions",
        ));
    }
    let mcp_servers = match map.get("mcp_servers") {
        None | Some(Value::Null) => None,
        Some(v @ Value::Object(_)) => Some(v.clone()),
        Some(_) => return Err(bad("mcp_servers must be an object")),
    };
    Ok(Options {
        model,
        permission_mode,
        approvals_inbox: text("approvals")?.as_deref() == Some("inbox"),
        mcp_servers,
        usage: map.get("usage").and_then(Value::as_bool).unwrap_or(true),
        plugins: map
            .get("plugins")
            .and_then(Value::as_array)
            .map(|a| {
                a.iter()
                    .filter_map(Value::as_str)
                    .map(str::to_owned)
                    .collect()
            })
            .unwrap_or_default(),
    })
}

/// The settings file: hooks that report to the engine through `sy-signal`.
fn settings(req: &LaunchRequest, options: &Options) -> Value {
    let quiet = HookReply::default();
    let command = |hook: &str| hook_command(&req.signal, hook, &quiet).shell;
    let entry =
        |hook: &str| json!([{ "hooks": [{ "type": "command", "command": command(hook) }] }]);
    let mut hooks = json!({
        "SessionStart": entry(hooks::SESSION_START),
        "UserPromptSubmit": entry(hooks::PROMPT),
        "Stop": entry(hooks::STOP),
        "Notification": [{
            "matcher": "permission_prompt|idle_prompt|elicitation_dialog|agent_needs_input",
            "hooks": [{ "type": "command", "command": command(hooks::NOTIFY) }]
        }],
        "PostToolUse": [{
            "matcher": "Edit|Write|MultiEdit|NotebookEdit|Bash",
            "hooks": [{ "type": "command", "command": command(hooks::POST_TOOL) }]
        }],
    });
    if options.approvals_inbox
        && let Some(map) = hooks.as_object_mut()
    {
        // The fallback (engine unreachable) is an empty reply: Claude then
        // shows its own prompt, never an allow.
        map.insert(
            "PermissionRequest".to_owned(),
            json!([{ "hooks": [{
                "type": "command",
                "command": command(hooks::PERMISSION),
                "timeout": PERMISSION_TIMEOUT_S
            }] }]),
        );
    }
    let mut settings = json!({ "hooks": hooks });
    if !options.plugins.is_empty()
        && let Some(map) = settings.as_object_mut()
    {
        let enabled: serde_json::Map<String, Value> = options
            .plugins
            .iter()
            .map(|p| (p.clone(), Value::Bool(true)))
            .collect();
        map.insert("enabledPlugins".to_owned(), Value::Object(enabled));
    }
    if options.usage
        && let Some(map) = settings.as_object_mut()
    {
        map.insert(
            "statusLine".to_owned(),
            json!({ "type": "command", "command": command(hooks::STATUS_LINE), "padding": 0 }),
        );
    }
    settings
}

impl AgentAdapter for ClaudeAdapter {
    fn id(&self) -> &str {
        "claude"
    }

    fn display_name(&self) -> &str {
        "Claude Code"
    }

    fn capabilities(&self) -> Capabilities {
        Capabilities {
            launch: true,
            approvals: true,
            resume: true,
            events: true,
            status_source: StatusSource::Hooks,
        }
    }

    fn programs(&self) -> Vec<String> {
        vec![PROGRAM.to_owned()]
    }

    fn detection_probes(&self) -> Vec<Probe> {
        vec![Probe {
            program: PROGRAM.to_owned(),
            args: vec!["--version".to_owned()],
            timeout_ms: 5000,
        }]
    }

    fn interpret_detection(&self, results: &[ProbeResult]) -> Detection {
        let missing = Detection {
            installed: false,
            signed_in: SignedIn::Unknown,
            version: None,
            hint: Some("Install Claude Code: npm install -g @anthropic-ai/claude-code".to_owned()),
        };
        let Some(first) = results.first() else {
            return missing;
        };
        match &first.outcome {
            ProbeOutcome::NotFound | ProbeOutcome::Refused => missing,
            ProbeOutcome::Exited(exit) if exit.code == Some(0) => Detection {
                installed: true,
                signed_in: SignedIn::Unknown,
                version: String::from_utf8_lossy(&first.stdout)
                    .split_whitespace()
                    .next()
                    .map(str::to_owned),
                hint: None,
            },
            ProbeOutcome::Exited(_) | ProbeOutcome::TimedOut | ProbeOutcome::SpawnError(_) => {
                Detection {
                    installed: true,
                    signed_in: SignedIn::Unknown,
                    version: None,
                    hint: Some(NO_ANSWER.to_owned()),
                }
            }
        }
    }

    fn launch(&self, req: &LaunchRequest) -> Result<Launch, AdapterError> {
        let options = parse_options(&sy_adapter_api::with_signal(&req.options, &req.signal))?;
        let dir = req.launch_dir.trim_end_matches('/');
        let settings_bytes = serde_json::to_vec_pretty(&settings(req, &options))
            .map_err(|e| AdapterError::InvalidOptions(e.to_string()))?;
        let mut files = vec![LaunchFile {
            rel_path: SETTINGS_FILE.to_owned(),
            contents: settings_bytes,
        }];
        let mut args = vec!["--settings".to_owned(), format!("{dir}/{SETTINGS_FILE}")];
        if let Some(servers) = &options.mcp_servers {
            files.push(LaunchFile {
                rel_path: MCP_FILE.to_owned(),
                contents: serde_json::to_vec_pretty(&json!({ "mcpServers": servers }))
                    .map_err(|e| AdapterError::InvalidOptions(e.to_string()))?,
            });
            args.push("--mcp-config".to_owned());
            args.push(format!("{dir}/{MCP_FILE}"));
        }
        if let Some(mode) = &options.permission_mode {
            args.push("--permission-mode".to_owned());
            args.push(mode.clone());
        }
        if let Some(model) = &options.model {
            args.push("--model".to_owned());
            args.push(model.clone());
        }
        if let Some(session) = &req.resume {
            if !safe_word(session) {
                return Err(AdapterError::InvalidOptions(
                    "the session to resume is not a session id".into(),
                ));
            }
            args.push("--resume".to_owned());
            args.push(session.clone());
        }
        if !req.prompt.trim().is_empty() {
            args.push("--".to_owned());
            args.push(req.prompt.clone());
        }
        Ok(Launch {
            plan: LaunchPlan {
                program: PROGRAM.to_owned(),
                args,
                env_set: vec![(
                    "CLAUDE_CODE_DISABLE_TERMINAL_TITLE".to_owned(),
                    "1".to_owned(),
                )],
                env_remove: Vec::new(),
                files,
                initial_input: None,
            },
            decoder: Box::new(ClaudeDecoder::new(req.cwd.clone())),
        })
    }
}

/// Reads one Claude Code run.
struct ClaudeDecoder {
    cwd: String,
    scanner: OutputScanner,
    trust_prompt: bool,
    next_key: u64,
}

impl ClaudeDecoder {
    fn new(cwd: String) -> Self {
        Self {
            cwd,
            scanner: OutputScanner::new(),
            trust_prompt: false,
            next_key: 1,
        }
    }

    fn relative(&self, path: &str) -> String {
        let base = format!("{}/", self.cwd.trim_end_matches('/'));
        path.strip_prefix(&base).unwrap_or(path).to_owned()
    }
}

fn reply(reports: Vec<Report>) -> HookOutcome {
    HookOutcome {
        reports,
        response: HookResponse::Reply(HookReply::default()),
    }
}

fn cut(text: &str, max: usize) -> String {
    if text.len() <= max {
        return text.to_owned();
    }
    let mut end = max;
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    format!("{}…", &text[..end])
}

/// Usage from the status line hook's input, when it carries any.
fn usage_of(input: &Value) -> Option<UsageReport> {
    let cost = input
        .get("cost")
        .and_then(|c| c.get("total_cost_usd"))
        .and_then(Value::as_f64)
        .filter(|c| c.is_finite() && *c >= 0.0);
    let window = input.get("context_window").or_else(|| input.get("usage"));
    let tokens = |key: &str| window.and_then(|w| w.get(key)).and_then(Value::as_u64);
    let usage = UsageReport {
        input_tokens: tokens("total_input_tokens").or_else(|| tokens("input_tokens")),
        output_tokens: tokens("total_output_tokens").or_else(|| tokens("output_tokens")),
        cache_read_tokens: tokens("cache_read_input_tokens"),
        cache_write_tokens: tokens("cache_creation_input_tokens"),
        // Whole micro dollars; the float is exact enough at this scale.
        #[allow(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "a finite, non negative cost"
        )]
        cost_micros: cost.map(|c| (c * 1_000_000.0).round() as u64),
        currency: cost.map(|_| "USD".to_owned()),
    };
    (usage != UsageReport::default()).then_some(usage)
}

fn str_at<'a>(value: &'a Value, key: &str) -> Option<&'a str> {
    value.get(key).and_then(Value::as_str)
}

/// One line for people about a permission request.
fn describe(tool: &str, input: &Value, cwd: &str) -> (String, ApprovalDetail) {
    match tool {
        "Bash" => {
            let command = str_at(input, "command").unwrap_or_default().to_owned();
            (
                format!("Run {}", command.lines().next().unwrap_or_default()),
                ApprovalDetail::Command {
                    command,
                    cwd: Some(cwd.to_owned()),
                },
            )
        }
        "Edit" | "Write" | "MultiEdit" | "NotebookEdit" => {
            let path = str_at(input, "file_path")
                .or_else(|| str_at(input, "notebook_path"))
                .unwrap_or_default()
                .to_owned();
            let diff = match (str_at(input, "old_string"), str_at(input, "new_string")) {
                (Some(old), Some(new)) => Some(format!(
                    "{}\n{}",
                    old.lines()
                        .map(|l| format!("-{l}"))
                        .collect::<Vec<_>>()
                        .join("\n"),
                    new.lines()
                        .map(|l| format!("+{l}"))
                        .collect::<Vec<_>>()
                        .join("\n")
                )),
                _ => str_at(input, "content").map(|c| {
                    c.lines()
                        .map(|l| format!("+{l}"))
                        .collect::<Vec<_>>()
                        .join("\n")
                }),
            };
            (
                format!("{tool} {}", path.rsplit('/').next().unwrap_or(&path)),
                ApprovalDetail::FileEdit { path, diff },
            )
        }
        "WebFetch" => {
            let url = str_at(input, "url").unwrap_or_default().to_owned();
            (format!("Fetch {url}"), ApprovalDetail::Fetch { url })
        }
        other if other.starts_with("mcp__") => {
            let mut parts = other.splitn(3, "__").skip(1);
            let server = parts.next().unwrap_or_default().to_owned();
            let tool = parts.next().unwrap_or_default().to_owned();
            (
                format!("Use {tool} from {server}"),
                ApprovalDetail::McpTool {
                    server,
                    tool,
                    input: input.clone(),
                },
            )
        }
        other => (
            format!("Use {other}"),
            ApprovalDetail::Other {
                tool: other.to_owned(),
                input: input.clone(),
            },
        ),
    }
}

impl RunDecoder for ClaudeDecoder {
    fn on_output(&mut self, chunk: &[u8], now_ms: i64) -> Vec<Report> {
        let lines = self.scanner.feed(chunk, now_ms);
        let seen = lines.iter().any(|l| l.contains("trust the files"))
            || self.scanner.partial().contains("trust the files");
        if seen && !self.trust_prompt {
            self.trust_prompt = true;
            return vec![Report::Status(LiveStatus::WaitingInput)];
        }
        Vec::new()
    }

    fn on_hook(&mut self, call: &HookCall, _now_ms: i64) -> HookOutcome {
        let Ok(input) = serde_json::from_slice::<Value>(&call.stdin) else {
            return reply(Vec::new());
        };
        match call.hook.as_str() {
            hooks::SESSION_START => {
                self.trust_prompt = false;
                let mut reports = Vec::new();
                if let Some(id) = str_at(&input, "session_id").filter(|s| safe_word(s)) {
                    reports.push(Report::SessionRef(id.to_owned()));
                }
                reply(reports)
            }
            hooks::PROMPT => {
                self.trust_prompt = false;
                let mut reports = vec![Report::Status(LiveStatus::Running)];
                if let Some(prompt) = str_at(&input, "prompt") {
                    reports.push(Report::Event(AgentEvent::Message {
                        role: MessageRole::User,
                        text: cut(prompt, MESSAGE_BYTES),
                    }));
                }
                reply(reports)
            }
            hooks::STOP => {
                let mut reports = vec![Report::Status(LiveStatus::WaitingInput)];
                if let Some(text) =
                    str_at(&input, "last_assistant_message").filter(|t| !t.is_empty())
                {
                    reports.push(Report::Event(AgentEvent::Message {
                        role: MessageRole::Agent,
                        text: cut(text, MESSAGE_BYTES),
                    }));
                }
                reply(reports)
            }
            hooks::NOTIFY => reply(vec![Report::Status(LiveStatus::WaitingInput)]),
            hooks::POST_TOOL => {
                let mut reports = vec![Report::Status(LiveStatus::Running)];
                let tool = str_at(&input, "tool_name").unwrap_or_default();
                let tool_input = input.get("tool_input").cloned().unwrap_or(Value::Null);
                match tool {
                    "Bash" => {
                        if let Some(command) = str_at(&tool_input, "command") {
                            let exit_code = input
                                .get("tool_response")
                                .and_then(|r| r.get("exit_code").or_else(|| r.get("exitCode")))
                                .and_then(Value::as_i64)
                                .and_then(|c| i32::try_from(c).ok());
                            reports.push(Report::Event(AgentEvent::CommandRun {
                                argv: vec![cut(command, 4096)],
                                exit_code,
                            }));
                        }
                    }
                    "Edit" | "Write" | "MultiEdit" | "NotebookEdit" => {
                        if let Some(path) = str_at(&tool_input, "file_path")
                            .or_else(|| str_at(&tool_input, "notebook_path"))
                        {
                            reports.push(Report::Event(AgentEvent::FileChanged {
                                path: self.relative(path),
                                change: FileChange::Modified,
                                from_path: None,
                            }));
                        }
                    }
                    _ => {}
                }
                reply(reports)
            }
            hooks::PERMISSION => {
                let tool = str_at(&input, "tool_name").unwrap_or("tool").to_owned();
                let tool_input = input.get("tool_input").cloned().unwrap_or(Value::Null);
                let (summary, detail) = describe(&tool, &tool_input, &self.cwd);
                let key = format!("perm-{}", self.next_key);
                self.next_key += 1;
                HookOutcome {
                    reports: vec![Report::Status(LiveStatus::WaitingInput)],
                    response: HookResponse::Hold(ApprovalRequest {
                        key,
                        summary,
                        detail,
                        raw: input,
                    }),
                }
            }
            // Usage and cost (spec 0023): the status line hook sees the session's
            // running totals. The status line itself stays empty.
            hooks::STATUS_LINE => reply(
                usage_of(&input)
                    .map(|u| vec![Report::Usage(u)])
                    .unwrap_or_default(),
            ),
            _ => reply(Vec::new()),
        }
    }

    fn on_tick(&mut self, _now_ms: i64) -> Vec<Report> {
        Vec::new()
    }

    fn hold_reply(&mut self, _key: &str, decision: &Decision) -> HookReply {
        let decision = match decision.verdict {
            Verdict::Approve => json!({ "behavior": "allow" }),
            Verdict::Deny => json!({
                "behavior": "deny",
                "message": decision.message.clone().unwrap_or_else(|| "Denied in switchyard".to_owned()),
            }),
        };
        let body = json!({
            "hookSpecificOutput": { "hookEventName": "PermissionRequest", "decision": decision }
        });
        HookReply {
            stdout: serde_json::to_vec(&body).unwrap_or_default(),
            exit_code: 0,
        }
    }

    fn input_reply(&mut self, _key: &str, _decision: &Decision) -> Vec<u8> {
        Vec::new()
    }

    fn stop(&mut self) -> StopPlan {
        StopPlan {
            input: b"\x03\x03".to_vec(),
            grace_ms: 3000,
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
    use sy_adapter_api::{PtySize, SignalEndpoint};

    use super::*;

    fn request(options: Value) -> LaunchRequest {
        LaunchRequest {
            run_id: "run_1".into(),
            prompt: "fix it".into(),
            cwd: "/w/t".into(),
            options,
            resume: None,
            launch_dir: "/d/agent-runtime/run_1".into(),
            signal: SignalEndpoint {
                helper: "/bin/sy-signal".into(),
                socket: "/tmp/s".into(),
                token: "ab".into(),
            },
            size: PtySize { cols: 80, rows: 24 },
        }
    }

    #[test]
    fn launch_should_pass_settings_flags_and_the_prompt_last() {
        let launch = ClaudeAdapter
            .launch(&request(
                json!({ "model": "opus", "permission_mode": "acceptEdits" }),
            ))
            .unwrap();
        assert_eq!(
            launch.plan.args,
            [
                "--settings",
                "/d/agent-runtime/run_1/settings.json",
                "--permission-mode",
                "acceptEdits",
                "--model",
                "opus",
                "--",
                "fix it"
            ]
        );
    }

    #[test]
    fn bad_options_should_be_refused() {
        assert!(
            ClaudeAdapter
                .launch(&request(json!({ "model": "--evil" })))
                .is_err()
        );
        assert!(
            ClaudeAdapter
                .launch(&request(json!({ "permission_mode": "yolo" })))
                .is_err()
        );
    }

    #[test]
    fn a_stop_hook_should_wait_for_input_and_journal_the_message() {
        let mut d = ClaudeDecoder::new("/w/t".into());
        let out = d.on_hook(
            &HookCall {
                hook: "stop".into(),
                args: vec![],
                stdin: br#"{"last_assistant_message":"done"}"#.to_vec(),
            },
            0,
        );
        assert_eq!(out.reports[0], Report::Status(LiveStatus::WaitingInput));
    }

    #[test]
    fn a_permission_hook_should_hold_and_answer_allow() {
        let mut d = ClaudeDecoder::new("/w/t".into());
        let out = d.on_hook(
            &HookCall {
                hook: "permission".into(),
                args: vec![],
                stdin: br#"{"tool_name":"Bash","tool_input":{"command":"ls"}}"#.to_vec(),
            },
            0,
        );
        assert!(matches!(out.response, HookResponse::Hold(_)));
        let r = d.hold_reply(
            "perm-1",
            &Decision {
                verdict: Verdict::Approve,
                message: None,
            },
        );
        assert!(String::from_utf8(r.stdout).unwrap().contains("allow"));
    }
}
