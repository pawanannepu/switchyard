//! The OpenCode adapter (spec 0014, spec 0032).
//!
//! OpenCode runs interactive in the run's terminal. A small plugin in the
//! run's launch dir (`plugin.js`), loaded through `OPENCODE_CONFIG_CONTENT`,
//! reports what OpenCode's own event bus says: its status, its permission
//! requests and questions (and carries your answers back), messages, tool
//! calls, its task list, usage and the session to resume. Your config and
//! your own plugins stay as they are.
//!
//! Until the plugin has reported anything (a version that doesn't load it),
//! the status comes from the screen.

use sy_adapter_api::serde_json::{self, Value, json};
use sy_adapter_api::{
    AdapterError, AgentAdapter, AgentEvent, AgentModel, ApprovalDetail, ApprovalRequest,
    Capabilities, Decision, Detection, ExitInfo, ExitOutcome, FileChange, HookCall, HookOutcome,
    HookReply, HookResponse, Launch, LaunchFile, LaunchPlan, LaunchRequest, LiveStatus,
    MessageRole, ModelQuery, Probe, ProbeOutcome, ProbeResult, Progress, Question, Report,
    RunDecoder, ScreenView, SettledOutcome, SignedIn, StatusSource, StopPlan, UsageReport, Verdict,
    WaitReason, clean_diff, cut_text, hook_command, model_answer, one_line, relative_to, str_at,
    unique_models,
};

const PROGRAM: &str = "opencode";
/// The plugin's file in the launch dir.
const PLUGIN_FILE: &str = "switchyard.js";
const PLUGIN: &str = include_str!("plugin.js");
/// Longest message text journaled, in bytes.
const MESSAGE_BYTES: usize = 16 * 1024;
/// With no plugin report, a screen unchanged this long (ms) means it waits.
const QUIET_MS: i64 = 4000;
/// An opened session is drawn once its screen is unchanged this long (ms).
const DRAWN_MS: i64 = 750;

/// Drives OpenCode through its official CLI.
#[derive(Debug, Default, Clone, Copy)]
pub struct OpenCodeAdapter;

fn safe_word(text: &str) -> bool {
    !text.is_empty()
        && text.len() <= 120
        && !text.starts_with('-')
        && text.chars().all(|c| {
            c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-' | ':' | '/' | '@' | '~')
        })
}

/// A `file://` URL for an absolute path.
fn file_url(path: &str) -> String {
    let mut out = String::from("file://");
    for b in path.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'/' | b'.' | b'-' | b'_' | b'~') {
            out.push(char::from(b));
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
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

    /// `opencode models` prints one `provider/model` per line, for the
    /// providers you have set up.
    fn model_query(&self, _cwd: &str) -> Option<ModelQuery> {
        Some(ModelQuery {
            probe: Probe {
                program: PROGRAM.to_owned(),
                args: vec!["models".to_owned()],
                timeout_ms: 30_000,
            },
            stdin: Vec::new(),
        })
    }

    fn interpret_models(&self, result: &ProbeResult) -> Result<Vec<AgentModel>, String> {
        let text = String::from_utf8_lossy(model_answer(result)?);
        Ok(unique_models(
            text.lines()
                .map(str::trim)
                .filter(|id| id.contains('/') && safe_word(id))
                .map(|id| AgentModel {
                    id: id.to_owned(),
                    name: None,
                    description: None,
                }),
        ))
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
        let inbox = text_option(&req.options, "approvals")?.as_deref() != Some("terminal");
        let mut args = Vec::new();
        if let Some(model) = model {
            args.extend(["--model".to_owned(), model]);
        }
        if mode == "plan" {
            args.extend(["--agent".to_owned(), "plan".to_owned()]);
        }
        if let Some(session) = &req.resume {
            if !safe_word(session) {
                return Err(AdapterError::InvalidOptions(
                    "the session to resume is not a session id".into(),
                ));
            }
            args.extend(["--session".to_owned(), session.clone()]);
        }
        let prompt = Some(req.prompt.clone()).filter(|p| !p.trim().is_empty());
        // OpenCode leaves `--prompt` out when it opens a session, so the
        // decoder types the message into that one.
        let (asked, typed) = if req.resume.is_some() {
            (None, prompt)
        } else {
            (prompt, None)
        };
        if let Some(prompt) = asked {
            args.extend(["--prompt".to_owned(), prompt]);
        }
        let dir = req.launch_dir.trim_end_matches('/');
        let config = json!({
            "permission": permission,
            "mcp": mcp_servers(req),
            "plugin": [file_url(&format!("{dir}/{PLUGIN_FILE}"))],
        });
        Ok(Launch {
            plan: LaunchPlan {
                program: PROGRAM.to_owned(),
                args,
                env_set: vec![("OPENCODE_CONFIG_CONTENT".to_owned(), config.to_string())],
                env_remove: Vec::new(),
                files: vec![LaunchFile {
                    rel_path: PLUGIN_FILE.to_owned(),
                    contents: plugin(req, inbox).into_bytes(),
                }],
                initial_input: None,
            },
            decoder: Box::new(OpenCodeDecoder::new(req.cwd.clone(), typed)),
        })
    }
}

/// The plugin for this run: how to reach the engine, and whether permission
/// requests go to the inbox.
fn plugin(req: &LaunchRequest, inbox: bool) -> String {
    let argv = hook_command(&req.signal, "@hook@", &HookReply::default()).argv;
    PLUGIN
        .replace("__ARGV__", &json!(argv).to_string())
        .replace("__INBOX__", &inbox.to_string())
}

/// The project's MCP servers in OpenCode's config shape.
fn mcp_servers(req: &LaunchRequest) -> Value {
    let options = sy_adapter_api::with_signal(&req.options, &req.signal);
    let mut mcp = serde_json::Map::new();
    let servers = options.get("mcp_servers").and_then(Value::as_object);
    for (name, server) in servers.into_iter().flatten() {
        let or_empty = |key: &str| server.get(key).cloned().unwrap_or_else(|| json!({}));
        let entry = match server.get("command").and_then(Value::as_str) {
            Some(command) => {
                let args = server.get("args").and_then(Value::as_array);
                let command: Vec<Value> = std::iter::once(json!(command))
                    .chain(args.into_iter().flatten().cloned())
                    .collect();
                json!({ "type": "local", "command": command, "environment": or_empty("env"), "enabled": true })
            }
            None => {
                json!({ "type": "remote", "url": server.get("url").cloned().unwrap_or(Value::Null), "headers": or_empty("headers"), "enabled": true })
            }
        };
        mcp.insert(name.clone(), entry);
    }
    Value::Object(mcp)
}

struct OpenCodeDecoder {
    cwd: String,
    /// The message to go on with, until the session is open.
    typed: Option<String>,
    /// The plugin has reported something, so the screen no longer decides.
    reporting: bool,
    /// What the screen last said, while it still decides.
    from_screen: Option<LiveStatus>,
}

fn reply(reports: Vec<Report>) -> HookOutcome {
    HookOutcome {
        reports,
        response: HookResponse::Reply(HookReply::default()),
    }
}

/// What "always allow" covers, for people. OpenCode names it as patterns.
fn always_text(permission: &str, patterns: &Value) -> Option<String> {
    let patterns: Vec<&str> = patterns
        .as_array()?
        .iter()
        .filter_map(Value::as_str)
        .collect();
    match (permission, patterns.as_slice()) {
        (_, []) => None,
        ("edit" | "write", ["*"]) => Some("every file edit".to_owned()),
        ("webfetch", ["*"]) => Some("every web page".to_owned()),
        (other, ["*"]) => Some(format!("every {other} request")),
        _ => Some(patterns.join(", ")),
    }
}

/// OpenCode's dollars as millionths.
fn micros(cost: f64) -> Option<u64> {
    (cost.is_finite() && cost >= 0.0).then(|| {
        #[allow(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "a finite, non negative cost"
        )]
        let micros = (cost * 1_000_000.0).round() as u64;
        micros
    })
}

fn usage_of(usage: &Value) -> Option<UsageReport> {
    let tokens = usage.get("tokens")?;
    let count = |v: Option<&Value>| v.and_then(Value::as_u64);
    let cost = usage.get("cost").and_then(Value::as_f64).and_then(micros);
    Some(UsageReport {
        input_tokens: count(tokens.get("input")),
        // Reasoning is billed as output.
        output_tokens: count(tokens.get("output"))
            .map(|n| n + count(tokens.get("reasoning")).unwrap_or(0)),
        cache_read_tokens: count(tokens.pointer("/cache/read")),
        cache_write_tokens: count(tokens.pointer("/cache/write")),
        cost_micros: cost,
        currency: cost.map(|_| "USD".to_owned()),
    })
}

impl OpenCodeDecoder {
    fn new(cwd: String, typed: Option<String>) -> Self {
        Self {
            cwd,
            typed,
            reporting: false,
            from_screen: None,
        }
    }

    /// The file a tool call names, relative to the worktree.
    fn file(&self, input: &Value) -> Option<String> {
        ["filePath", "filepath", "file_path", "path"]
            .iter()
            .find_map(|k| str_at(input, k))
            .map(|p| relative_to(&self.cwd, p))
    }

    /// What a running tool call means, for a card.
    fn doing(&self, tool: &str, input: &Value) -> String {
        let named = |verb: &str, what: Option<String>| match what {
            Some(what) if !what.is_empty() => format!("{verb} {}", one_line(&what, 160)),
            _ => verb.to_owned(),
        };
        let text = |key: &str| str_at(input, key).map(str::to_owned);
        match tool {
            "bash" => named("Running", text("command")),
            "edit" | "write" | "multiedit" | "apply_patch" => named("Editing", self.file(input)),
            "read" => named("Reading", self.file(input)),
            "grep" | "glob" => named("Searching for", text("pattern")),
            "list" => named("Listing", self.file(input)),
            "webfetch" => named("Fetching", text("url")),
            "websearch" | "codesearch" => named("Searching the web for", text("query")),
            "task" => named("Working with a subagent:", text("description")),
            "todowrite" | "todoread" => "Planning".to_owned(),
            other => format!("Using {other}"),
        }
    }

    fn tool(&self, call: &Value) -> Vec<Report> {
        let tool = str_at(call, "tool").unwrap_or_default();
        let input = call.get("input").unwrap_or(&Value::Null);
        if str_at(call, "status") == Some("running") {
            // A question is an approval of its own.
            return if tool == "question" {
                Vec::new()
            } else {
                vec![Report::Detail(self.doing(tool, input))]
            };
        }
        let mut out = vec![Report::Detail(String::new())];
        let failed = str_at(call, "status") == Some("error");
        let changed = |path: String, change| {
            Report::Event(AgentEvent::FileChanged {
                path,
                change,
                from_path: None,
            })
        };
        match tool {
            "bash" => {
                if let Some(command) = str_at(input, "command") {
                    let exit = call.get("exit").and_then(Value::as_i64);
                    out.push(Report::Event(AgentEvent::CommandRun {
                        argv: vec![cut_text(command, 4096)],
                        exit_code: exit.and_then(|c| i32::try_from(c).ok()),
                    }));
                }
            }
            "edit" | "write" | "multiedit" if !failed => {
                let created = call.get("created").and_then(Value::as_bool) == Some(true);
                let change = if created {
                    FileChange::Added
                } else {
                    FileChange::Modified
                };
                out.extend(self.file(input).map(|p| changed(p, change)));
            }
            "apply_patch" if !failed => {
                let files = call.get("files").and_then(Value::as_array);
                for f in files.into_iter().flatten() {
                    let change = match str_at(f, "type") {
                        Some("add") => FileChange::Added,
                        Some("delete") => FileChange::Deleted,
                        _ => FileChange::Modified,
                    };
                    out.extend(
                        str_at(f, "path").map(|p| changed(relative_to(&self.cwd, p), change)),
                    );
                }
            }
            _ => {}
        }
        out
    }

    fn permission(&self, p: &Value) -> Option<ApprovalRequest> {
        let key = str_at(p, "id")?.to_owned();
        let name = str_at(p, "permission").unwrap_or("tool");
        let meta = p.get("metadata").unwrap_or(&Value::Null);
        let pattern = p
            .pointer("/patterns/0")
            .and_then(Value::as_str)
            .unwrap_or_default();
        let (summary, detail) = match name {
            "bash" => {
                let command = str_at(meta, "command").unwrap_or(pattern).to_owned();
                (
                    one_line(&command, 200),
                    ApprovalDetail::Command {
                        command,
                        cwd: Some(self.cwd.clone()),
                    },
                )
            }
            "edit" | "write" => {
                let path = self.file(meta).unwrap_or_else(|| pattern.to_owned());
                (
                    path.clone(),
                    ApprovalDetail::FileEdit {
                        path,
                        diff: str_at(meta, "diff").map(clean_diff),
                    },
                )
            }
            "webfetch" => {
                let url = str_at(meta, "url").unwrap_or(pattern).to_owned();
                (url.clone(), ApprovalDetail::Fetch { url })
            }
            "external_directory" => {
                let path = str_at(meta, "parentDir")
                    .or_else(|| str_at(meta, "filepath"))
                    .unwrap_or_else(|| pattern.trim_end_matches("/*"))
                    .to_owned();
                (path.clone(), ApprovalDetail::Folder { path })
            }
            "doom_loop" => (
                "Keep going? It made the same call three times in a row".to_owned(),
                ApprovalDetail::Other {
                    tool: name.to_owned(),
                    input: meta.clone(),
                },
            ),
            other => (
                if pattern.is_empty() || pattern == "*" {
                    format!("Use {other}")
                } else {
                    format!("{other}: {}", one_line(pattern, 180))
                },
                ApprovalDetail::Other {
                    tool: other.to_owned(),
                    input: meta.clone(),
                },
            ),
        };
        Some(ApprovalRequest {
            key,
            summary,
            reason: str_at(p, "why").map(|w| cut_text(w, 1000)),
            detail,
            always: always_text(name, p.get("always").unwrap_or(&Value::Null)),
            raw: p.clone(),
        })
    }
}

fn question(q: &Value) -> Option<ApprovalRequest> {
    let mut questions: Vec<Question> = serde_json::from_value(q.get("questions")?.clone()).ok()?;
    for q in &mut questions {
        // OpenCode always takes an answer of your own.
        q.custom = true;
    }
    Some(ApprovalRequest {
        key: str_at(q, "id")?.to_owned(),
        summary: one_line(&questions.first()?.question, 200),
        reason: None,
        detail: ApprovalDetail::Question { questions },
        always: None,
        raw: Value::Null,
    })
}

/// OpenCode's prompt box is on the screen, and nothing runs.
fn at_prompt(screen: &ScreenView) -> bool {
    (screen.shows("ctrl+p commands") || screen.shows("Ask anything"))
        && !screen.shows("esc interrupt")
}

impl RunDecoder for OpenCodeDecoder {
    fn on_output(&mut self, _chunk: &[u8], _now_ms: i64) -> Vec<Report> {
        Vec::new()
    }

    fn on_hook(&mut self, call: &HookCall, _now_ms: i64) -> HookOutcome {
        let Ok(input) = serde_json::from_slice::<Value>(&call.stdin) else {
            return reply(Vec::new());
        };
        self.reporting = true;
        let hold = |request: Option<ApprovalRequest>| match request {
            Some(request) => HookOutcome {
                reports: Vec::new(),
                response: HookResponse::Hold(request),
            },
            None => reply(Vec::new()),
        };
        match call.hook.as_str() {
            "session" => reply(
                str_at(&input, "id")
                    .filter(|s| safe_word(s))
                    .map(|s| vec![Report::SessionRef(s.to_owned())])
                    .unwrap_or_default(),
            ),
            "busy" => reply(vec![Report::Status(LiveStatus::Running)]),
            "retry" => reply(vec![
                Report::Status(LiveStatus::Running),
                Report::Detail(format!(
                    "{} · trying again",
                    one_line(
                        str_at(&input, "message").unwrap_or("the model didn't answer"),
                        160
                    )
                )),
            ]),
            "user" => reply(
                str_at(&input, "text")
                    .map(|text| {
                        vec![Report::Event(AgentEvent::Message {
                            role: MessageRole::User,
                            text: cut_text(text, MESSAGE_BYTES),
                        })]
                    })
                    .unwrap_or_default(),
            ),
            "tool" => reply(self.tool(&input)),
            "usage" => reply(usage_of(&input).map(Report::Usage).into_iter().collect()),
            "todos" => {
                let tasks = input.get("todos").and_then(Value::as_array);
                reply(vec![Report::Progress(Progress::count(
                    tasks.into_iter().flatten().map(|t| {
                        (
                            str_at(t, "text").unwrap_or_default(),
                            str_at(t, "status").unwrap_or_default(),
                        )
                    }),
                ))])
            }
            "idle" => {
                let text = str_at(&input, "text").unwrap_or_default();
                let error = input.get("error").filter(|e| !e.is_null());
                let aborted = error
                    .and_then(|e| e.get("aborted"))
                    .and_then(Value::as_bool);
                let mut out = Vec::new();
                out.extend(input.get("usage").and_then(usage_of).map(Report::Usage));
                if !text.is_empty() {
                    out.push(Report::Event(AgentEvent::Message {
                        role: MessageRole::Agent,
                        text: cut_text(text, MESSAGE_BYTES),
                    }));
                }
                let (reason, detail) = match (error, aborted) {
                    (Some(_), Some(true)) => (WaitReason::TurnDone, "Interrupted".to_owned()),
                    (Some(e), _) => (
                        WaitReason::Error,
                        one_line(
                            str_at(e, "message").unwrap_or("The agent hit an error"),
                            300,
                        ),
                    ),
                    (None, _) => (WaitReason::TurnDone, one_line(text, 200)),
                };
                out.push(Report::Status(LiveStatus::Waiting(reason)));
                out.push(Report::Detail(detail));
                reply(out)
            }
            "permission" => hold(self.permission(&input)),
            "question" => hold(question(&input)),
            // With approvals in the terminal, the inbox only learns that it asks.
            "asking" => reply(vec![
                Report::Status(LiveStatus::Waiting(WaitReason::Question)),
                Report::Detail(one_line(
                    str_at(&input, "text").unwrap_or("Asks in its terminal"),
                    200,
                )),
            ]),
            "settled" => {
                let outcome = match str_at(&input, "how") {
                    Some("approved") => SettledOutcome::Approved,
                    Some("denied") => SettledOutcome::Denied,
                    _ => SettledOutcome::Unknown,
                };
                let mut out: Vec<Report> = str_at(&input, "id")
                    .map(|id| Report::ApprovalSettled {
                        key: id.to_owned(),
                        outcome,
                    })
                    .into_iter()
                    .collect();
                out.push(Report::Status(LiveStatus::Running));
                reply(out)
            }
            _ => reply(Vec::new()),
        }
    }

    fn on_tick(&mut self, _now_ms: i64) -> Vec<Report> {
        Vec::new()
    }

    /// Types the message for a resumed session once that is open. The status
    /// comes from here only until the plugin reports: an OpenCode that waits
    /// for its first message, or one that didn't load the plugin.
    fn on_screen(&mut self, screen: &ScreenView, _now_ms: i64) -> Vec<Report> {
        // A message on the start page would begin a new session, so that only
        // gets it when it stays: the session is gone.
        let drawn = if screen.shows("Ask anything") {
            QUIET_MS
        } else {
            DRAWN_MS
        };
        if screen.quiet_ms >= drawn
            && at_prompt(screen)
            && let Some(text) = self.typed.take()
        {
            return vec![Report::Send(text)];
        }
        if self.reporting {
            return Vec::new();
        }
        let status = if screen.shows("Permission required") {
            LiveStatus::Waiting(WaitReason::Question)
        } else if screen.shows("esc interrupt") {
            LiveStatus::Running
        } else if screen.quiet_ms >= QUIET_MS && at_prompt(screen) {
            LiveStatus::Waiting(WaitReason::TurnDone)
        } else {
            return Vec::new();
        };
        if self.from_screen == Some(status) {
            return Vec::new();
        }
        self.from_screen = Some(status);
        vec![Report::Status(status)]
    }

    fn hold_reply(&mut self, key: &str, decision: &Decision) -> HookReply {
        let allowed = decision.verdict == Verdict::Approve;
        // OpenCode's ids say what they are: `que_…` or `per_…`.
        let body = if key.starts_with("que") {
            if allowed && !decision.answers.is_empty() {
                json!({ "answers": decision.answers })
            } else {
                json!({ "reject": true })
            }
        } else {
            let reply = match (allowed, decision.always) {
                (true, true) => "always",
                (true, false) => "once",
                (false, _) => "reject",
            };
            match decision.message.as_ref().filter(|_| !allowed) {
                Some(message) => json!({ "reply": reply, "message": message }),
                None => json!({ "reply": reply }),
            }
        };
        HookReply {
            stdout: body.to_string().into_bytes(),
            exit_code: 0,
        }
    }

    fn input_reply(&mut self, _key: &str, _decision: &Decision) -> Vec<Vec<u8>> {
        Vec::new()
    }

    /// OpenCode takes the first Esc as a question whether you mean it.
    fn interrupt(&mut self) -> Vec<Vec<u8>> {
        vec![b"\x1b".to_vec(), b"\x1b".to_vec()]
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
    use sy_adapter_api::{PtySize, SignalEndpoint};

    use super::*;

    fn decoder() -> OpenCodeDecoder {
        OpenCodeDecoder::new("/w/t".into(), None)
    }

    fn hook(d: &mut OpenCodeDecoder, name: &str, payload: Value) -> HookOutcome {
        d.on_hook(
            &HookCall {
                hook: name.into(),
                args: vec![],
                stdin: payload.to_string().into_bytes(),
            },
            0,
        )
    }

    fn request(options: Value) -> LaunchRequest {
        LaunchRequest {
            run_id: "run_1".into(),
            prompt: "fix it".into(),
            cwd: "/w/t".into(),
            options,
            resume: None,
            launch_dir: "/data dir/run_1".into(),
            signal: SignalEndpoint {
                helper: "/bin/sy-signal".into(),
                socket: "/tmp/s".into(),
                token: "ab".into(),
            },
            size: PtySize { cols: 80, rows: 24 },
        }
    }

    fn held(outcome: HookOutcome) -> ApprovalRequest {
        match outcome.response {
            HookResponse::Hold(request) => request,
            HookResponse::Reply(_) => panic!("not held"),
        }
    }

    #[test]
    fn every_listed_model_should_be_one_launch_accepts() {
        let query = OpenCodeAdapter.model_query("/d").unwrap();
        let listed = OpenCodeAdapter
            .interpret_models(&ProbeResult {
                probe: query.probe,
                outcome: ProbeOutcome::Exited(ExitInfo {
                    code: Some(0),
                    signal: None,
                }),
                stdout:
                    b"a notice\nopencode/big-pickle\nopenrouter/~anthropic/claude-opus-latest\n\
                    openrouter/z-ai/glm-5.1:tee\nopencode/big-pickle\n"
                        .to_vec(),
                stderr: Vec::new(),
            })
            .unwrap();
        let ids: Vec<_> = listed.iter().map(|m| m.id.as_str()).collect();
        assert_eq!(
            ids,
            [
                "opencode/big-pickle",
                "openrouter/~anthropic/claude-opus-latest",
                "openrouter/z-ai/glm-5.1:tee",
            ]
        );
        for id in ids {
            let launch = OpenCodeAdapter
                .launch(&request(json!({ "model": id })))
                .unwrap();
            assert!(launch.plan.args.windows(2).any(|w| w == ["--model", id]));
        }
    }

    #[test]
    fn launch_should_load_the_plugin_by_url_and_resume_a_session() {
        let launch = OpenCodeAdapter
            .launch(&LaunchRequest {
                resume: Some("ses_1".into()),
                ..request(json!({}))
            })
            .unwrap();
        let config: Value = serde_json::from_str(&launch.plan.env_set[0].1).unwrap();
        assert_eq!(
            config["plugin"],
            json!(["file:///data%20dir/run_1/switchyard.js"])
        );
        assert_eq!(launch.plan.args, ["--session", "ses_1"]);
        let plugin = String::from_utf8(launch.plan.files[0].contents.clone()).unwrap();
        assert!(plugin.contains(r#"const ARGV = ["/bin/sy-signal","--socket","/tmp/s""#));
        assert!(plugin.contains("const INBOX = true;"));
        assert!(!plugin.contains("__"), "every placeholder is filled in");
    }

    #[test]
    fn a_turn_should_be_working_then_done_with_its_message_and_usage() {
        let mut d = decoder();
        let busy = hook(&mut d, "busy", json!({}));
        let idle = hook(
            &mut d,
            "idle",
            json!({ "text": "All done.\nTests pass.", "error": null,
                "usage": { "cost": 0.25, "tokens": { "input": 10, "output": 5, "reasoning": 2, "cache": { "read": 3, "write": 4 } } } }),
        );
        assert_eq!(busy.reports, [Report::Status(LiveStatus::Running)]);
        assert_eq!(
            idle.reports,
            [
                Report::Usage(UsageReport {
                    input_tokens: Some(10),
                    output_tokens: Some(7),
                    cache_read_tokens: Some(3),
                    cache_write_tokens: Some(4),
                    cost_micros: Some(250_000),
                    currency: Some("USD".into()),
                }),
                Report::Event(AgentEvent::Message {
                    role: MessageRole::Agent,
                    text: "All done.\nTests pass.".into(),
                }),
                Report::Status(LiveStatus::Waiting(WaitReason::TurnDone)),
                Report::Detail("All done.".into()),
            ]
        );
    }

    #[test]
    fn a_failed_turn_should_say_why_and_an_interrupted_one_should_not_be_an_error() {
        let mut d = decoder();
        let end = |d: &mut OpenCodeDecoder, error: Value| {
            hook(d, "idle", json!({ "text": "", "error": error })).reports
        };
        assert_eq!(
            end(
                &mut d,
                json!({ "message": "This API key has expired.", "aborted": false })
            ),
            [
                Report::Status(LiveStatus::Waiting(WaitReason::Error)),
                Report::Detail("This API key has expired.".into()),
            ]
        );
        assert_eq!(
            end(&mut d, json!({ "message": "aborted", "aborted": true })),
            [
                Report::Status(LiveStatus::Waiting(WaitReason::TurnDone)),
                Report::Detail("Interrupted".into()),
            ]
        );
    }

    #[test]
    fn a_permission_should_carry_the_command_its_reason_and_what_always_covers() {
        let mut d = decoder();
        let request = held(hook(
            &mut d,
            "permission",
            json!({ "id": "per_1", "permission": "bash", "patterns": ["npm test", "rm -rf out"],
                "metadata": { "command": "npm test && rm -rf out" }, "always": ["npm test *", "rm *"],
                "why": "Run the tests" }),
        ));
        assert_eq!(
            (
                request.summary.as_str(),
                request.reason.as_deref(),
                request.always.as_deref(),
                request.detail
            ),
            (
                "npm test && rm -rf out",
                Some("Run the tests"),
                Some("npm test *, rm *"),
                ApprovalDetail::Command {
                    command: "npm test && rm -rf out".into(),
                    cwd: Some("/w/t".into())
                }
            )
        );
        let said = |d: &mut OpenCodeDecoder, decision: Decision| {
            String::from_utf8(d.hold_reply("per_1", &decision).stdout).unwrap()
        };
        assert_eq!(
            [
                said(&mut d, Decision::approve()),
                said(
                    &mut d,
                    Decision {
                        always: true,
                        ..Decision::approve()
                    }
                ),
                said(&mut d, Decision::deny(Some("use pnpm".into()))),
            ],
            [
                r#"{"reply":"once"}"#,
                r#"{"reply":"always"}"#,
                r#"{"message":"use pnpm","reply":"reject"}"#
            ]
        );
    }

    #[test]
    fn an_edit_should_show_its_relative_path_and_a_clean_diff() {
        let mut d = decoder();
        let request = held(hook(
            &mut d,
            "permission",
            json!({ "id": "per_2", "permission": "edit", "patterns": ["notes.txt"], "always": ["*"],
                "metadata": { "filepath": "/w/t/notes.txt", "diff": "Index: /w/t/notes.txt\n=====\n--- a\n+++ b\n@@ -0,0 +1 @@\n+hi" } }),
        ));
        assert_eq!(
            (request.summary.as_str(), request.always.as_deref()),
            ("notes.txt", Some("every file edit"))
        );
        assert_eq!(
            request.detail,
            ApprovalDetail::FileEdit {
                path: "notes.txt".into(),
                diff: Some("--- a\n+++ b\n@@ -0,0 +1 @@\n+hi".into())
            }
        );
    }

    #[test]
    fn a_question_should_take_your_answers_or_be_dismissed() {
        let mut d = decoder();
        let request = held(hook(
            &mut d,
            "question",
            json!({ "id": "que_1", "questions": [{ "question": "Which storage?", "header": "Storage",
                "options": [{ "label": "localStorage", "description": "Simple" }] }] }),
        ));
        let ApprovalDetail::Question { questions } = request.detail else {
            panic!("not a question");
        };
        assert!(questions[0].custom && questions[0].options[0].label == "localStorage");
        let answer = Decision {
            answers: vec![vec!["localStorage".into()]],
            ..Decision::approve()
        };
        assert_eq!(
            [answer, Decision::deny(None)]
                .map(|a| String::from_utf8(d.hold_reply("que_1", &a).stdout).unwrap()),
            [r#"{"answers":[["localStorage"]]}"#, r#"{"reject":true}"#]
        );
    }

    #[test]
    fn an_answer_given_in_the_terminal_should_settle_the_request() {
        let mut d = decoder();
        let out = hook(&mut d, "settled", json!({ "id": "per_1", "how": "denied" }));
        assert_eq!(
            out.reports[0],
            Report::ApprovalSettled {
                key: "per_1".into(),
                outcome: SettledOutcome::Denied
            }
        );
    }

    #[test]
    fn tool_calls_should_say_what_runs_and_journal_how_it_ended() {
        let mut d = decoder();
        let run = |d: &mut OpenCodeDecoder, status: &str| {
            hook(
                d,
                "tool",
                json!({ "status": status, "tool": "bash", "input": { "command": "npm test" }, "exit": 1 }),
            )
            .reports
        };
        assert_eq!(
            run(&mut d, "running"),
            [Report::Detail("Running npm test".into())]
        );
        assert_eq!(
            run(&mut d, "completed"),
            [
                Report::Detail(String::new()),
                Report::Event(AgentEvent::CommandRun {
                    argv: vec!["npm test".into()],
                    exit_code: Some(1)
                })
            ]
        );
        let wrote = hook(
            &mut d,
            "tool",
            json!({ "status": "completed", "tool": "write", "input": { "filePath": "/w/t/src/a.js" }, "created": true }),
        );
        assert_eq!(
            wrote.reports[1],
            Report::Event(AgentEvent::FileChanged {
                path: "src/a.js".into(),
                change: FileChange::Added,
                from_path: None
            })
        );
    }

    #[test]
    fn the_task_list_should_count_as_progress() {
        let mut d = decoder();
        let out = hook(
            &mut d,
            "todos",
            json!({ "todos": [
                { "text": "Read the code", "status": "completed" },
                { "text": "Write the widget", "status": "in_progress" },
                { "text": "Test it", "status": "pending" },
            ] }),
        );
        assert_eq!(
            out.reports,
            [Report::Progress(Progress {
                done: 1,
                total: 3,
                current: Some("Write the widget".into())
            })]
        );
    }

    #[test]
    fn a_message_for_a_resumed_session_should_be_typed_once_it_is_open() {
        let mut launch = OpenCodeAdapter
            .launch(&LaunchRequest {
                resume: Some("ses_1".into()),
                ..request(json!({}))
            })
            .unwrap();
        let view = |row: &str, quiet_ms| ScreenView {
            rows: vec![row.into()],
            quiet_ms,
            ..ScreenView::default()
        };
        let d = &mut launch.decoder;
        let open = view("1.2K  ctrl+p commands", DRAWN_MS);
        assert_eq!(d.on_screen(&view("Ask anything", DRAWN_MS), 0), []);
        assert_eq!(d.on_screen(&view("1.2K  ctrl+p commands", 0), 0), []);
        assert_eq!(d.on_screen(&open, 0), [Report::Send("fix it".into())]);
        assert_eq!(d.on_screen(&open, 0), [], "once only");
    }

    #[test]
    fn a_new_session_should_get_its_prompt_as_an_argument_and_nothing_typed() {
        let mut launch = OpenCodeAdapter.launch(&request(json!({}))).unwrap();
        let quiet = ScreenView {
            rows: vec!["1.2K  ctrl+p commands".into()],
            quiet_ms: DRAWN_MS,
            ..ScreenView::default()
        };
        assert_eq!(launch.plan.args, ["--prompt", "fix it"]);
        assert_eq!(launch.decoder.on_screen(&quiet, 0), []);
    }

    #[test]
    fn the_screen_should_decide_only_until_the_plugin_reports() {
        let mut d = decoder();
        let quiet = ScreenView {
            rows: vec!["Ask anything".into()],
            quiet_ms: QUIET_MS,
            ..ScreenView::default()
        };
        assert_eq!(
            d.on_screen(&quiet, 0),
            [Report::Status(LiveStatus::Waiting(WaitReason::TurnDone))]
        );
        hook(&mut d, "busy", json!({}));
        assert_eq!(d.on_screen(&quiet, 0), []);
    }
}
