//! The Claude Code adapter (spec 0003 detection, spec 0007 launch, spec 0032
//! activity and approvals).
//!
//! Claude Code runs interactive in the run's terminal through its own CLI:
//! `claude --settings <launch dir>/settings.json [flags] -- <prompt>`. The
//! settings file adds hooks that call `sy-signal`, which is how the engine
//! learns the agent's status, its session (for resume), what it does and
//! did, and its permission requests and questions. Claude sends no hook when
//! you interrupt it, or answer a request in its own terminal, so the screen
//! fills those gaps. Tokens are counted from the session's transcript, whose
//! path the hooks name (spec 0023). Nothing here reads Claude's login tokens
//! or any other file of it: detection asks the CLI.

use sy_adapter_api::serde_json::{self, Value, json};
use sy_adapter_api::{
    AdapterError, AgentAdapter, AgentEvent, AgentModel, ApprovalDetail, ApprovalRequest, Attempt,
    Capabilities, Decision, Detection, ExitInfo, ExitOutcome, FileChange, HookCall, HookOutcome,
    HookReply, HookResponse, Launch, LaunchFile, LaunchPlan, LaunchRequest, LiveStatus,
    MessageRole, ModelQuery, Probe, ProbeOutcome, ProbeResult, Progress, Question, QuestionOption,
    RecordReader, Report, Retries, RunDecoder, ScreenView, SessionRecord, SettledOutcome, SignedIn,
    StatusSource, StopPlan, Tally, Tokens, UsageReport, Verdict, WaitReason, cut_text,
    hook_command, model_answer, one_line, relative_to, replacement_diff, str_at, type_message,
    unique_models, utc_ms,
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
    pub const STOP_FAILED: &str = "stop_failed";
    pub const NOTIFY: &str = "notify";
    pub const PRE_TOOL: &str = "pre_tool";
    pub const POST_TOOL: &str = "post_tool";
    pub const TOOL_FAILED: &str = "tool_failed";
    pub const COMPACT: &str = "compact";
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
    /// Report the cost through Claude's status line hook (feature 27).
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
        "StopFailure": entry(hooks::STOP_FAILED),
        "Notification": [{
            "matcher": "permission_prompt|idle_prompt|elicitation_dialog|elicitation_url_dialog|agent_needs_input",
            "hooks": [{ "type": "command", "command": command(hooks::NOTIFY) }]
        }],
        "PreToolUse": entry(hooks::PRE_TOOL),
        "PostToolUse": entry(hooks::POST_TOOL),
        "PostToolUseFailure": entry(hooks::TOOL_FAILED),
        "PreCompact": entry(hooks::COMPACT),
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

    /// Claude Code lists its models in the answer to the `initialize` request
    /// its SDK sends over `stream-json`. No prompt follows, so nothing runs
    /// and no session is saved; your hooks and MCP servers stay off.
    fn model_query(&self, _cwd: &str) -> Option<ModelQuery> {
        let args = [
            "-p",
            "--input-format",
            "stream-json",
            "--output-format",
            "stream-json",
            "--verbose",
            "--strict-mcp-config",
            "--no-session-persistence",
            "--settings",
            r#"{"disableAllHooks":true}"#,
        ];
        let request = json!({
            "type": "control_request",
            "request_id": "models",
            "request": { "subtype": "initialize" },
        });
        Some(ModelQuery {
            probe: Probe {
                program: PROGRAM.to_owned(),
                args: args.map(str::to_owned).to_vec(),
                timeout_ms: 30_000,
            },
            stdin: format!("{request}\n").into_bytes(),
        })
    }

    fn record_reader(&self, since_ms: i64) -> Option<Box<dyn RecordReader>> {
        Some(Box::new(Transcript {
            since_ms,
            tally: Tally::default(),
        }))
    }

    fn interpret_models(&self, result: &ProbeResult) -> Result<Vec<AgentModel>, String> {
        let text = String::from_utf8_lossy(model_answer(result)?);
        let answer = text
            .lines()
            .filter_map(|l| serde_json::from_str::<Value>(l).ok())
            .find(|v| v.get("type").and_then(Value::as_str) == Some("control_response"))
            .ok_or("claude did not answer with its models")?;
        if let Some(error) = answer.pointer("/response/error").and_then(Value::as_str) {
            return Err(error.chars().take(300).collect());
        }
        let models = answer
            .pointer("/response/response/models")
            .and_then(Value::as_array)
            .ok_or("claude did not answer with its models")?;
        let text = |m: &Value, key: &str| m.get(key).and_then(Value::as_str).map(str::to_owned);
        Ok(unique_models(models.iter().filter_map(|m| {
            // `default` means no `--model` at all, which is leaving it unset.
            let id = text(m, "value").filter(|id| id != "default" && safe_word(id))?;
            Some(AgentModel {
                name: text(m, "displayName").filter(|n| *n != id),
                description: text(m, "description").filter(|d| !d.is_empty()),
                id,
            })
        })))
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
        // Always said: without it Claude Code picks a mode of its own, which can
        // run commands without asking while switchyard says it asks.
        args.push("--permission-mode".to_owned());
        args.push(
            options
                .permission_mode
                .clone()
                .unwrap_or_else(|| "default".to_owned()),
        );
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
            decoder: Box::new(ClaudeDecoder::new(
                req.cwd.clone(),
                options.approvals_inbox,
                req.resume.is_some(),
            )),
        })
    }
}

/// A permission request whose hook the engine holds.
struct Asked {
    key: String,
    tool: String,
    /// The tool's input: names the call, and goes back with an answer.
    input: Value,
    /// Claude's own "don't ask again" updates.
    suggestions: Value,
    /// Its dialog was on the screen, so its going away means an answer there.
    shown: bool,
}

/// Claude's question whether it may work in this folder, shown at its start.
struct Trust {
    /// The keys that pick "yes" from where the selection is now.
    yes: Vec<u8>,
}

/// Reads one Claude Code run.
struct ClaudeDecoder {
    cwd: String,
    /// Permission requests are held for the inbox.
    inbox: bool,
    /// A turn is under way: a prompt went in and no stop came out.
    turn: bool,
    /// The first line of the last prompt.
    prompt: String,
    /// A notification said that Claude asks something in its own terminal.
    notified: bool,
    retries: Retries,
    asked: Vec<Asked>,
    trust: Option<Trust>,
    next_key: u64,
    /// Claude's task list, by task id: (subject, status).
    tasks: Vec<(String, String, String)>,
    cost: Cost,
}

/// The screen must hold still this long (ms) before it counts.
const SETTLED_MS: i64 = 900;
/// Claude's spinner never holds still this long (ms) while it works.
const STILL_MS: i64 = 2500;
/// The key of the trust question's approval.
const TRUST_KEY: &str = "trust";

impl ClaudeDecoder {
    const fn new(cwd: String, inbox: bool, resumed: bool) -> Self {
        Self {
            cwd,
            inbox,
            turn: false,
            prompt: String::new(),
            notified: false,
            retries: Retries::new(),
            asked: Vec::new(),
            trust: None,
            next_key: 1,
            tasks: Vec::new(),
            cost: Cost {
                resumed,
                last: None,
                spent: 0,
            },
        }
    }

    /// Every request still held is over: the turn moved on without it.
    fn settle_all(&mut self, outcome: SettledOutcome) -> Vec<Report> {
        self.asked
            .drain(..)
            .map(|a| Report::ApprovalSettled {
                key: a.key,
                outcome,
            })
            .collect()
    }

    /// An interrupt before Claude answered put the prompt back in its box.
    fn restored(&self, screen: &ScreenView) -> bool {
        let boxed = screen
            .rows
            .iter()
            .rev()
            .find_map(|r| r.trim_start().strip_prefix('❯'))
            .map(|r| r.trim_matches([' ', '\u{a0}']));
        // A long first line is wrapped, so only its start is in that row.
        boxed.is_some_and(|b| !b.is_empty() && self.prompt.starts_with(b))
    }

    /// What a tool call means, for a card.
    fn doing(&self, tool: &str, input: &Value) -> String {
        let named = |verb: &str, what: Option<&str>| match what.map(|w| one_line(w, 160)) {
            Some(what) if !what.is_empty() => format!("{verb} {what}"),
            _ => verb.to_owned(),
        };
        let path = str_at(input, "file_path")
            .or_else(|| str_at(input, "notebook_path"))
            .or_else(|| str_at(input, "path"))
            .map(|p| relative_to(&self.cwd, p));
        match tool {
            "Bash" | "PowerShell" => named("Running", str_at(input, "command")),
            "Edit" | "Write" | "MultiEdit" | "NotebookEdit" => named("Editing", path.as_deref()),
            "Read" => named("Reading", path.as_deref()),
            "Grep" | "Glob" => named("Searching for", str_at(input, "pattern")),
            "WebFetch" => named("Fetching", str_at(input, "url")),
            "WebSearch" => named("Searching the web for", str_at(input, "query")),
            "Agent" | "Task" => named("Working with a subagent:", str_at(input, "description")),
            "TodoWrite" | "TaskCreate" | "TaskUpdate" | "TaskList" => "Planning".to_owned(),
            "Skill" => named("Using the skill", str_at(input, "skill")),
            other => match mcp_name(other) {
                Some((server, tool)) => format!("Using {tool} from {server}"),
                None => format!("Using {other}"),
            },
        }
    }

    /// The journal event and progress a finished tool call leaves.
    fn finished(&mut self, tool: &str, input: &Value, response: &Value) -> Vec<Report> {
        let mut out = Vec::new();
        match tool {
            "Bash" => {
                if let Some(command) = str_at(input, "command") {
                    let exit_code = response
                        .get("exit_code")
                        .or_else(|| response.get("exitCode"))
                        .and_then(Value::as_i64)
                        .and_then(|c| i32::try_from(c).ok());
                    out.push(Report::Event(AgentEvent::CommandRun {
                        argv: vec![cut_text(command, 4096)],
                        exit_code,
                    }));
                }
            }
            "Edit" | "Write" | "MultiEdit" | "NotebookEdit" => {
                if let Some(path) =
                    str_at(input, "file_path").or_else(|| str_at(input, "notebook_path"))
                {
                    let created = str_at(response, "type") == Some("create");
                    out.push(Report::Event(AgentEvent::FileChanged {
                        path: relative_to(&self.cwd, path),
                        change: if created {
                            FileChange::Added
                        } else {
                            FileChange::Modified
                        },
                        from_path: None,
                    }));
                }
            }
            "TodoWrite" => {
                let todos = input.get("todos").and_then(Value::as_array);
                self.tasks = todos
                    .into_iter()
                    .flatten()
                    .enumerate()
                    .map(|(i, t)| {
                        let text = |key: &str| str_at(t, key).unwrap_or_default().to_owned();
                        (i.to_string(), text("content"), text("status"))
                    })
                    .collect();
                out.push(self.progress());
            }
            "TaskCreate" => {
                let id = response
                    .pointer("/task/id")
                    .map(|id| id.as_str().map_or_else(|| id.to_string(), str::to_owned));
                let subject = str_at(input, "subject").unwrap_or_default();
                if let Some(id) = id {
                    self.tasks
                        .push((id, subject.to_owned(), "pending".to_owned()));
                    out.push(self.progress());
                }
            }
            "TaskUpdate" => {
                let id = str_at(input, "taskId").unwrap_or_default();
                let status = str_at(input, "status");
                if status == Some("deleted") {
                    self.tasks.retain(|(task, ..)| task != id);
                } else if let (Some(status), Some(task)) =
                    (status, self.tasks.iter_mut().find(|(task, ..)| task == id))
                {
                    task.2 = status.to_owned();
                }
                out.push(self.progress());
            }
            _ => {}
        }
        out
    }

    fn progress(&self) -> Report {
        Report::Progress(Progress::count(
            self.tasks
                .iter()
                .map(|(_, s, st)| (s.as_str(), st.as_str())),
        ))
    }

    /// A tool call that ran was allowed, wherever you allowed it.
    fn ran(&mut self, tool: &str, input: &Value) -> Vec<Report> {
        let Some(i) = self
            .asked
            .iter()
            .position(|a| a.tool == tool && same_call(&a.input, input))
        else {
            return Vec::new();
        };
        vec![Report::ApprovalSettled {
            key: self.asked.remove(i).key,
            outcome: SettledOutcome::Approved,
        }]
    }

    /// The trust question at the start: an approval, answered by typing.
    fn trust_question(&mut self, screen: &ScreenView) -> Vec<Report> {
        let yes = screen
            .rows
            .iter()
            .position(|r| r.contains("Yes, I trust this folder") || r.contains("Yes, proceed"));
        let Some(yes) = yes else {
            // Answered: in the inbox, or right there.
            return match self.trust.take() {
                Some(_) => vec![Report::ApprovalSettled {
                    key: TRUST_KEY.to_owned(),
                    outcome: SettledOutcome::Unknown,
                }],
                None => Vec::new(),
            };
        };
        let selected = screen
            .rows
            .iter()
            .position(|r| r.trim_start().starts_with('❯'));
        let steps = |from: usize, to: usize, key: &str| key.repeat(to.saturating_sub(from));
        let keys = match selected {
            Some(at) if at < yes => steps(at, yes, "\x1b[B"),
            Some(at) => steps(yes, at, "\x1b[A"),
            None => String::new(),
        };
        let first = self.trust.is_none();
        self.trust = Some(Trust {
            yes: format!("{keys}\r").into_bytes(),
        });
        if !first {
            return Vec::new();
        }
        vec![Report::ApprovalRequested(ApprovalRequest {
            key: TRUST_KEY.to_owned(),
            summary: "Trust the files in this folder".to_owned(),
            reason: Some(
                "Claude Code asks this once for a folder it hasn't worked in. Without a yes it exits."
                    .to_owned(),
            ),
            detail: ApprovalDetail::Trust {
                path: self.cwd.clone(),
            },
            always: None,
            raw: Value::Null,
        })]
    }

    fn permission(&mut self, input: Value) -> HookOutcome {
        let tool = str_at(&input, "tool_name").unwrap_or("tool").to_owned();
        let tool_input = input.get("tool_input").cloned().unwrap_or(Value::Null);
        let (summary, reason, detail) = describe(&tool, &tool_input, &self.cwd);
        let key = format!("perm-{}", self.next_key);
        self.next_key += 1;
        let suggestions = input
            .get("permission_suggestions")
            .cloned()
            .unwrap_or(Value::Null);
        self.asked.push(Asked {
            key: key.clone(),
            tool,
            input: tool_input,
            suggestions: suggestions.clone(),
            shown: false,
        });
        HookOutcome {
            reports: Vec::new(),
            response: HookResponse::Hold(ApprovalRequest {
                key,
                summary,
                reason,
                detail,
                always: always_text(&suggestions),
                raw: input,
            }),
        }
    }
}

/// Claude adds defaults to an input between asking and running, so a call is
/// the same when everything it asked with is still there.
fn same_call(asked: &Value, ran: &Value) -> bool {
    match (asked.as_object(), ran.as_object()) {
        (Some(asked), Some(ran)) => asked.iter().all(|(k, v)| ran.get(k) == Some(v)),
        _ => asked == ran,
    }
}

/// `mcp__server__tool` as its server and tool.
fn mcp_name(tool: &str) -> Option<(&str, &str)> {
    tool.strip_prefix("mcp__")?.split_once("__")
}

/// What Claude's "don't ask again" would cover, for people.
fn always_text(suggestions: &Value) -> Option<String> {
    let mut covers = Vec::new();
    for s in suggestions.as_array()? {
        match str_at(s, "type") {
            Some("addRules") => {
                let rules = s.get("rules").and_then(Value::as_array);
                covers.extend(rules.into_iter().flatten().filter_map(|r| {
                    let tool = str_at(r, "toolName")?;
                    Some(match str_at(r, "ruleContent") {
                        Some(rule) => rule.trim_start_matches("domain:").to_owned(),
                        None => format!("every {tool} call"),
                    })
                }));
            }
            Some("setMode") if str_at(s, "mode") == Some("acceptEdits") => {
                covers.push("every file edit".to_owned());
            }
            Some("addDirectories") => {
                let dirs = s.get("directories").and_then(Value::as_array);
                covers.extend(
                    dirs.into_iter()
                        .flatten()
                        .filter_map(Value::as_str)
                        .map(str::to_owned),
                );
            }
            _ => {}
        }
    }
    (!covers.is_empty()).then(|| covers.join(", "))
}

/// The same updates, kept to this session: "always" must not leave a
/// settings file behind in the worktree.
fn for_session(suggestions: &Value) -> Value {
    let updates = suggestions.as_array().cloned().unwrap_or_default();
    Value::Array(
        updates
            .into_iter()
            .map(|mut u| {
                if let Some(map) = u.as_object_mut() {
                    map.insert("destination".to_owned(), json!("session"));
                }
                u
            })
            .collect(),
    )
}

fn reply(reports: Vec<Report>) -> HookOutcome {
    HookOutcome {
        reports,
        response: HookResponse::Reply(HookReply::default()),
    }
}

/// What the session cost so far, from the status line hook's input.
fn session_cost(input: &Value) -> Option<u64> {
    let cost = input.pointer("/cost/total_cost_usd")?.as_f64()?;
    (cost.is_finite() && cost >= 0.0).then(|| {
        // Whole micro dollars; the float is exact enough at this scale.
        #[allow(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "a finite, non negative cost"
        )]
        let micros = (cost * 1_000_000.0).round() as u64;
        micros
    })
}

/// What one run of a session cost. A resumed session goes on counting from
/// what it cost before, which is not this run's.
#[derive(Debug)]
struct Cost {
    /// The session goes back to before this run.
    resumed: bool,
    last: Option<u64>,
    spent: u64,
}

impl Cost {
    /// The session cost `total` so far: what did this run?
    const fn seen(&mut self, total: u64) -> u64 {
        self.spent += match self.last {
            None if self.resumed => 0,
            // A count that went down began again.
            Some(last) if total >= last => total - last,
            None | Some(_) => total,
        };
        self.last = Some(total);
        self.spent
    }
}

/// Adds up the tokens in a session's transcript: one `usage` per answer,
/// written again as more of the answer comes in.
struct Transcript {
    since_ms: i64,
    tally: Tally,
}

impl RecordReader for Transcript {
    fn line(&mut self, line: &str) {
        if !line.contains("\"usage\"") {
            return;
        }
        let Ok(entry) = serde_json::from_str::<Value>(line) else {
            return;
        };
        let at = str_at(&entry, "timestamp").and_then(utc_ms);
        if str_at(&entry, "type") != Some("assistant") || at.is_none_or(|at| at < self.since_ms) {
            return;
        }
        let (Some(id), Some(usage)) = (
            entry.pointer("/message/id").and_then(Value::as_str),
            entry.pointer("/message/usage"),
        ) else {
            return;
        };
        let count = |key: &str| usage.get(key).and_then(Value::as_u64).unwrap_or(0);
        self.tally.set(
            id,
            Tokens {
                input: count("input_tokens"),
                output: count("output_tokens"),
                cache_read: count("cache_read_input_tokens"),
                cache_write: count("cache_creation_input_tokens"),
            },
        );
    }

    fn usage(&self) -> UsageReport {
        self.tally.total().into()
    }
}

/// The transcript a hook's input names, with its subagents' beside it.
fn transcript(input: &Value) -> Option<Report> {
    let file = str_at(input, "transcript_path")?.to_owned();
    let folder = file.strip_suffix(".jsonl").map(str::to_owned);
    Some(Report::Record(SessionRecord { file, folder }))
}

/// A permission request as its one line, Claude's reason, and the detail.
fn describe(tool: &str, input: &Value, cwd: &str) -> (String, Option<String>, ApprovalDetail) {
    let why = str_at(input, "description").map(|d| cut_text(d, 1000));
    let other = |summary: String| {
        (
            summary,
            why.clone(),
            ApprovalDetail::Other {
                tool: tool.to_owned(),
                input: input.clone(),
            },
        )
    };
    match tool {
        "Bash" | "PowerShell" => {
            let command = str_at(input, "command").unwrap_or_default().to_owned();
            (
                one_line(&command, 200),
                why,
                ApprovalDetail::Command {
                    command,
                    cwd: Some(cwd.to_owned()),
                },
            )
        }
        "Edit" | "Write" | "MultiEdit" | "NotebookEdit" => {
            let path = str_at(input, "file_path")
                .or_else(|| str_at(input, "notebook_path"))
                .map(|p| relative_to(cwd, p))
                .unwrap_or_default();
            let edits = input.get("edits").and_then(Value::as_array);
            let replaced = |v: &Value| {
                Some(replacement_diff(
                    str_at(v, "old_string")?,
                    str_at(v, "new_string")?,
                ))
            };
            let diff = match edits {
                Some(edits) => Some(
                    edits
                        .iter()
                        .filter_map(replaced)
                        .collect::<Vec<_>>()
                        .join("\n\n"),
                ),
                None => replaced(input).or_else(|| {
                    str_at(input, "content")
                        .or_else(|| str_at(input, "new_source"))
                        .map(|new| replacement_diff("", new))
                }),
            };
            (path.clone(), why, ApprovalDetail::FileEdit { path, diff })
        }
        "WebFetch" => {
            let url = str_at(input, "url").unwrap_or_default().to_owned();
            let why = str_at(input, "prompt").map(|p| cut_text(p, 1000));
            (url.clone(), why, ApprovalDetail::Fetch { url })
        }
        "AskUserQuestion" => {
            let questions = questions(input);
            match questions.first() {
                Some(first) => (
                    one_line(&first.question, 200),
                    None,
                    ApprovalDetail::Question { questions },
                ),
                None => other("Claude has a question".to_owned()),
            }
        }
        "ExitPlanMode" => {
            let plan = str_at(input, "plan").unwrap_or_default().to_owned();
            let title = one_line(&plan, 200);
            let title = title.trim_start_matches(['#', ' ']).to_owned();
            (title, None, ApprovalDetail::Plan { plan })
        }
        _ => match mcp_name(tool) {
            Some((server, name)) => (
                format!("{name} from {server}"),
                why.clone(),
                ApprovalDetail::McpTool {
                    server: server.to_owned(),
                    tool: name.to_owned(),
                    input: input.clone(),
                },
            ),
            None => other(format!("Use {tool}")),
        },
    }
}

/// `AskUserQuestion`'s questions.
fn questions(input: &Value) -> Vec<Question> {
    let list = input.get("questions").and_then(Value::as_array);
    list.into_iter()
        .flatten()
        .filter_map(|q| {
            let options = q.get("options").and_then(Value::as_array);
            Some(Question {
                question: str_at(q, "question")?.to_owned(),
                header: str_at(q, "header").unwrap_or_default().to_owned(),
                options: options
                    .into_iter()
                    .flatten()
                    .filter_map(|o| {
                        Some(QuestionOption {
                            label: str_at(o, "label")?.to_owned(),
                            description: str_at(o, "description").unwrap_or_default().to_owned(),
                        })
                    })
                    .collect(),
                multiple: q
                    .get("multiSelect")
                    .and_then(Value::as_bool)
                    .unwrap_or(false),
                // Claude always offers "Other".
                custom: true,
            })
        })
        .collect()
}

/// Your answers in `AskUserQuestion`'s own shape: the input it asked with,
/// plus `answers` from each question's text to what you picked.
fn answered(input: &Value, answers: &[Vec<String>]) -> Value {
    let mut filled = input.clone();
    let list = input.get("questions").and_then(Value::as_array);
    let map: serde_json::Map<String, Value> = list
        .into_iter()
        .flatten()
        .zip(answers)
        .filter_map(|(q, picked)| {
            Some((
                str_at(q, "question")?.to_owned(),
                Value::String(picked.join(", ")),
            ))
        })
        .collect();
    if let Some(object) = filled.as_object_mut() {
        object.insert("answers".to_owned(), Value::Object(map));
    }
    filled
}

/// Why a turn failed, in words.
fn failure_text(input: &Value) -> String {
    let said = str_at(input, "last_assistant_message")
        .or_else(|| str_at(input, "error_details"))
        .unwrap_or_default();
    let said = one_line(said.trim_start_matches("API Error: "), 300);
    if !said.is_empty() {
        return said;
    }
    match str_at(input, "error") {
        Some("rate_limit") => "Rate limit reached",
        Some("authentication_failed") => "Not signed in, or the key is no longer valid",
        Some("billing_error") => "A billing problem stopped the request",
        Some("server_error") => "The model's server had an error",
        Some("max_output_tokens") => "The answer was longer than the model allows",
        Some("model_not_found") => "The model doesn't exist or isn't available to you",
        _ => "The request to the model failed",
    }
    .to_owned()
}

/// Claude's prompt box is on the screen and no dialog covers it.
fn at_prompt(screen: &ScreenView) -> bool {
    let chosen = |r: &String| {
        let r = r.trim_start();
        r.starts_with('❯') && !r.trim_start_matches(['❯', ' ', '\u{a0}']).starts_with("1.")
    };
    screen.rows.iter().any(chosen) && !asking(screen)
}

/// `✻ 401 Invalid key. · retrying in 4s · attempt 4/10`, in our words.
fn retry_line(row: &str) -> Option<Attempt> {
    let (why, rest) = row.split_once(" · retrying in ")?;
    let (_, attempt) = rest.split_once(" · attempt ")?;
    let (nth, of) = attempt.split_whitespace().next()?.split_once('/')?;
    let (nth, of) = (nth.parse::<u32>().ok()?, of.parse::<u32>().ok()?);
    let why = why.trim_start_matches(|c: char| !c.is_alphanumeric());
    Some(Attempt::new(why, nth, of))
}

/// A dialog is on the screen: numbered answers, or the keys that close it.
fn asking(screen: &ScreenView) -> bool {
    screen.rows.iter().any(|r| {
        let r = r.trim_start();
        r.strip_prefix('❯')
            .is_some_and(|rest| rest.trim_start().starts_with(|c: char| c.is_ascii_digit()))
            || r.to_ascii_lowercase().contains("esc to cancel")
    })
}

impl RunDecoder for ClaudeDecoder {
    fn on_output(&mut self, _chunk: &[u8], _now_ms: i64) -> Vec<Report> {
        Vec::new()
    }

    fn on_hook(&mut self, call: &HookCall, _now_ms: i64) -> HookOutcome {
        let Ok(input) = serde_json::from_slice::<Value>(&call.stdin) else {
            return reply(Vec::new());
        };
        let tool = str_at(&input, "tool_name").unwrap_or_default().to_owned();
        let tool_input = input.get("tool_input").cloned().unwrap_or(Value::Null);
        // The hook says something newer than the retry line did.
        self.retries.over();
        match call.hook.as_str() {
            hooks::SESSION_START => reply(
                str_at(&input, "session_id")
                    .filter(|s| safe_word(s))
                    .map(|id| Report::SessionRef(id.to_owned()))
                    .into_iter()
                    .chain(transcript(&input))
                    .collect(),
            ),
            hooks::PROMPT => {
                self.turn = true;
                let mut reports = self.settle_all(SettledOutcome::Unknown);
                reports.push(Report::Status(LiveStatus::Running));
                self.prompt.clear();
                if let Some(prompt) = str_at(&input, "prompt") {
                    let first = prompt.lines().next().unwrap_or_default();
                    self.prompt.push_str(first.trim());
                    reports.push(Report::Event(AgentEvent::Message {
                        role: MessageRole::User,
                        text: cut_text(prompt, MESSAGE_BYTES),
                    }));
                }
                reply(reports)
            }
            hooks::STOP | hooks::STOP_FAILED => {
                self.turn = false;
                let failed = call.hook == hooks::STOP_FAILED;
                let text = str_at(&input, "last_assistant_message").unwrap_or_default();
                let mut reports = self.settle_all(SettledOutcome::Unknown);
                if !failed && !text.is_empty() {
                    reports.push(Report::Event(AgentEvent::Message {
                        role: MessageRole::Agent,
                        text: cut_text(text, MESSAGE_BYTES),
                    }));
                }
                let (reason, detail) = if failed {
                    (WaitReason::Error, failure_text(&input))
                } else {
                    (WaitReason::TurnDone, one_line(text, 200))
                };
                reports.push(Report::Status(LiveStatus::Waiting(reason)));
                reports.push(Report::Detail(detail));
                reply(reports)
            }
            hooks::NOTIFY => {
                let message = str_at(&input, "message").unwrap_or_default();
                let reason = match str_at(&input, "notification_type") {
                    // The held request already says this, with the details.
                    Some("permission_prompt") if self.inbox => return reply(Vec::new()),
                    Some("idle_prompt") => {
                        // Claude waited a minute at its prompt: no turn runs.
                        if !self.turn {
                            return reply(Vec::new());
                        }
                        self.turn = false;
                        WaitReason::TurnDone
                    }
                    // Said in passing: nothing waits for you.
                    Some("auth_success" | "elicitation_complete" | "elicitation_response") => {
                        return reply(Vec::new());
                    }
                    _ => {
                        self.notified = true;
                        WaitReason::Question
                    }
                };
                reply(vec![
                    Report::Status(LiveStatus::Waiting(reason)),
                    Report::Detail(one_line(message, 200)),
                ])
            }
            hooks::PRE_TOOL => {
                self.turn = true;
                // Asks through its own request, when the inbox takes those.
                if matches!(tool.as_str(), "AskUserQuestion" | "ExitPlanMode") {
                    let (summary, ..) = describe(&tool, &tool_input, &self.cwd);
                    return reply(if self.inbox {
                        Vec::new()
                    } else {
                        vec![
                            Report::Status(LiveStatus::Waiting(WaitReason::Question)),
                            Report::Detail(summary),
                        ]
                    });
                }
                reply(vec![
                    Report::Status(LiveStatus::Running),
                    Report::Detail(self.doing(&tool, &tool_input)),
                ])
            }
            hooks::POST_TOOL | hooks::TOOL_FAILED => {
                let mut reports = self.ran(&tool, &tool_input);
                reports.push(Report::Status(LiveStatus::Running));
                reports.push(Report::Detail(String::new()));
                let response = input.get("tool_response").unwrap_or(&Value::Null).clone();
                if call.hook == hooks::POST_TOOL || tool == "Bash" {
                    reports.extend(self.finished(&tool, &tool_input, &response));
                }
                reply(reports)
            }
            hooks::COMPACT => reply(vec![Report::Detail(
                "Summarising the conversation to free up context".to_owned(),
            )]),
            hooks::PERMISSION => self.permission(input),
            // Cost (spec 0023): the status line hook sees the session's running
            // total. The status line itself stays empty. Its token counts are
            // the size of the context, so the transcript gives the tokens.
            hooks::STATUS_LINE => reply(
                session_cost(&input)
                    .map(|total| {
                        vec![Report::Usage(UsageReport {
                            cost_micros: Some(self.cost.seen(total)),
                            currency: Some("USD".to_owned()),
                            ..UsageReport::default()
                        })]
                    })
                    .unwrap_or_default(),
            ),
            _ => reply(Vec::new()),
        }
    }

    fn on_tick(&mut self, _now_ms: i64) -> Vec<Report> {
        Vec::new()
    }

    /// What no hook says: the trust question, an interrupted turn, and a
    /// request you answered in Claude's own terminal.
    fn on_screen(&mut self, screen: &ScreenView, now_ms: i64) -> Vec<Report> {
        // Claude's countdown keeps the screen moving, so this can't wait for
        // rest. It isn't part of the news: that would come every second.
        let attempt = screen.rows.iter().rev().find_map(|r| retry_line(r));
        let mut reports = if self.turn {
            self.retries.see(attempt, now_ms)
        } else {
            Vec::new()
        };
        if screen.quiet_ms < SETTLED_MS {
            for a in &mut self.asked {
                a.shown |= asking(screen);
            }
            return reports;
        }
        reports.extend(self.trust_question(screen));
        if self.trust.is_some() {
            return reports;
        }
        let dialog = asking(screen);
        if dialog {
            for a in &mut self.asked {
                a.shown = true;
            }
            return reports;
        }
        let working = screen.shows("esc to interrupt");
        if self.asked.iter().any(|a| a.shown) {
            reports.extend(self.settle_all(if working {
                SettledOutcome::Approved
            } else {
                SettledOutcome::Denied
            }));
        }
        if std::mem::take(&mut self.notified) && (working || self.turn) {
            reports.push(Report::Status(LiveStatus::Running));
        }
        let over =
            screen.shows("Interrupted") || self.restored(screen) || screen.quiet_ms >= STILL_MS;
        if self.turn && self.asked.is_empty() && !working && at_prompt(screen) && over {
            self.turn = false;
            reports.push(Report::Status(LiveStatus::Waiting(WaitReason::TurnDone)));
            reports.push(Report::Detail("Interrupted".to_owned()));
        }
        reports
    }

    fn hold_reply(&mut self, key: &str, decision: &Decision) -> HookReply {
        let asked = self
            .asked
            .iter()
            .position(|a| a.key == key)
            .map(|i| self.asked.remove(i));
        let allowed = decision.verdict == Verdict::Approve;
        let body = match (allowed, &asked) {
            (true, Some(a)) if a.tool == "AskUserQuestion" => json!({
                "behavior": "allow", "updatedInput": answered(&a.input, &decision.answers),
            }),
            (true, Some(a)) if a.tool == "ExitPlanMode" => {
                json!({ "behavior": "allow", "updatedInput": a.input })
            }
            (true, Some(a)) if decision.always => json!({
                "behavior": "allow", "updatedPermissions": for_session(&a.suggestions),
            }),
            (true, _) => json!({ "behavior": "allow" }),
            (false, _) => json!({
                "behavior": "deny",
                "message": decision.message.clone().unwrap_or_else(|| "Denied in switchyard".to_owned()),
            }),
        };
        let body = json!({
            "hookSpecificOutput": { "hookEventName": "PermissionRequest", "decision": body }
        });
        HookReply {
            stdout: serde_json::to_vec(&body).unwrap_or_default(),
            exit_code: 0,
        }
    }

    /// Only the trust question is answered by typing.
    fn input_reply(&mut self, key: &str, decision: &Decision) -> Vec<Vec<u8>> {
        match self.trust.take().filter(|_| key == TRUST_KEY) {
            Some(trust) if decision.verdict == Verdict::Approve => vec![trust.yes],
            Some(_) => vec![b"\x1b".to_vec()],
            None => Vec::new(),
        }
    }

    /// Esc twice empties the prompt box, so that a message isn't added to a
    /// prompt an interrupt put back there. On an empty box it would open a
    /// menu instead, and during a turn it would end that.
    fn message(&mut self, text: &str, screen: &ScreenView) -> Vec<Vec<u8>> {
        let mut keys = Vec::new();
        if self.restored(screen) && !screen.shows("esc to interrupt") {
            keys.extend([b"\x1b".to_vec(), b"\x1b".to_vec()]);
        }
        keys.extend(type_message(text, screen));
        keys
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
    fn models_should_come_from_the_initialize_answer_without_the_default_alias() {
        let query = ClaudeAdapter.model_query("/d").unwrap();
        let answered = |stdout: &str| {
            ClaudeAdapter.interpret_models(&ProbeResult {
                probe: query.probe.clone(),
                outcome: ProbeOutcome::Exited(ExitInfo {
                    code: Some(0),
                    signal: None,
                }),
                stdout: stdout.into(),
                stderr: Vec::new(),
            })
        };
        assert_eq!(
            [
                answered(concat!(
                    r#"{"type":"system","subtype":"other"}"#,
                    "\n",
                    r#"{"type":"control_response","response":{"subtype":"success","request_id":"models","response":{"models":[{"value":"default","displayName":"Default (recommended)"},{"value":"opus","displayName":"Opus 5.5","description":"For complex work"},{"value":"opus[1m]","displayName":"opus[1m]"}]}}}"#,
                )),
                answered(
                    r#"{"type":"control_response","response":{"subtype":"error","request_id":"models","error":"not signed in"}}"#
                ),
                answered(""),
            ],
            [
                Ok(vec![
                    AgentModel {
                        id: "opus".into(),
                        name: Some("Opus 5.5".into()),
                        description: Some("For complex work".into()),
                    },
                    AgentModel {
                        id: "opus[1m]".into(),
                        name: None,
                        description: None,
                    },
                ]),
                Err("not signed in".to_owned()),
                Err("claude did not answer with its models".to_owned()),
            ]
        );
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
    fn a_launch_without_a_mode_should_tell_claude_to_ask() {
        for options in [json!({}), Value::Null, json!({ "permission_mode": null })] {
            let args = ClaudeAdapter.launch(&request(options)).unwrap().plan.args;
            let at = args.iter().position(|a| a == "--permission-mode").unwrap();
            assert_eq!(args[at + 1], "default");
        }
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

    fn decoder() -> ClaudeDecoder {
        ClaudeDecoder::new("/w/t".into(), true, false)
    }

    fn hook(d: &mut ClaudeDecoder, name: &str, payload: Value) -> HookOutcome {
        d.on_hook(
            &HookCall {
                hook: name.into(),
                args: vec![],
                stdin: payload.to_string().into_bytes(),
            },
            0,
        )
    }

    fn held(outcome: HookOutcome) -> ApprovalRequest {
        match outcome.response {
            HookResponse::Hold(request) => request,
            HookResponse::Reply(_) => panic!("not held"),
        }
    }

    fn decision(reply: &HookReply) -> Value {
        let body: Value = serde_json::from_slice(&reply.stdout).unwrap();
        body["hookSpecificOutput"]["decision"].clone()
    }

    fn screen(rows: &[&str]) -> ScreenView {
        ScreenView {
            rows: rows.iter().map(|r| (*r).to_owned()).collect(),
            quiet_ms: SETTLED_MS,
            ..ScreenView::default()
        }
    }

    const WAITING: Report = Report::Status(LiveStatus::Waiting(WaitReason::TurnDone));

    #[test]
    fn a_finished_turn_should_say_so_and_journal_the_message() {
        let mut d = decoder();
        let out = hook(
            &mut d,
            "stop",
            json!({ "last_assistant_message": "Done.\nTests pass." }),
        );
        assert_eq!(
            out.reports,
            [
                Report::Event(AgentEvent::Message {
                    role: MessageRole::Agent,
                    text: "Done.\nTests pass.".into()
                }),
                WAITING,
                Report::Detail("Done.".into()),
            ]
        );
    }

    #[test]
    fn a_turn_that_failed_should_say_why() {
        let mut d = decoder();
        let out = hook(
            &mut d,
            "stop_failed",
            json!({ "error": "rate_limit", "last_assistant_message": "API Error: Rate limit reached" }),
        );
        assert_eq!(
            out.reports,
            [
                Report::Status(LiveStatus::Waiting(WaitReason::Error)),
                Report::Detail("Rate limit reached".into()),
            ]
        );
    }

    #[test]
    fn retries_should_be_told_once_each_and_cleared_when_over() {
        let mut d = decoder();
        let line = "✻ 401 This API key has expired. · retrying in 4s · attempt 4/10";
        let moving = |row: &str| ScreenView {
            quiet_ms: 0,
            ..screen(&[row, "❯ ", "esc to interrupt"])
        };
        assert_eq!(d.on_screen(&moving(line), 0), [], "no turn, no retry");
        hook(&mut d, "prompt", json!({ "prompt": "go" }));
        let told = |n| {
            Report::Detail(format!(
                "401 This API key has expired. · trying again ({n} of 10)"
            ))
        };
        // No attempt can make an expired key work, so it needs you right away.
        assert_eq!(
            d.on_screen(&moving(line), 0),
            [
                Report::Status(LiveStatus::Waiting(WaitReason::Error)),
                told(4)
            ]
        );
        assert_eq!(
            d.on_screen(&moving(&line.replace("4s", "3s")), 0),
            [],
            "the countdown alone is no news"
        );
        assert_eq!(
            d.on_screen(&moving(&line.replace("4/10", "5/10")), 0),
            [told(5)]
        );
        assert_eq!(d.on_screen(&moving("✻ Thinking…"), 0), []);
        assert_eq!(
            d.on_screen(&moving("It kept retrying in 4s steps"), 60_000),
            [
                Report::Status(LiveStatus::Running),
                Report::Detail(String::new())
            ]
        );
    }

    #[test]
    fn a_tool_call_should_say_what_runs_then_journal_it() {
        let mut d = decoder();
        let call = json!({ "tool_name": "Edit", "tool_input": { "file_path": "/w/t/src/a.rs" } });
        assert_eq!(
            hook(&mut d, "pre_tool", call.clone()).reports,
            [
                Report::Status(LiveStatus::Running),
                Report::Detail("Editing src/a.rs".into())
            ]
        );
        assert_eq!(
            hook(&mut d, "post_tool", call).reports,
            [
                Report::Status(LiveStatus::Running),
                Report::Detail(String::new()),
                Report::Event(AgentEvent::FileChanged {
                    path: "src/a.rs".into(),
                    change: FileChange::Modified,
                    from_path: None
                })
            ]
        );
    }

    #[test]
    fn a_permission_should_carry_the_command_reason_and_what_always_covers() {
        let mut d = decoder();
        let request = held(hook(
            &mut d,
            "permission",
            json!({ "tool_name": "Bash",
                "tool_input": { "command": "npm test", "description": "Run the tests" },
                "permission_suggestions": [{ "type": "addRules", "behavior": "allow", "destination": "localSettings",
                    "rules": [{ "toolName": "Bash", "ruleContent": "npm test *" }] }] }),
        ));
        assert_eq!(
            (
                request.summary.as_str(),
                request.reason.as_deref(),
                request.always.as_deref()
            ),
            ("npm test", Some("Run the tests"), Some("npm test *"))
        );
        let always = Decision {
            always: true,
            ..Decision::approve()
        };
        // "Always" lasts for the session: no settings file appears in the worktree.
        assert_eq!(
            decision(&d.hold_reply(&request.key, &always)),
            json!({ "behavior": "allow", "updatedPermissions": [{ "type": "addRules", "behavior": "allow",
                "destination": "session", "rules": [{ "toolName": "Bash", "ruleContent": "npm test *" }] }] })
        );
    }

    #[test]
    fn a_question_should_get_your_answers_in_claudes_own_shape() {
        let mut d = decoder();
        let asked = json!({ "questions": [{ "question": "Which storage?", "header": "Storage", "multiSelect": true,
            "options": [{ "label": "A", "description": "a" }, { "label": "B", "description": "b" }] }] });
        let request = held(hook(
            &mut d,
            "permission",
            json!({ "tool_name": "AskUserQuestion", "tool_input": asked }),
        ));
        let ApprovalDetail::Question { questions } = &request.detail else {
            panic!("not a question");
        };
        assert!(questions[0].multiple && questions[0].custom);
        let answer = Decision {
            answers: vec![vec!["A".into(), "B".into()]],
            ..Decision::approve()
        };
        assert_eq!(
            decision(&d.hold_reply(&request.key, &answer))["updatedInput"]["answers"],
            json!({ "Which storage?": "A, B" })
        );
    }

    const DIALOG: &[&str] = &[" Do you want to proceed?", " ❯ 1. Yes", "   2. No"];

    fn asks(d: &mut ClaudeDecoder) -> String {
        hook(d, "prompt", json!({ "prompt": "go" }));
        let key = held(hook(
            d,
            "permission",
            json!({ "tool_name": "Bash", "tool_input": { "command": "npm test" } }),
        ))
        .key;
        assert_eq!(d.on_screen(&screen(DIALOG), 0), []);
        key
    }

    #[test]
    fn a_request_answered_in_the_terminal_should_leave_the_inbox() {
        let mut d = decoder();
        let key = asks(&mut d);
        // Yes: the dialog is gone and Claude works.
        assert_eq!(
            d.on_screen(&screen(&["✽ Working…", "❯ ", "esc to interrupt"]), 0),
            [Report::ApprovalSettled {
                key,
                outcome: SettledOutcome::Approved
            }]
        );
        // No: the dialog is gone, and so is the turn. Claude sends no hook for it.
        let key = asks(&mut d);
        assert_eq!(
            d.on_screen(
                &screen(&[
                    "  ⎿  Interrupted · What should Claude do instead?",
                    "❯ ",
                    "? for shortcuts"
                ]),
                0
            ),
            [
                Report::ApprovalSettled {
                    key,
                    outcome: SettledOutcome::Denied
                },
                WAITING,
                Report::Detail("Interrupted".into())
            ]
        );
    }

    #[test]
    fn a_tool_that_ran_should_settle_its_own_request_only() {
        let mut d = decoder();
        let first = held(hook(
            &mut d,
            "permission",
            json!({ "tool_name": "Bash", "tool_input": { "command": "npm test" } }),
        ))
        .key;
        held(hook(
            &mut d,
            "permission",
            json!({ "tool_name": "Bash", "tool_input": { "command": "ls" } }),
        ));
        let out = hook(
            &mut d,
            "post_tool",
            json!({ "tool_name": "Bash", "tool_input": { "command": "npm test", "timeout": 5 } }),
        );
        assert_eq!(
            out.reports[0],
            Report::ApprovalSettled {
                key: first,
                outcome: SettledOutcome::Approved
            }
        );
        assert_eq!(d.asked.len(), 1);
    }

    #[test]
    fn an_interrupted_turn_should_read_as_done_only_at_the_prompt() {
        let mut d = decoder();
        hook(&mut d, "prompt", json!({ "prompt": "go" }));
        let moving = ScreenView {
            quiet_ms: 0,
            ..screen(&["Interrupted", "❯ "])
        };
        assert_eq!(d.on_screen(&moving, 0), []);
        // An old "Interrupted" further up, while Claude works again.
        assert_eq!(
            d.on_screen(&screen(&["Interrupted", "❯ ", "esc to interrupt"]), 0),
            []
        );
        let idle = screen(&["Interrupted", "❯ ", "? for shortcuts"]);
        assert_eq!(
            d.on_screen(&idle, 0),
            [WAITING, Report::Detail("Interrupted".into())]
        );
        assert_eq!(d.on_screen(&idle, 0), []);
    }

    #[test]
    fn an_early_interrupt_should_end_the_turn_and_empty_the_box_for_the_next_message() {
        let mut d = decoder();
        hook(
            &mut d,
            "prompt",
            json!({ "prompt": "Add dark mode\nand tests" }),
        );
        let working = screen(&[
            "❯ Add dark mode",
            "✽ Working…",
            "❯\u{a0}",
            "esc to interrupt",
        ]);
        assert_eq!(d.on_screen(&working, 0), []);
        assert_eq!(
            d.message("more", &working),
            [b"more".to_vec(), b"\r".to_vec()]
        );
        // Claude takes the prompt back out of the conversation, and says nothing.
        let back = screen(&["❯ Add dark mode", "  and tests", "⏸ manual mode on"]);
        assert_eq!(
            d.on_screen(&back, 0),
            [WAITING, Report::Detail("Interrupted".into())]
        );
        assert_eq!(
            d.message("more", &back),
            [
                b"\x1b".to_vec(),
                b"\x1b".to_vec(),
                b"more".to_vec(),
                b"\r".to_vec()
            ]
        );
        // The same prompt further up, as part of the conversation.
        let sent = screen(&["❯ Add dark mode", "⏺ Done.", "❯\u{a0}", "⏸ manual mode on"]);
        assert_eq!(d.message("more", &sent), [b"more".to_vec(), b"\r".to_vec()]);
    }

    #[test]
    fn a_turn_that_ends_without_a_word_should_be_over_once_the_screen_is_still() {
        let mut d = decoder();
        hook(&mut d, "prompt", json!({ "prompt": "go" }));
        let idle = |quiet_ms| ScreenView {
            quiet_ms,
            ..screen(&["⏺ Half an answer", "❯ ", "⏸ manual mode on"])
        };
        assert_eq!(d.on_screen(&idle(SETTLED_MS), 0), []);
        assert_eq!(
            d.on_screen(&idle(STILL_MS), 0),
            [WAITING, Report::Detail("Interrupted".into())]
        );
    }

    #[test]
    fn a_dialog_claude_only_notifies_about_should_count_until_it_is_gone() {
        let mut d = decoder();
        hook(&mut d, "prompt", json!({ "prompt": "go" }));
        let out = hook(
            &mut d,
            "notify",
            json!({ "message": "Needs your choice", "notification_type": "new_kind" }),
        );
        assert_eq!(
            out.reports,
            [
                Report::Status(LiveStatus::Waiting(WaitReason::Question)),
                Report::Detail("Needs your choice".into())
            ]
        );
        let dialog = screen(&[" ❯ No", "   Yes", " tab to amend · esc to cancel"]);
        assert_eq!(d.on_screen(&dialog, 0), []);
        let working = screen(&["✽ Working…", "❯ ", "esc to interrupt"]);
        assert_eq!(
            d.on_screen(&working, 0),
            [Report::Status(LiveStatus::Running)]
        );
        assert_eq!(d.on_screen(&working, 0), []);
        let aside = hook(
            &mut d,
            "notify",
            json!({ "message": "Signed in", "notification_type": "auth_success" }),
        );
        assert_eq!(aside.reports, []);
    }

    #[test]
    fn the_trust_question_should_be_an_approval_that_picks_yes() {
        let mut d = decoder();
        let asks = screen(&[
            " Quick safety check",
            " ❯ No, exit",
            "   Yes, I trust this folder",
        ]);
        let out = d.on_screen(&asks, 0);
        assert!(
            matches!(&out[..], [Report::ApprovalRequested(r)] if r.detail == ApprovalDetail::Trust { path: "/w/t".into() })
        );
        assert_eq!(d.on_screen(&asks, 0), [], "asked once");
        assert_eq!(
            d.input_reply(TRUST_KEY, &Decision::approve()),
            [b"\x1b[B\r"]
        );
    }

    #[test]
    fn the_task_list_should_count_as_progress() {
        let mut d = decoder();
        for (id, subject) in [("1", "Read"), ("2", "Write")] {
            hook(
                &mut d,
                "post_tool",
                json!({ "tool_name": "TaskCreate", "tool_input": { "subject": subject }, "tool_response": { "task": { "id": id } } }),
            );
        }
        let update = |status: &str, id: &str| json!({ "tool_name": "TaskUpdate", "tool_input": { "taskId": id, "status": status } });
        hook(&mut d, "post_tool", update("completed", "1"));
        let out = hook(&mut d, "post_tool", update("in_progress", "2"));
        assert_eq!(
            out.reports.last(),
            Some(&Report::Progress(Progress {
                done: 1,
                total: 2,
                current: Some("Write".into())
            }))
        );
    }

    #[test]
    fn a_resumed_run_should_cost_only_what_it_added() {
        let status = |d: &mut ClaudeDecoder, cost: f64| {
            let out = hook(
                d,
                hooks::STATUS_LINE,
                json!({ "cost": { "total_cost_usd": cost },
                    "context_window": { "total_input_tokens": 268_494, "total_output_tokens": 703 } }),
            );
            match &out.reports[..] {
                [Report::Usage(u)] => (u.cost_micros, u.output_tokens),
                other => panic!("no usage: {other:?}"),
            }
        };
        let mut first = ClaudeDecoder::new("/w/t".into(), true, false);
        assert_eq!(status(&mut first, 4.416_089), (Some(4_416_089), None));
        let mut again = ClaudeDecoder::new("/w/t".into(), true, true);
        assert_eq!(
            [4.416_089, 5.0, 7.168_591, 0.5].map(|c| status(&mut again, c).0),
            [Some(0), Some(583_911), Some(2_752_502), Some(3_252_502)]
        );
    }

    #[test]
    fn a_transcript_should_count_each_answer_of_the_run_once() {
        let since = utc_ms("2026-12-12T03:55:00Z").unwrap();
        let mut reader = ClaudeAdapter.record_reader(since).unwrap();
        let answer = |id: &str, at: &str, output: u64| {
            json!({ "type": "assistant", "timestamp": at, "message": { "id": id, "usage": {
                "input_tokens": 2, "output_tokens": output,
                "cache_read_input_tokens": 100, "cache_creation_input_tokens": 10 } } })
            .to_string()
        };
        for line in [
            answer("before", "2026-12-12T00:22:45.240Z", 1293),
            answer("a", "2026-12-12T03:55:08.653Z", 1),
            answer("a", "2026-12-12T03:55:08.900Z", 1314),
            json!({ "type": "user", "timestamp": "2026-12-12T03:56:00Z", "text": "\"usage\"" })
                .to_string(),
            answer("b", "2026-12-12T03:56:16.346Z", 259),
            r#"{"type":"assistant","message":{"usage":"#.to_owned(),
        ] {
            reader.line(&line);
        }
        assert_eq!(
            reader.usage(),
            UsageReport {
                input_tokens: Some(4),
                output_tokens: Some(1573),
                cache_read_tokens: Some(200),
                cache_write_tokens: Some(20),
                ..UsageReport::default()
            }
        );
    }
}
