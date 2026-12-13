//! The Gemini CLI adapter (spec 0014).
//!
//! Gemini CLI runs interactive in the run's terminal. Its hooks come from a
//! settings file in the run's launch dir, named by
//! `GEMINI_CLI_SYSTEM_SETTINGS_PATH`, so your own settings files are never
//! edited. Its permission prompts appear in its terminal; the `Notification`
//! hook reports them as approval requests, answered by typing. What its hooks
//! don't say is read off its screen (`screen`), and its tokens from the
//! session's record, whose path the hooks name (`usage`).

mod decoder;
mod screen;
mod usage;

use sy_adapter_api::serde_json::{self, Value, json};
use sy_adapter_api::{
    AdapterError, AgentAdapter, AgentModel, Capabilities, Detection, HookReply, Launch, LaunchFile,
    LaunchPlan, LaunchRequest, ModelQuery, Probe, ProbeOutcome, ProbeResult, RecordReader,
    SignedIn, StatusSource, hook_command, model_answer, unique_models,
};

use crate::decoder::GeminiDecoder;

const PROGRAM: &str = "gemini";
const SETTINGS_FILE: &str = "gemini-settings.json";
/// The id of the ACP request whose answer holds the models.
const NEW_SESSION: u32 = 2;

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
            // Its status line names every hook it runs, so one short name.
            "name": "switchyard",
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
            "BeforeTool": entry("pre_tool"),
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

    /// Gemini CLI lists its models only when a session opens over ACP (its
    /// editor protocol on stdin and stdout). The session gets no prompt, MCP
    /// servers or extensions, and ends when stdin closes.
    fn model_query(&self, cwd: &str) -> Option<ModelQuery> {
        let requests = [
            json!({ "jsonrpc": "2.0", "id": 1, "method": "initialize",
                "params": { "protocolVersion": 1, "clientCapabilities": {} } }),
            json!({ "jsonrpc": "2.0", "id": NEW_SESSION, "method": "session/new",
                "params": { "cwd": cwd, "mcpServers": [] } }),
        ];
        let args = [
            "--acp",
            "--allowed-mcp-server-names",
            "switchyard-none",
            "--extensions",
            "none",
        ];
        Some(ModelQuery {
            probe: Probe {
                program: PROGRAM.to_owned(),
                args: args.map(str::to_owned).to_vec(),
                timeout_ms: 30_000,
            },
            stdin: requests.map(|r| format!("{r}\n")).concat().into_bytes(),
        })
    }

    fn record_reader(&self, since_ms: i64) -> Option<Box<dyn RecordReader>> {
        Some(Box::new(usage::Chat::new(since_ms)))
    }

    fn interpret_models(&self, result: &ProbeResult) -> Result<Vec<AgentModel>, String> {
        let text = String::from_utf8_lossy(model_answer(result)?);
        let answer = text
            .lines()
            .filter_map(|l| serde_json::from_str::<Value>(l).ok())
            .find(|v| v.get("id") == Some(&json!(NEW_SESSION)))
            .ok_or("gemini did not answer with its models")?;
        if let Some(error) = answer.pointer("/error/message").and_then(Value::as_str) {
            return Err(error.chars().take(300).collect());
        }
        let models = answer
            .pointer("/result/models/availableModels")
            .and_then(Value::as_array)
            .ok_or("gemini did not answer with its models")?;
        let text = |m: &Value, key: &str| m.get(key).and_then(Value::as_str).map(str::to_owned);
        Ok(unique_models(models.iter().filter_map(|m| {
            let id = text(m, "modelId").filter(|id| safe_word(id))?;
            Some(AgentModel {
                name: text(m, "name").filter(|n| *n != id),
                description: text(m, "description").filter(|d| !d.is_empty()),
                id,
            })
        })))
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
        // Not with `-i`: it would begin while it still asks whether you trust
        // the folder. The decoder types it once Gemini CLI is ready.
        let typed = Some(req.prompt.clone()).filter(|p| !p.trim().is_empty());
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
            decoder: Box::new(GeminiDecoder::new(req.cwd.clone(), typed)),
        })
    }
}

#[cfg(test)]
mod tests {
    use sy_adapter_api::{ExitInfo, PtySize, SignalEndpoint};

    use super::*;

    fn answered(stdout: &str) -> Result<Vec<AgentModel>, String> {
        let query = GeminiAdapter.model_query("/d").unwrap();
        GeminiAdapter.interpret_models(&ProbeResult {
            probe: query.probe,
            outcome: ProbeOutcome::Exited(ExitInfo {
                code: Some(0),
                signal: None,
            }),
            stdout: stdout.into(),
            stderr: Vec::new(),
        })
    }

    #[test]
    fn models_should_come_from_the_new_sessions_answer() {
        let stdin = GeminiAdapter.model_query("/d").unwrap().stdin;
        let asked: Vec<Value> = String::from_utf8(stdin)
            .unwrap()
            .lines()
            .map(|l| serde_json::from_str(l).unwrap())
            .collect();
        assert_eq!(
            (
                &asked[0]["method"],
                &asked[1]["method"],
                &asked[1]["params"]["cwd"]
            ),
            (&json!("initialize"), &json!("session/new"), &json!("/d"))
        );
        let listed = answered(concat!(
            r#"{"jsonrpc":"2.0","id":1,"result":{"protocolVersion":1}}"#,
            "\n",
            r#"{"jsonrpc":"2.0","id":2,"result":{"sessionId":"s","models":{"availableModels":[{"modelId":"auto-gemini-3","name":"Auto (Gemini 3)","description":"Let Gemini CLI decide"},{"modelId":"gemini-2.5-pro","name":"gemini-2.5-pro"}],"currentModelId":"auto-gemini-3"}}}"#,
            "\n",
        ));
        assert_eq!(
            listed.unwrap(),
            [
                AgentModel {
                    id: "auto-gemini-3".into(),
                    name: Some("Auto (Gemini 3)".into()),
                    description: Some("Let Gemini CLI decide".into()),
                },
                AgentModel {
                    id: "gemini-2.5-pro".into(),
                    name: None,
                    description: None,
                },
            ]
        );
    }

    #[test]
    fn a_refused_session_should_give_geminis_own_reason() {
        assert_eq!(
            [
                answered(
                    r#"{"jsonrpc":"2.0","id":2,"error":{"code":-32000,"message":"Gemini API key is missing or not configured."}}"#
                ),
                answered(""),
            ],
            [
                Err("Gemini API key is missing or not configured.".to_owned()),
                Err("gemini did not answer with its models".to_owned()),
            ]
        );
    }

    #[test]
    fn launch_should_pass_the_settings_path_and_leave_the_prompt_to_the_decoder() {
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
        // Given with `-i` it would start while the trust question is open.
        assert!(!l.plan.args.iter().any(|a| a.contains("fix it")));
        assert_eq!(l.plan.env_set[0].1, "/d/run_1/gemini-settings.json");
    }
}
