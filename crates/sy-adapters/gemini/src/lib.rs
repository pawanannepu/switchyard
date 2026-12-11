//! The Gemini CLI adapter (spec 0014).
//!
//! Gemini CLI runs interactive in the run's terminal. Its hooks come from a
//! settings file in the run's launch dir, named by
//! `GEMINI_CLI_SYSTEM_SETTINGS_PATH`, so your own settings files are never
//! edited. Its permission prompts appear in its terminal; the `Notification`
//! hook reports them as approval requests, answered by typing.

use sy_adapter_api::serde_json::{self, Value, json};
use sy_adapter_api::{
    AdapterError, AgentAdapter, AgentEvent, ApprovalDetail, ApprovalRequest, Capabilities,
    Decision, Detection, ExitInfo, ExitOutcome, FileChange, HookCall, HookOutcome, HookReply,
    HookResponse, Launch, LaunchFile, LaunchPlan, LaunchRequest, LiveStatus, MessageRole, Probe,
    ProbeOutcome, ProbeResult, Report, RunDecoder, SignedIn, StatusSource, StopPlan, Verdict,
    hook_command,
};

const PROGRAM: &str = "gemini";
const SETTINGS_FILE: &str = "gemini-settings.json";
const MESSAGE_BYTES: usize = 16 * 1024;

/// Drives Gemini CLI through its official CLI.
#[derive(Debug, Default, Clone, Copy)]
pub struct GeminiAdapter;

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

fn settings(req: &LaunchRequest) -> Value {
    let quiet = HookReply::default();
    let entry = |hook: &str| {
        json!([{ "matcher": "*", "hooks": [{
            "name": format!("switchyard-{hook}"),
            "type": "command",
            "command": hook_command(&req.signal, hook, &quiet).shell,
        }] }])
    };
    let mut servers = serde_json::Map::new();
    let options = sy_adapter_api::with_signal(&req.options, &req.signal);
    if let Some(map) = options.get("mcp_servers").and_then(Value::as_object) {
        for (name, server) in map {
            let entry = if server.get("command").is_some() {
                json!({
                    "command": server.get("command").cloned().unwrap_or(Value::Null),
                    "args": server.get("args").cloned().unwrap_or_else(|| json!([])),
                    "env": server.get("env").cloned().unwrap_or_else(|| json!({})),
                })
            } else {
                json!({
                    "httpUrl": server.get("url").cloned().unwrap_or(Value::Null),
                    "headers": server.get("headers").cloned().unwrap_or_else(|| json!({})),
                })
            };
            servers.insert(name.clone(), entry);
        }
    }
    json!({
        "mcpServers": servers,
        "hooksConfig": { "enabled": true },
        "hooks": {
            "SessionStart": entry("session_start"),
            "BeforeAgent": entry("prompt"),
            "AfterAgent": entry("stop"),
            "AfterTool": entry("post_tool"),
            "Notification": entry("notify"),
        }
    })
}

impl AgentAdapter for GeminiAdapter {
    fn id(&self) -> &str {
        "gemini"
    }

    fn display_name(&self) -> &str {
        "Gemini CLI"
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
            hint: Some("Install Gemini CLI: npm install -g @google/gemini-cli".to_owned()),
        };
        match results.first().map(|r| (&r.outcome, &r.stdout)) {
            None | Some((ProbeOutcome::NotFound | ProbeOutcome::Refused, _)) => missing,
            Some((ProbeOutcome::Exited(e), out)) if e.code == Some(0) => Detection {
                installed: true,
                signed_in: SignedIn::Unknown,
                version: String::from_utf8_lossy(out)
                    .split_whitespace()
                    .next()
                    .map(str::to_owned),
                hint: None,
            },
            Some(_) => Detection {
                installed: true,
                signed_in: SignedIn::Unknown,
                version: None,
                hint: Some("gemini --version did not answer".to_owned()),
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
        let approval = match mode.as_str() {
            "default" => "default",
            "acceptEdits" => "auto_edit",
            "plan" => "plan",
            "bypassPermissions" => "yolo",
            other => {
                return Err(AdapterError::InvalidOptions(format!(
                    "unknown permission_mode {other}"
                )));
            }
        };
        let dir = req.launch_dir.trim_end_matches('/');
        let mut args = Vec::new();
        if let Some(model) = model {
            args.extend(["-m".to_owned(), model]);
        }
        args.extend(["--approval-mode".to_owned(), approval.to_owned()]);
        if let Some(session) = &req.resume {
            if !safe_word(session) {
                return Err(AdapterError::InvalidOptions(
                    "the session to resume is not a session id".into(),
                ));
            }
            args.extend(["--resume".to_owned(), session.clone()]);
        }
        if !req.prompt.trim().is_empty() {
            args.extend(["-i".to_owned(), req.prompt.clone()]);
        }
        Ok(Launch {
            plan: LaunchPlan {
                program: PROGRAM.to_owned(),
                args,
                env_set: vec![(
                    "GEMINI_CLI_SYSTEM_SETTINGS_PATH".to_owned(),
                    format!("{dir}/{SETTINGS_FILE}"),
                )],
                env_remove: Vec::new(),
                files: vec![LaunchFile {
                    rel_path: SETTINGS_FILE.to_owned(),
                    contents: serde_json::to_vec_pretty(&settings(req))
                        .map_err(|e| AdapterError::InvalidOptions(e.to_string()))?,
                }],
                initial_input: None,
            },
            decoder: Box::new(GeminiDecoder {
                cwd: req.cwd.clone(),
                next_key: 1,
            }),
        })
    }
}

struct GeminiDecoder {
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

impl GeminiDecoder {
    fn relative(&self, path: &str) -> String {
        let base = format!("{}/", self.cwd.trim_end_matches('/'));
        path.strip_prefix(&base).unwrap_or(path).to_owned()
    }
}

impl RunDecoder for GeminiDecoder {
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
                if let Some(t) = str_at(&input, "prompt_response")
                    .or_else(|| str_at(&input, "response"))
                    .filter(|t| !t.is_empty())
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
                let ti = input.get("tool_input").cloned().unwrap_or(Value::Null);
                if tool == "run_shell_command"
                    && let Some(cmd) = str_at(&ti, "command")
                {
                    r.push(Report::Event(AgentEvent::CommandRun {
                        argv: vec![cut(cmd, 4096)],
                        exit_code: None,
                    }));
                }
                if matches!(tool, "write_file" | "replace" | "edit")
                    && let Some(path) =
                        str_at(&ti, "file_path").or_else(|| str_at(&ti, "absolute_path"))
                {
                    r.push(Report::Event(AgentEvent::FileChanged {
                        path: self.relative(path),
                        change: FileChange::Modified,
                        from_path: None,
                    }));
                }
                reply(r)
            }
            "notify" => {
                let kind = str_at(&input, "notification_type").unwrap_or_default();
                if kind != "ToolPermission" {
                    return reply(vec![Report::Status(LiveStatus::WaitingInput)]);
                }
                let details = input.get("details").cloned().unwrap_or(Value::Null);
                let message = str_at(&input, "message").unwrap_or("A tool needs permission");
                let detail = match (
                    str_at(&details, "command"),
                    str_at(&details, "file_path").or_else(|| str_at(&details, "fileName")),
                ) {
                    (Some(command), _) => ApprovalDetail::Command {
                        command: command.to_owned(),
                        cwd: Some(self.cwd.clone()),
                    },
                    (None, Some(path)) => ApprovalDetail::FileEdit {
                        path: path.to_owned(),
                        diff: str_at(&details, "fileDiff").map(str::to_owned),
                    },
                    _ => ApprovalDetail::Other {
                        tool: str_at(&details, "type").unwrap_or("tool").to_owned(),
                        input: details.clone(),
                    },
                };
                let key = format!("perm-{}", self.next_key);
                self.next_key += 1;
                reply(vec![
                    Report::Status(LiveStatus::WaitingInput),
                    Report::ApprovalRequested(ApprovalRequest {
                        key,
                        summary: cut(message, 400),
                        detail,
                        raw: input,
                    }),
                ])
            }
            _ => reply(Vec::new()),
        }
    }

    fn on_tick(&mut self, _now_ms: i64) -> Vec<Report> {
        Vec::new()
    }

    fn hold_reply(&mut self, _key: &str, _decision: &Decision) -> HookReply {
        HookReply::default()
    }

    /// Enter accepts the highlighted "allow once"; Esc refuses.
    fn input_reply(&mut self, _key: &str, decision: &Decision) -> Vec<u8> {
        match decision.verdict {
            Verdict::Approve => b"\r".to_vec(),
            Verdict::Deny => b"\x1b".to_vec(),
        }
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

    #[test]
    fn launch_should_pass_the_settings_path_and_the_prompt() {
        let l = GeminiAdapter
            .launch(&LaunchRequest {
                run_id: "run_1".into(),
                prompt: "fix it".into(),
                cwd: "/w/t".into(),
                options: json!({ "permission_mode": "acceptEdits" }),
                resume: None,
                launch_dir: "/d/run_1".into(),
                signal: SignalEndpoint {
                    helper: "/bin/sy-signal".into(),
                    socket: "/tmp/s".into(),
                    token: "ab".into(),
                },
                size: PtySize { cols: 80, rows: 24 },
            })
            .unwrap();
        assert!(
            l.plan
                .args
                .windows(2)
                .any(|w| w == ["--approval-mode", "auto_edit"])
        );
        assert!(
            l.plan
                .args
                .ends_with(&["-i".to_owned(), "fix it".to_owned()])
        );
        assert_eq!(l.plan.env_set[0].1, "/d/run_1/gemini-settings.json");
    }
}
