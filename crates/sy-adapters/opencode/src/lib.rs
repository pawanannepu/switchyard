//! The OpenCode adapter (spec 0014).
//!
//! OpenCode runs interactive in the run's terminal. It has no stable hook
//! interface yet, so its status comes from its output: output means it is
//! working, a quiet terminal means it waits for you, and a permission prompt
//! in the output is an approval request answered by typing. Its permission
//! rules for the run come from `OPENCODE_CONFIG_CONTENT`, never from editing
//! your config.

use sy_adapter_api::serde_json::{self, Value, json};
use sy_adapter_api::{
    AdapterError, AgentAdapter, ApprovalDetail, ApprovalRequest, Capabilities, Decision, Detection,
    ExitInfo, ExitOutcome, HookCall, HookOutcome, HookReply, HookResponse, Launch, LaunchPlan,
    LaunchRequest, LiveStatus, OutputScanner, Probe, ProbeOutcome, ProbeResult, Report, RunDecoder,
    SignedIn, StatusSource, StopPlan, Verdict,
};

const PROGRAM: &str = "opencode";
/// Quiet this long (ms) after output means it waits for you.
const QUIET_MS: i64 = 4000;
/// Text that marks a permission prompt.
const PERMISSION_MARKERS: &[&str] = &["Permission required", "Allow once", "permission to"];

/// Drives OpenCode through its official CLI.
#[derive(Debug, Default, Clone, Copy)]
pub struct OpenCodeAdapter;

fn safe_word(text: &str) -> bool {
    !text.is_empty()
        && text.len() <= 120
        && !text.starts_with('-')
        && text
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-' | ':' | '/' | '@'))
}

fn text_option(options: &Value, key: &str) -> Result<Option<String>, AdapterError> {
    match options.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(s)) if s.is_empty() => Ok(None),
        Some(Value::String(s)) => Ok(Some(s.clone())),
        Some(_) => Err(AdapterError::InvalidOptions(format!("{key} must be text"))),
    }
}

impl AgentAdapter for OpenCodeAdapter {
    fn id(&self) -> &str {
        "opencode"
    }

    fn display_name(&self) -> &str {
        "OpenCode"
    }

    fn capabilities(&self) -> Capabilities {
        Capabilities {
            launch: true,
            approvals: true,
            resume: false,
            events: false,
            status_source: StatusSource::Patterns,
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
        match results.first().map(|r| (&r.outcome, &r.stdout)) {
            None | Some((ProbeOutcome::NotFound | ProbeOutcome::Refused, _)) => Detection {
                installed: false,
                signed_in: SignedIn::Unknown,
                version: None,
                hint: Some(
                    "Install OpenCode: curl -fsSL https://opencode.ai/install | bash".to_owned(),
                ),
            },
            Some((ProbeOutcome::Exited(e), out)) if e.code == Some(0) => Detection {
                installed: true,
                signed_in: SignedIn::Unknown,
                version: String::from_utf8_lossy(out)
                    .split_whitespace()
                    .last()
                    .map(str::to_owned),
                hint: None,
            },
            Some(_) => Detection {
                installed: true,
                signed_in: SignedIn::Unknown,
                version: None,
                hint: Some("opencode --version did not answer".to_owned()),
            },
        }
    }

    fn launch(&self, req: &LaunchRequest) -> Result<Launch, AdapterError> {
        let model = text_option(&req.options, "model")?;
        if model.as_deref().is_some_and(|m| !safe_word(m)) {
            return Err(AdapterError::InvalidOptions(
                "model must look like provider/model".into(),
            ));
        }
        let mode =
            text_option(&req.options, "permission_mode")?.unwrap_or_else(|| "default".into());
        let permission = match mode.as_str() {
            "default" | "plan" => json!({ "edit": "ask", "bash": "ask", "webfetch": "ask" }),
            "acceptEdits" => json!({ "edit": "allow", "bash": "ask", "webfetch": "ask" }),
            "bypassPermissions" => json!({ "edit": "allow", "bash": "allow", "webfetch": "allow" }),
            other => {
                return Err(AdapterError::InvalidOptions(format!(
                    "unknown permission_mode {other}"
                )));
            }
        };
        let mut args = Vec::new();
        if let Some(model) = model {
            args.extend(["--model".to_owned(), model]);
        }
        if mode == "plan" {
            args.extend(["--agent".to_owned(), "plan".to_owned()]);
        }
        if !req.prompt.trim().is_empty() {
            args.extend(["--prompt".to_owned(), req.prompt.clone()]);
        }
        let mut mcp = serde_json::Map::new();
        let resolved = sy_adapter_api::with_signal(&req.options, &req.signal);
        if let Some(map) = resolved.get("mcp_servers").and_then(Value::as_object) {
            for (name, server) in map {
                let entry = match server.get("command").and_then(Value::as_str) {
                    Some(command) => {
                        let mut cmd = vec![Value::String(command.to_owned())];
                        if let Some(args) = server.get("args").and_then(Value::as_array) {
                            cmd.extend(args.iter().cloned());
                        }
                        json!({ "type": "local", "command": cmd, "environment": server.get("env").cloned().unwrap_or_else(|| json!({})), "enabled": true })
                    }
                    None => {
                        json!({ "type": "remote", "url": server.get("url").cloned().unwrap_or(Value::Null), "headers": server.get("headers").cloned().unwrap_or_else(|| json!({})), "enabled": true })
                    }
                };
                mcp.insert(name.clone(), entry);
            }
        }
        let config = serde_json::to_string(&json!({ "permission": permission, "mcp": mcp }))
            .map_err(|e| AdapterError::InvalidOptions(e.to_string()))?;
        Ok(Launch {
            plan: LaunchPlan {
                program: PROGRAM.to_owned(),
                args,
                env_set: vec![("OPENCODE_CONFIG_CONTENT".to_owned(), config)],
                env_remove: Vec::new(),
                files: Vec::new(),
                initial_input: None,
            },
            decoder: Box::new(OpenCodeDecoder {
                scanner: OutputScanner::new(),
                status: None,
                asking: None,
                next_key: 1,
            }),
        })
    }
}

struct OpenCodeDecoder {
    scanner: OutputScanner,
    status: Option<LiveStatus>,
    /// The open permission prompt's key.
    asking: Option<String>,
    next_key: u64,
}

impl OpenCodeDecoder {
    fn set(&mut self, status: LiveStatus, out: &mut Vec<Report>) {
        if self.status != Some(status) {
            self.status = Some(status);
            out.push(Report::Status(status));
        }
    }
}

impl RunDecoder for OpenCodeDecoder {
    fn on_output(&mut self, chunk: &[u8], now_ms: i64) -> Vec<Report> {
        let lines = self.scanner.feed(chunk, now_ms);
        let mut out = Vec::new();
        let prompt = lines
            .iter()
            .map(String::as_str)
            .chain(std::iter::once(self.scanner.partial()))
            .find(|l| PERMISSION_MARKERS.iter().any(|m| l.contains(m)))
            .map(str::to_owned);
        match (prompt, &self.asking) {
            (Some(text), None) => {
                let key = format!("perm-{}", self.next_key);
                self.next_key += 1;
                self.asking = Some(key.clone());
                self.set(LiveStatus::WaitingInput, &mut out);
                out.push(Report::ApprovalRequested(ApprovalRequest {
                    key,
                    summary: text.trim().chars().take(200).collect(),
                    detail: ApprovalDetail::Other {
                        tool: "opencode".to_owned(),
                        input: json!({ "prompt": text.trim() }),
                    },
                    raw: json!({ "prompt": text.trim() }),
                }));
            }
            (Some(_), Some(_)) => {}
            (None, _) => {
                if !chunk.is_empty() && self.asking.is_none() {
                    self.set(LiveStatus::Running, &mut out);
                }
            }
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
        if self.asking.is_none() && self.scanner.quiet_since(now_ms, QUIET_MS) {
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
        match decision.verdict {
            Verdict::Approve => b"\r".to_vec(),
            Verdict::Deny => b"\x1b".to_vec(),
        }
    }

    fn stop(&mut self) -> StopPlan {
        StopPlan {
            input: b"\x03".to_vec(),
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
    use super::*;

    fn decoder() -> OpenCodeDecoder {
        OpenCodeDecoder {
            scanner: OutputScanner::new(),
            status: None,
            asking: None,
            next_key: 1,
        }
    }

    #[test]
    fn output_then_quiet_should_be_running_then_waiting() {
        let mut d = decoder();
        assert_eq!(
            d.on_output(b"thinking\r\n", 0),
            vec![Report::Status(LiveStatus::Running)]
        );
        assert_eq!(
            d.on_tick(5000),
            vec![Report::Status(LiveStatus::WaitingInput)]
        );
    }

    #[test]
    fn a_permission_prompt_should_be_an_approval_request() {
        let mut d = decoder();
        let out = d.on_output(b"Permission required: run npm test\r\n", 0);
        assert!(
            out.iter()
                .any(|r| matches!(r, Report::ApprovalRequested(_)))
        );
    }
}
