//! The OpenAI Codex CLI adapter (spec 0014).
//!
//! Codex runs interactive in the run's terminal through its own CLI. Its
//! Claude compatible hooks are added for this run only with a `-c hooks=…`
//! config override, so the engine learns its status, session and permission
//! requests without touching your `~/.codex` files or tokens.

use sy_adapter_api::serde_json::{self, Value, json};
use sy_adapter_api::{
    AdapterError, AgentAdapter, AgentEvent, ApprovalDetail, ApprovalRequest, Capabilities,
    Decision, Detection, ExitInfo, ExitOutcome, FileChange, HookCall, HookOutcome, HookReply,
    HookResponse, Launch, LaunchPlan, LaunchRequest, LiveStatus, MessageRole, Probe, ProbeOutcome,
    ProbeResult, Report, RunDecoder, SignedIn, StatusSource, StopPlan, Verdict, hook_command,
};

const PROGRAM: &str = "codex";
const MESSAGE_BYTES: usize = 16 * 1024;

/// Drives Codex through its official CLI.
#[derive(Debug, Default, Clone, Copy)]
pub struct CodexAdapter;

/// A TOML basic string.
fn toml_string(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + 2);
    out.push('"');
    for c in text.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\t' => out.push_str("\\t"),
            '\r' => out.push_str("\\r"),
            c if c.is_control() => out.push_str(&format!("\\u{:04X}", u32::from(c))),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

fn safe_word(text: &str) -> bool {
    !text.is_empty()
        && text.len() <= 100
        && !text.starts_with('-')
        && text
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-' | ':' | '/'))
}

fn text_option(options: &Value, key: &str) -> Result<Option<String>, AdapterError> {
    match options.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(s)) if s.is_empty() => Ok(None),
        Some(Value::String(s)) => Ok(Some(s.clone())),
        Some(_) => Err(AdapterError::InvalidOptions(format!("{key} must be text"))),
    }
}

/// `-c mcp_servers.<name>={…}` for each stdio MCP server (spec 0027).
fn mcp_overrides(options: &Value) -> Vec<String> {
    let Some(servers) = options.get("mcp_servers").and_then(Value::as_object) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for (name, server) in servers {
        if !name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
        {
            continue;
        }
        let Some(command) = server.get("command").and_then(Value::as_str) else {
            continue;
        };
        let args: Vec<String> = server
            .get("args")
            .and_then(Value::as_array)
            .map(|a| {
                a.iter()
                    .filter_map(Value::as_str)
                    .map(toml_string)
                    .collect()
            })
            .unwrap_or_default();
        let env: Vec<String> = server
            .get("env")
            .and_then(Value::as_object)
            .map(|m| {
                m.iter()
                    .filter_map(|(k, v)| {
                        Some(format!("{}={}", toml_string(k), toml_string(v.as_str()?)))
                    })
                    .collect()
            })
            .unwrap_or_default();
        out.push("-c".to_owned());
        out.push(format!(
            "mcp_servers.{name}={{command={},args=[{}],env={{{}}}}}",
            toml_string(command),
            args.join(","),
            env.join(",")
        ));
    }
    out
}

/// The inline TOML `hooks` table for this run.
fn hooks_override(req: &LaunchRequest, inbox: bool) -> String {
    let quiet = HookReply::default();
    let group = |hook: &str, matcher: Option<&str>, timeout: Option<u64>| {
        let cmd = hook_command(&req.signal, hook, &quiet).shell;
        let mut handler = format!("type=\"command\",command={}", toml_string(&cmd));
        if let Some(t) = timeout {
            handler.push_str(&format!(",timeout={t}"));
        }
        match matcher {
            Some(m) => format!("[{{matcher={},hooks=[{{{handler}}}]}}]", toml_string(m)),
            None => format!("[{{hooks=[{{{handler}}}]}}]"),
        }
    };
    let mut tables = vec![
        format!("SessionStart={}", group("session_start", None, None)),
        format!("UserPromptSubmit={}", group("prompt", None, None)),
        format!("Stop={}", group("stop", None, None)),
        format!("PostToolUse={}", group("post_tool", None, None)),
    ];
    if inbox {
        tables.push(format!(
            "PermissionRequest={}",
            group("permission", None, Some(3600))
        ));
    }
    format!("hooks={{{}}}", tables.join(","))
}

impl AgentAdapter for CodexAdapter {
    fn id(&self) -> &str {
        "codex"
    }

    fn display_name(&self) -> &str {
        "Codex"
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
        vec![
            Probe {
                program: PROGRAM.to_owned(),
                args: vec!["--version".to_owned()],
                timeout_ms: 5000,
            },
            Probe {
                program: PROGRAM.to_owned(),
                args: vec!["login".to_owned(), "status".to_owned()],
                timeout_ms: 5000,
            },
        ]
    }

    fn interpret_detection(&self, results: &[ProbeResult]) -> Detection {
        let Some(version) = results.first() else {
            return missing();
        };
        match &version.outcome {
            ProbeOutcome::NotFound | ProbeOutcome::Refused => missing(),
            ProbeOutcome::Exited(exit) if exit.code == Some(0) => {
                let signed_in = match results.get(1).map(|r| &r.outcome) {
                    Some(ProbeOutcome::Exited(e)) if e.code == Some(0) => SignedIn::Yes,
                    Some(ProbeOutcome::Exited(_)) => SignedIn::No,
                    _ => SignedIn::Unknown,
                };
                Detection {
                    installed: true,
                    signed_in,
                    version: String::from_utf8_lossy(&version.stdout)
                        .split_whitespace()
                        .find(|w| w.chars().next().is_some_and(|c| c.is_ascii_digit()))
                        .map(str::to_owned),
                    hint: (signed_in == SignedIn::No)
                        .then(|| "Sign in with: codex login".to_owned()),
                }
            }
            _ => Detection {
                installed: true,
                signed_in: SignedIn::Unknown,
                version: None,
                hint: Some("codex --version did not answer".to_owned()),
            },
        }
    }

    fn launch(&self, req: &LaunchRequest) -> Result<Launch, AdapterError> {
        let model = text_option(&req.options, "model")?;
        if model.as_deref().is_some_and(|m| !safe_word(m)) {
            return Err(AdapterError::InvalidOptions(
                "model must be a model name".into(),
            ));
        }
        let mode =
            text_option(&req.options, "permission_mode")?.unwrap_or_else(|| "default".into());
        let inbox = text_option(&req.options, "approvals")?.as_deref() != Some("terminal");
        let mut args = Vec::new();
        if let Some(model) = model {
            args.extend(["-m".to_owned(), model]);
        }
        let (approval, sandbox) = match mode.as_str() {
            "plan" => ("on-request", "read-only"),
            "bypassPermissions" => ("never", "workspace-write"),
            "default" | "acceptEdits" => ("on-request", "workspace-write"),
            other => {
                return Err(AdapterError::InvalidOptions(format!(
                    "unknown permission_mode {other}"
                )));
            }
        };
        args.extend([
            "--ask-for-approval".to_owned(),
            approval.to_owned(),
            "--sandbox".to_owned(),
            sandbox.to_owned(),
            "-c".to_owned(),
            format!("projects.{}.trust_level=\"trusted\"", toml_string(&req.cwd)),
            "-c".to_owned(),
            hooks_override(req, inbox),
        ]);
        args.extend(mcp_overrides(&sy_adapter_api::with_signal(
            &req.options,
            &req.signal,
        )));
        if let Some(session) = &req.resume {
            if !safe_word(session) {
                return Err(AdapterError::InvalidOptions(
                    "the session to resume is not a session id".into(),
                ));
            }
            args.extend(["resume".to_owned(), session.clone()]);
        }
        if !req.prompt.trim().is_empty() {
            args.push(req.prompt.clone());
        }
        Ok(Launch {
            plan: LaunchPlan {
                program: PROGRAM.to_owned(),
                args,
                env_set: Vec::new(),
                env_remove: Vec::new(),
                files: Vec::new(),
                initial_input: None,
            },
            decoder: Box::new(CodexDecoder {
                cwd: req.cwd.clone(),
                next_key: 1,
            }),
        })
    }
}

fn missing() -> Detection {
    Detection {
        installed: false,
        signed_in: SignedIn::Unknown,
        version: None,
        hint: Some("Install Codex: npm install -g @openai/codex".to_owned()),
    }
}

struct CodexDecoder {
    cwd: String,
    next_key: u64,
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

fn str_at<'a>(v: &'a Value, key: &str) -> Option<&'a str> {
    v.get(key).and_then(Value::as_str)
}

fn command_of(input: &Value) -> Option<String> {
    match input.get("command") {
        Some(Value::String(s)) => Some(s.clone()),
        Some(Value::Array(parts)) => Some(
            parts
                .iter()
                .filter_map(Value::as_str)
                .collect::<Vec<_>>()
                .join(" "),
        ),
        _ => None,
    }
}

impl CodexDecoder {
    fn relative(&self, path: &str) -> String {
        let base = format!("{}/", self.cwd.trim_end_matches('/'));
        path.strip_prefix(&base).unwrap_or(path).to_owned()
    }
}

impl RunDecoder for CodexDecoder {
    fn on_output(&mut self, _chunk: &[u8], _now_ms: i64) -> Vec<Report> {
        Vec::new()
    }

    fn on_hook(&mut self, call: &HookCall, _now_ms: i64) -> HookOutcome {
        let Ok(input) = serde_json::from_slice::<Value>(&call.stdin) else {
            return reply(Vec::new());
        };
        match call.hook.as_str() {
            "session_start" => reply(
                str_at(&input, "session_id")
                    .filter(|s| safe_word(s))
                    .map(|s| vec![Report::SessionRef(s.to_owned())])
                    .unwrap_or_default(),
            ),
            "prompt" => {
                let mut r = vec![Report::Status(LiveStatus::Running)];
                if let Some(p) = str_at(&input, "prompt") {
                    r.push(Report::Event(AgentEvent::Message {
                        role: MessageRole::User,
                        text: cut(p, MESSAGE_BYTES),
                    }));
                }
                reply(r)
            }
            "stop" => {
                let mut r = vec![Report::Status(LiveStatus::WaitingInput)];
                if let Some(t) = str_at(&input, "last_assistant_message").filter(|t| !t.is_empty())
                {
                    r.push(Report::Event(AgentEvent::Message {
                        role: MessageRole::Agent,
                        text: cut(t, MESSAGE_BYTES),
                    }));
                }
                reply(r)
            }
            "post_tool" => {
                let mut r = vec![Report::Status(LiveStatus::Running)];
                let tool = str_at(&input, "tool_name").unwrap_or_default();
                let tool_input = input.get("tool_input").cloned().unwrap_or(Value::Null);
                if let Some(cmd) = command_of(&tool_input)
                    .filter(|_| matches!(tool, "Bash" | "shell" | "exec_command" | "local_shell"))
                {
                    r.push(Report::Event(AgentEvent::CommandRun {
                        argv: vec![cut(&cmd, 4096)],
                        exit_code: None,
                    }));
                }
                if let Some(path) =
                    str_at(&tool_input, "file_path").or_else(|| str_at(&tool_input, "path"))
                {
                    r.push(Report::Event(AgentEvent::FileChanged {
                        path: self.relative(path),
                        change: FileChange::Modified,
                        from_path: None,
                    }));
                }
                reply(r)
            }
            "permission" => {
                let tool = str_at(&input, "tool_name").unwrap_or("tool").to_owned();
                let tool_input = input.get("tool_input").cloned().unwrap_or(Value::Null);
                let (summary, detail) = match command_of(&tool_input) {
                    Some(command) => (
                        format!("Run {}", command.lines().next().unwrap_or_default()),
                        ApprovalDetail::Command {
                            command,
                            cwd: Some(self.cwd.clone()),
                        },
                    ),
                    None => match str_at(&tool_input, "file_path")
                        .or_else(|| str_at(&tool_input, "path"))
                    {
                        Some(path) => (
                            format!("Edit {}", self.relative(path)),
                            ApprovalDetail::FileEdit {
                                path: path.to_owned(),
                                diff: str_at(&tool_input, "patch").map(str::to_owned),
                            },
                        ),
                        None => (
                            format!("Use {tool}"),
                            ApprovalDetail::Other {
                                tool,
                                input: tool_input,
                            },
                        ),
                    },
                };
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
        HookReply {
            stdout: serde_json::to_vec(&json!({
                "hookSpecificOutput": { "hookEventName": "PermissionRequest", "decision": decision }
            }))
            .unwrap_or_default(),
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
            launch_dir: "/d/run_1".into(),
            signal: SignalEndpoint {
                helper: "/bin/sy-signal".into(),
                socket: "/tmp/s".into(),
                token: "ab".into(),
            },
            size: PtySize { cols: 80, rows: 24 },
        }
    }

    #[test]
    fn launch_should_map_the_mode_and_end_with_the_prompt() {
        let l = CodexAdapter
            .launch(&request(json!({ "permission_mode": "plan" })))
            .unwrap();
        assert!(
            l.plan
                .args
                .windows(2)
                .any(|w| w == ["--sandbox", "read-only"])
        );
        assert_eq!(l.plan.args.last().map(String::as_str), Some("fix it"));
        assert!(
            l.plan
                .args
                .iter()
                .any(|a| a.starts_with("hooks={SessionStart="))
        );
    }

    #[test]
    fn toml_strings_should_escape_quotes() {
        assert_eq!(toml_string("a\"b\\c"), "\"a\\\"b\\\\c\"");
    }
}
