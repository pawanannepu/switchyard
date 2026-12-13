//! The OpenAI Codex CLI adapter (spec 0014, spec 0032).
//!
//! Codex runs interactive in the run's terminal through its own CLI. Its
//! Claude compatible hooks are added for this run only with a `-c hooks=…`
//! config override, so the engine learns its status, session and permission
//! requests without touching your `~/.codex` files or tokens.
//!
//! Codex runs a hook only once it is trusted, and otherwise stops to ask at
//! its start. The override therefore also carries the trust record Codex
//! itself would save for exactly these hooks ([`trust_record`]). Hooks in your
//! repositories stay under Codex's own review.

use sha2::{Digest, Sha256};
use sy_adapter_api::serde_json::{self, Value, json};
use sy_adapter_api::{
    AdapterError, AgentAdapter, AgentEvent, AgentModel, ApprovalDetail, ApprovalRequest, Attempt,
    Capabilities, Decision, Detection, ExitInfo, ExitOutcome, FileChange, HookCall, HookOutcome,
    HookReply, HookResponse, Launch, LaunchPlan, LaunchRequest, LiveStatus, MessageRole,
    ModelQuery, Probe, ProbeOutcome, ProbeResult, Progress, RecordReader, Report, Retries,
    RunDecoder, ScreenView, SessionRecord, SettledOutcome, SignedIn, StatusSource, StopPlan,
    Tokens, UsageReport, Verdict, WaitReason, cut_text, hook_command, model_answer, one_line,
    relative_to, str_at, unique_models, utc_ms,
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

/// The hooks a run gets: Codex's event name, its name in trust records, our
/// hook name, and how long Codex waits for it, in seconds. `Interrupt` allows
/// no more than one.
const HOOKS: &[(&str, &str, &str, u64)] = &[
    ("SessionStart", "session_start", "session_start", 30),
    ("UserPromptSubmit", "user_prompt_submit", "prompt", 30),
    ("PreToolUse", "pre_tool_use", "pre_tool", 30),
    ("PostToolUse", "post_tool_use", "post_tool", 30),
    ("Stop", "stop", "stop", 30),
    ("Interrupt", "interrupt", "interrupt", 1),
];
/// The one that waits for you, when approvals go to the inbox.
const PERMISSION: (&str, &str, &str, u64) = (
    "PermissionRequest",
    "permission_request",
    "permission",
    3600,
);

/// How Codex names and fingerprints a hook it trusts: the key says where the
/// hook is configured (this run's command line), the hash covers the whole
/// hook, so a changed command is a new one to review.
fn trust_record(event: &str, command: &str, timeout: u64) -> (String, String) {
    // Codex hashes the hook as JSON with sorted keys and every default filled in.
    let hook = json!({
        "event_name": event,
        "hooks": [{ "async": false, "command": command, "timeout": timeout, "type": "command" }],
    });
    let digest = Sha256::digest(hook.to_string().as_bytes());
    let hex: String = digest.iter().map(|b| format!("{b:02x}")).collect();
    (
        format!("/<session-flags>/config.toml:{event}:0:0"),
        format!("sha256:{hex}"),
    )
}

/// The inline TOML `hooks` table for this run.
fn hooks_override(req: &LaunchRequest, inbox: bool) -> String {
    let quiet = HookReply::default();
    let (mut tables, mut trusted) = (Vec::new(), Vec::new());
    for (event, label, hook, timeout) in HOOKS.iter().chain(inbox.then_some(&PERMISSION)) {
        let command = hook_command(&req.signal, hook, &quiet).shell;
        tables.push(format!(
            "{event}=[{{hooks=[{{type=\"command\",command={},timeout={timeout}}}]}}]",
            toml_string(&command)
        ));
        let (key, hash) = trust_record(label, &command, *timeout);
        trusted.push(format!(
            "{}={{trusted_hash={}}}",
            toml_string(&key),
            toml_string(&hash)
        ));
    }
    format!(
        "hooks={{{},state={{{}}}}}",
        tables.join(","),
        trusted.join(",")
    )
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

    /// `codex debug models` prints the catalog Codex refreshes from its
    /// server, as JSON. Its own picker hides every entry not marked `list`.
    fn model_query(&self, _cwd: &str) -> Option<ModelQuery> {
        Some(ModelQuery {
            probe: Probe {
                program: PROGRAM.to_owned(),
                args: vec!["debug".to_owned(), "models".to_owned()],
                timeout_ms: 30_000,
            },
            stdin: Vec::new(),
        })
    }

    fn record_reader(&self, since_ms: i64) -> Option<Box<dyn RecordReader>> {
        Some(Box::new(Rollout {
            since_ms,
            before: Tokens::default(),
            spent: Tokens::default(),
        }))
    }

    fn interpret_models(&self, result: &ProbeResult) -> Result<Vec<AgentModel>, String> {
        let catalog: Value = serde_json::from_slice(model_answer(result)?)
            .map_err(|_| "codex debug models did not print its catalog".to_owned())?;
        let models = catalog
            .get("models")
            .and_then(Value::as_array)
            .ok_or("codex debug models did not print its catalog")?;
        let text = |m: &Value, key: &str| m.get(key).and_then(Value::as_str).map(str::to_owned);
        Ok(unique_models(
            models
                .iter()
                .filter(|m| m.get("visibility").and_then(Value::as_str) == Some("list"))
                .filter_map(|m| {
                    let id = text(m, "slug").filter(|id| safe_word(id))?;
                    Some(AgentModel {
                        name: text(m, "display_name").filter(|n| *n != id),
                        description: text(m, "description").filter(|d| !d.is_empty()),
                        id,
                    })
                }),
        ))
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
            // Not `projects."<path>".trust_level`: Codex splits that at every dot.
            format!(
                "projects={{{}={{trust_level=\"trusted\"}}}}",
                toml_string(&req.cwd)
            ),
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
            decoder: Box::new(CodexDecoder::new(req.cwd.clone())),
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

/// A permission request whose hook the engine holds.
struct Asked {
    key: String,
    command: Option<String>,
}

/// Adds up the tokens in Codex's record of a session. It repeats the
/// session's running total, so what came on top since the run began counts.
struct Rollout {
    since_ms: i64,
    before: Tokens,
    spent: Tokens,
}

impl RecordReader for Rollout {
    fn line(&mut self, line: &str) {
        if !line.contains("\"total_token_usage\"") {
            return;
        }
        let Ok(entry) = serde_json::from_str::<Value>(line) else {
            return;
        };
        let Some(total) = entry.pointer("/payload/info/total_token_usage") else {
            return;
        };
        let count = |key: &str| total.get(key).and_then(Value::as_u64).unwrap_or(0);
        // Its input has the cached part in it, its output what it thought.
        let cached = count("cached_input_tokens");
        let total = Tokens {
            input: count("input_tokens").saturating_sub(cached),
            output: count("output_tokens"),
            cache_read: cached,
            cache_write: 0,
        };
        let added = total.since(self.before);
        self.before = total;
        let at = str_at(&entry, "timestamp").and_then(utc_ms);
        if at.is_some_and(|at| at >= self.since_ms) {
            self.spent = self.spent.plus(added);
        }
    }

    fn usage(&self) -> UsageReport {
        self.spent.into()
    }
}

/// The record a hook's input names.
fn record(input: &Value) -> Option<Report> {
    let file = str_at(input, "transcript_path").filter(|f| !f.is_empty())?;
    Some(Report::Record(SessionRecord {
        file: file.to_owned(),
        folder: None,
    }))
}

struct CodexDecoder {
    cwd: String,
    /// A hook has reported, so the screen only fills gaps.
    reporting: bool,
    /// A turn is under way.
    turn: bool,
    asked: Vec<Asked>,
    /// The start question on the screen became an approval.
    trust_asked: bool,
    retries: Retries,
    from_screen: Option<LiveStatus>,
    next_key: u64,
}

/// A working Codex counts seconds on the screen, so one that holds still this
/// long (ms) isn't working.
const QUIET_MS: i64 = 2500;
/// The key of the trust question's approval.
const TRUST_KEY: &str = "trust";

fn reply(reports: Vec<Report>) -> HookOutcome {
    HookOutcome {
        reports,
        response: HookResponse::Reply(HookReply::default()),
    }
}

fn command_of(input: &Value) -> Option<String> {
    match input.get("command").or_else(|| input.get("cmd")) {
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

/// The files a Codex patch (`*** Update File: …`) touches.
fn patched_files(patch: &str) -> Vec<(String, FileChange)> {
    patch
        .lines()
        .filter_map(|l| {
            let rest = l.strip_prefix("*** ")?;
            [
                ("Add File: ", FileChange::Added),
                ("Update File: ", FileChange::Modified),
                ("Delete File: ", FileChange::Deleted),
            ]
            .iter()
            .find_map(|(verb, change)| Some((rest.strip_prefix(verb)?.trim().to_owned(), *change)))
        })
        .collect()
}

/// A patch without its envelope, so it reads as a diff.
fn patch_diff(patch: &str) -> String {
    patch
        .lines()
        .filter(|l| !matches!(*l, "*** Begin Patch" | "*** End Patch"))
        .collect::<Vec<_>>()
        .join("\n")
}

fn is_shell(tool: &str) -> bool {
    matches!(
        tool,
        "Bash" | "shell" | "shell_command" | "exec_command" | "local_shell"
    )
}

/// The selected row of a Codex menu (`› 1. Yes`) is on the screen.
fn asking(screen: &ScreenView) -> bool {
    screen.rows.iter().any(|r| {
        r.trim_start()
            .strip_prefix('›')
            .is_some_and(|rest| rest.trim_start().starts_with(|c: char| c.is_ascii_digit()))
    })
}

/// Codex's prompt box is on the screen.
fn at_prompt(screen: &ScreenView) -> bool {
    screen.rows.iter().any(|r| r.trim_start().starts_with('›')) && !asking(screen)
}

/// `• Reconnecting... 2/5 (6s • esc to interrupt)`, with the reason below it.
fn retry_line(screen: &ScreenView) -> Option<Attempt> {
    let at = screen
        .rows
        .iter()
        .rposition(|r| r.contains("Reconnecting...") && r.contains("esc to interrupt"))?;
    let (_, count) = screen.rows[at].split_once("Reconnecting...")?;
    let (nth, of) = count.split_whitespace().next()?.split_once('/')?;
    let why = screen
        .rows
        .get(at + 1)
        .and_then(|r| r.trim_start().strip_prefix('└'))
        .map_or_else(|| "Connection lost".to_owned(), failure);
    Some(Attempt::new(&why, nth.parse().ok()?, of.parse().ok()?))
}

/// What ended the last turn: the `■` row below its prompt. Codex says this
/// about errors and about an interrupt, and no hook does for an error.
fn ended_by(screen: &ScreenView) -> Option<String> {
    let at = screen.rows.iter().rposition(|r| r.starts_with('■'))?;
    let later = &screen.rows[at + 1..];
    // Two: a later prompt and the box. Then it ended an older turn.
    if later.iter().filter(|r| r.starts_with('›')).count() > 1 {
        return None;
    }
    let mut text = screen.rows[at].trim_start_matches('■').trim().to_owned();
    for row in later.iter().take_while(|r| !r.trim().is_empty()) {
        text.push(' ');
        text.push_str(row.trim());
    }
    Some(text)
}

/// Codex's error text without the parts that only help its developers.
fn failure(text: &str) -> String {
    let text = text.split(", url: ").next().unwrap_or(text).trim();
    let text = text
        .strip_prefix("unexpected status ")
        .or_else(|| text.strip_prefix("Unexpected status "))
        .unwrap_or(text);
    one_line(text, 200)
}

impl CodexDecoder {
    const fn new(cwd: String) -> Self {
        Self {
            cwd,
            reporting: false,
            turn: false,
            asked: Vec::new(),
            trust_asked: false,
            retries: Retries::new(),
            from_screen: None,
            next_key: 1,
        }
    }

    fn settle_all(&mut self, outcome: SettledOutcome) -> Vec<Report> {
        self.asked
            .drain(..)
            .map(|a| Report::ApprovalSettled {
                key: a.key,
                outcome,
            })
            .collect()
    }

    /// What a tool call means, for a card.
    fn doing(&self, tool: &str, input: &Value) -> String {
        let command = command_of(input);
        if is_shell(tool) {
            return match command {
                Some(command) => format!("Running {}", one_line(&command, 160)),
                None => "Running a command".to_owned(),
            };
        }
        if tool == "apply_patch" {
            let files = command.as_deref().map(patched_files).unwrap_or_default();
            return match files.as_slice() {
                [] => "Editing files".to_owned(),
                [(path, _)] => format!("Editing {}", relative_to(&self.cwd, path)),
                many => format!("Editing {} files", many.len()),
            };
        }
        if tool == "update_plan" {
            return "Planning".to_owned();
        }
        match tool.strip_prefix("mcp__").and_then(|t| t.split_once("__")) {
            Some((server, tool)) => format!("Using {tool} from {server}"),
            None => format!("Using {tool}"),
        }
    }

    /// What a finished tool call leaves in the journal.
    fn finished(&self, tool: &str, input: &Value) -> Vec<Report> {
        let command = command_of(input);
        if is_shell(tool) {
            return command
                .map(|c| {
                    Report::Event(AgentEvent::CommandRun {
                        argv: vec![cut_text(&c, 4096)],
                        exit_code: None,
                    })
                })
                .into_iter()
                .collect();
        }
        if tool == "update_plan" {
            let steps = input.get("plan").and_then(Value::as_array);
            return vec![Report::Progress(Progress::count(
                steps.into_iter().flatten().map(|s| {
                    (
                        str_at(s, "step").unwrap_or_default(),
                        str_at(s, "status").unwrap_or_default(),
                    )
                }),
            ))];
        }
        let files = match command {
            Some(patch) if tool == "apply_patch" => patched_files(&patch),
            _ => str_at(input, "file_path")
                .or_else(|| str_at(input, "path"))
                .map(|p| vec![(p.to_owned(), FileChange::Modified)])
                .unwrap_or_default(),
        };
        files
            .into_iter()
            .map(|(path, change)| {
                Report::Event(AgentEvent::FileChanged {
                    path: relative_to(&self.cwd, &path),
                    change,
                    from_path: None,
                })
            })
            .collect()
    }

    fn permission(&mut self, input: Value) -> HookOutcome {
        let tool = str_at(&input, "tool_name").unwrap_or("tool").to_owned();
        let tool_input = input.get("tool_input").cloned().unwrap_or(Value::Null);
        let command = command_of(&tool_input);
        let (summary, detail) = match (&command, tool.as_str()) {
            (Some(patch), "apply_patch") => {
                let files = patched_files(patch);
                let path = match files.as_slice() {
                    [(path, _)] => relative_to(&self.cwd, path),
                    many => format!("{} files", many.len()),
                };
                (
                    path.clone(),
                    ApprovalDetail::FileEdit {
                        path,
                        diff: Some(patch_diff(patch)),
                    },
                )
            }
            (Some(command), _) => (
                one_line(command, 200),
                ApprovalDetail::Command {
                    command: command.clone(),
                    cwd: Some(self.cwd.clone()),
                },
            ),
            (None, _) => match tool.strip_prefix("mcp__").and_then(|t| t.split_once("__")) {
                Some((server, name)) => (
                    format!("{name} from {server}"),
                    ApprovalDetail::McpTool {
                        server: server.to_owned(),
                        tool: name.to_owned(),
                        input: tool_input.clone(),
                    },
                ),
                None => (
                    format!("Use {tool}"),
                    ApprovalDetail::Other {
                        tool: tool.clone(),
                        input: tool_input.clone(),
                    },
                ),
            },
        };
        let key = format!("perm-{}", self.next_key);
        self.next_key += 1;
        self.asked.push(Asked {
            key: key.clone(),
            command,
        });
        HookOutcome {
            reports: Vec::new(),
            response: HookResponse::Hold(ApprovalRequest {
                key,
                summary,
                reason: str_at(&tool_input, "description").map(|d| cut_text(d, 1000)),
                detail,
                always: None,
                raw: input,
            }),
        }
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
        self.reporting = true;
        // The hook says something newer than the screen did.
        self.retries.over();
        self.from_screen = None;
        let tool = str_at(&input, "tool_name").unwrap_or_default().to_owned();
        let tool_input = input.get("tool_input").cloned().unwrap_or(Value::Null);
        match call.hook.as_str() {
            "session_start" => reply(
                str_at(&input, "session_id")
                    .filter(|s| safe_word(s))
                    .map(|s| Report::SessionRef(s.to_owned()))
                    .into_iter()
                    .chain(record(&input))
                    .collect(),
            ),
            "prompt" => {
                self.turn = true;
                let mut r = self.settle_all(SettledOutcome::Unknown);
                r.push(Report::Status(LiveStatus::Running));
                if let Some(p) = str_at(&input, "prompt") {
                    r.push(Report::Event(AgentEvent::Message {
                        role: MessageRole::User,
                        text: cut_text(p, MESSAGE_BYTES),
                    }));
                }
                reply(r)
            }
            "stop" => {
                self.turn = false;
                let text = str_at(&input, "last_assistant_message").unwrap_or_default();
                let mut r = self.settle_all(SettledOutcome::Unknown);
                if !text.is_empty() {
                    r.push(Report::Event(AgentEvent::Message {
                        role: MessageRole::Agent,
                        text: cut_text(text, MESSAGE_BYTES),
                    }));
                }
                r.push(Report::Status(LiveStatus::Waiting(WaitReason::TurnDone)));
                r.push(Report::Detail(one_line(text, 200)));
                reply(r)
            }
            "interrupt" => {
                self.turn = false;
                let mut r = self.settle_all(SettledOutcome::Unknown);
                r.push(Report::Status(LiveStatus::Waiting(WaitReason::TurnDone)));
                r.push(Report::Detail("Interrupted".to_owned()));
                reply(r)
            }
            "pre_tool" => {
                self.turn = true;
                if tool == "request_user_input" {
                    let question = tool_input
                        .pointer("/questions/0/question")
                        .and_then(Value::as_str)
                        .unwrap_or("Codex has a question");
                    return reply(vec![
                        Report::Status(LiveStatus::Waiting(WaitReason::Question)),
                        Report::Detail(one_line(question, 200)),
                    ]);
                }
                reply(vec![
                    Report::Status(LiveStatus::Running),
                    Report::Detail(self.doing(&tool, &tool_input)),
                ])
            }
            "post_tool" => {
                let command = command_of(&tool_input);
                let mut r = Vec::new();
                // It ran, so it was allowed, wherever that happened.
                if let Some(i) = self.asked.iter().position(|a| a.command == command) {
                    r.push(Report::ApprovalSettled {
                        key: self.asked.remove(i).key,
                        outcome: SettledOutcome::Approved,
                    });
                }
                r.push(Report::Status(LiveStatus::Running));
                r.push(Report::Detail(String::new()));
                r.extend(self.finished(&tool, &tool_input));
                reply(r)
            }
            "permission" => self.permission(input),
            _ => reply(Vec::new()),
        }
    }

    fn on_tick(&mut self, _now_ms: i64) -> Vec<Report> {
        Vec::new()
    }

    /// Start questions, prompts in Codex's own terminal, and everything when
    /// its hooks don't run.
    fn on_screen(&mut self, screen: &ScreenView, now_ms: i64) -> Vec<Report> {
        let trust = screen.shows("Trust this folder?");
        if !trust && self.trust_asked {
            self.trust_asked = false;
            return vec![Report::ApprovalSettled {
                key: TRUST_KEY.to_owned(),
                outcome: SettledOutcome::Unknown,
            }];
        }
        if trust {
            if self.trust_asked || screen.quiet_ms < 500 {
                return Vec::new();
            }
            self.trust_asked = true;
            return vec![Report::ApprovalRequested(ApprovalRequest {
                key: TRUST_KEY.to_owned(),
                summary: "Trust the files in this folder".to_owned(),
                reason: Some(
                    "Codex asks this once for a folder it hasn't worked in. Without a yes it exits."
                        .to_owned(),
                ),
                detail: ApprovalDetail::Trust {
                    path: self.cwd.clone(),
                },
                always: None,
                raw: Value::Null,
            })];
        }
        // A held request shows nothing in Codex's terminal.
        if !self.asked.is_empty() {
            return Vec::new();
        }
        if self.turn {
            let news = self.retries.see(retry_line(screen), now_ms);
            if !news.is_empty() {
                return news;
            }
        }
        let (status, detail) = if screen.shows("esc to interrupt") {
            (LiveStatus::Running, None)
        } else if asking(screen) && screen.quiet_ms >= 500 {
            let title = screen
                .rows
                .iter()
                .map(|r| r.trim())
                .rfind(|r| r.ends_with('?') || r.contains("need review"));
            (
                LiveStatus::Waiting(WaitReason::Question),
                Some(title.map_or_else(|| "Asks in its terminal".to_owned(), |t| one_line(t, 200))),
            )
        } else if screen.quiet_ms >= QUIET_MS && at_prompt(screen) {
            match ended_by(screen).filter(|t| !t.starts_with("Conversation interrupted")) {
                Some(error) if self.turn || !self.reporting => (
                    LiveStatus::Waiting(WaitReason::Error),
                    Some(failure(&error)),
                ),
                _ => (
                    LiveStatus::Waiting(WaitReason::TurnDone),
                    self.turn.then(|| "Interrupted".to_owned()),
                ),
            }
        } else {
            return Vec::new();
        };
        // Hooks say when a turn starts and ends; the screen only adds a
        // prompt they don't report, or a turn that ended without a word.
        let gap = match status {
            LiveStatus::Running => !self.reporting,
            LiveStatus::Waiting(WaitReason::Question) => true,
            LiveStatus::Waiting(_) => self.turn || !self.reporting,
        };
        if !gap || self.from_screen == Some(status) {
            if status == LiveStatus::Running {
                self.from_screen = None;
            }
            return Vec::new();
        }
        self.from_screen = Some(status);
        if matches!(
            status,
            LiveStatus::Waiting(WaitReason::TurnDone | WaitReason::Error)
        ) {
            self.turn = false;
        }
        let mut out = vec![Report::Status(status)];
        out.extend(detail.map(Report::Detail));
        out
    }

    fn hold_reply(&mut self, key: &str, decision: &Decision) -> HookReply {
        self.asked.retain(|a| a.key != key);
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

    /// Only the trust question is answered by typing: Enter takes the
    /// selected "Trust and continue", Esc quits.
    fn input_reply(&mut self, key: &str, decision: &Decision) -> Vec<Vec<u8>> {
        if key != TRUST_KEY {
            return Vec::new();
        }
        self.trust_asked = false;
        match decision.verdict {
            Verdict::Approve => vec![b"\r".to_vec()],
            Verdict::Deny => vec![b"\x1b".to_vec()],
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
    fn models_should_be_the_ones_codex_shows_in_its_picker() {
        let answered = |stdout: &str| {
            CodexAdapter.interpret_models(&ProbeResult {
                probe: CodexAdapter.model_query("/d").unwrap().probe,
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
                answered(
                    r#"{"models":[
                        {"slug":"hidden","display_name":"Hidden","visibility":"hide"},
                        {"slug":"gpt-6-luna","display_name":"GPT-6-Luna","description":"Fast.","visibility":"list"}
                    ]}"#
                ),
                answered("not json"),
            ],
            [
                Ok(vec![AgentModel {
                    id: "gpt-6-luna".into(),
                    name: Some("GPT-6-Luna".into()),
                    description: Some("Fast.".into()),
                }]),
                Err("codex debug models did not print its catalog".to_owned()),
            ]
        );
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
        // A worktree path has dots, so it must never be part of a dotted key.
        assert!(
            l.plan
                .args
                .contains(&r#"projects={"/w/t"={trust_level="trusted"}}"#.to_owned())
        );
    }

    /// The hash Codex 0.162.1 itself saved for this hook.
    #[test]
    fn a_trust_record_should_be_the_one_codex_would_save() {
        let command = "/usr/bin/true";
        assert_eq!(
            [
                trust_record("stop", command, 30),
                trust_record("permission_request", command, 3600)
            ],
            [
                (
                    "/<session-flags>/config.toml:stop:0:0".to_owned(),
                    "sha256:277db6aed273bedb309cc8407dab63b6f419a7e39c7f7cc673eec413cf659c81"
                        .to_owned()
                ),
                (
                    "/<session-flags>/config.toml:permission_request:0:0".to_owned(),
                    "sha256:ba0c9557a7b3fa75c0a8b54f95b09fcdd82b79bbb29f78d9d30209b59dffdf36"
                        .to_owned()
                ),
            ]
        );
    }

    fn hook(d: &mut CodexDecoder, name: &str, payload: Value) -> HookOutcome {
        d.on_hook(
            &HookCall {
                hook: name.into(),
                args: vec![],
                stdin: payload.to_string().into_bytes(),
            },
            0,
        )
    }

    fn decoder() -> CodexDecoder {
        CodexDecoder::new("/w/t".into())
    }

    fn screen(rows: &[&str], quiet_ms: i64) -> ScreenView {
        ScreenView {
            rows: rows.iter().map(|r| (*r).to_owned()).collect(),
            quiet_ms,
            ..ScreenView::default()
        }
    }

    #[test]
    fn a_permission_should_carry_the_command_and_codexs_reason() {
        let mut d = decoder();
        let out = hook(
            &mut d,
            "permission",
            json!({ "tool_name": "Bash", "tool_input": { "command": "npm test", "description": "Run outside the sandbox?" } }),
        );
        let HookResponse::Hold(request) = out.response else {
            panic!("not held");
        };
        assert_eq!(
            (request.summary.as_str(), request.reason.as_deref()),
            ("npm test", Some("Run outside the sandbox?"))
        );
        let ran = hook(
            &mut d,
            "post_tool",
            json!({ "tool_name": "Bash", "tool_input": { "command": "npm test" } }),
        );
        assert!(matches!(
            &ran.reports[0],
            Report::ApprovalSettled {
                outcome: SettledOutcome::Approved,
                ..
            }
        ));
    }

    #[test]
    fn a_patch_should_name_its_files() {
        let mut d = decoder();
        let patch =
            "*** Begin Patch\n*** Add File: /w/t/a.js\n+x\n*** Delete File: b.js\n*** End Patch";
        let call = json!({ "tool_name": "apply_patch", "tool_input": { "command": patch } });
        assert_eq!(
            hook(&mut d, "pre_tool", call.clone()).reports[1],
            Report::Detail("Editing 2 files".into())
        );
        let changed = |path: &str, change| {
            Report::Event(AgentEvent::FileChanged {
                path: path.into(),
                change,
                from_path: None,
            })
        };
        assert_eq!(
            hook(&mut d, "post_tool", call).reports[2..],
            [
                changed("a.js", FileChange::Added),
                changed("b.js", FileChange::Deleted)
            ]
        );
    }

    #[test]
    fn an_interrupted_turn_should_not_read_as_working() {
        let mut d = decoder();
        let done = [
            Report::Status(LiveStatus::Waiting(WaitReason::TurnDone)),
            Report::Detail("Interrupted".into()),
        ];
        hook(&mut d, "prompt", json!({ "prompt": "go" }));
        assert_eq!(hook(&mut d, "interrupt", json!({})).reports, done);
        // A Codex without that hook: its clock stops on the screen.
        hook(&mut d, "prompt", json!({ "prompt": "go" }));
        assert_eq!(
            d.on_screen(&screen(&["Working (6s • esc to interrupt)"], QUIET_MS), 0),
            []
        );
        assert_eq!(d.on_screen(&screen(&["› Ask Codex"], QUIET_MS), 0), done);
        assert_eq!(d.on_screen(&screen(&["› Ask Codex"], QUIET_MS), 0), []);
    }

    #[test]
    fn a_failing_request_should_say_why_while_it_retries_and_when_it_gives_up() {
        const BOX: &str = "› Ask Codex to do anything";
        let mut d = decoder();
        let retry = |n: u32| {
            let row = format!("• Reconnecting... {n}/5 (6s • esc to interrupt)");
            let why = "  └ Unexpected status 401 Unauthorized: Key expired., url: http://x/v1";
            screen(&["› Say hi", "", &row, why, "", BOX], 0)
        };
        let told = |text: &str| Report::Detail(text.into());
        hook(&mut d, "prompt", json!({ "prompt": "Say hi" }));
        assert_eq!(
            d.on_screen(&retry(4), 0),
            [
                Report::Status(LiveStatus::Waiting(WaitReason::Error)),
                told("401 Unauthorized: Key expired. · trying again (4 of 5)"),
            ]
        );
        assert_eq!(d.on_screen(&retry(4), 1_000), []);
        assert_eq!(
            d.on_screen(&retry(5), 2_000),
            [told(
                "401 Unauthorized: Key expired. · trying again (5 of 5)"
            )]
        );
        let over = screen(
            &[
                "› Say hi",
                "",
                "■ unexpected status 401 Unauthorized: Key",
                "expired., url: http://x/v1",
                "",
                BOX,
            ],
            QUIET_MS,
        );
        assert_eq!(
            d.on_screen(&over, 3_000),
            [
                Report::Status(LiveStatus::Waiting(WaitReason::Error)),
                told("401 Unauthorized: Key expired."),
            ]
        );
        assert_eq!(d.on_screen(&over, 9_000), []);

        // The next turn is interrupted: the old error isn't what ended it.
        hook(&mut d, "prompt", json!({ "prompt": "Again" }));
        let later = screen(
            &["■ unexpected status 401", "", "› Again", "", BOX],
            QUIET_MS,
        );
        assert_eq!(
            d.on_screen(&later, 20_000),
            [
                Report::Status(LiveStatus::Waiting(WaitReason::TurnDone)),
                told("Interrupted"),
            ]
        );
    }

    #[test]
    fn start_questions_should_reach_you() {
        let mut d = decoder();
        let trust = screen(
            &["Trust this folder? Codex can", "› 1. Trust and continue"],
            600,
        );
        assert!(matches!(
            &d.on_screen(&trust, 0)[..],
            [Report::ApprovalRequested(_)]
        ));
        assert_eq!(d.on_screen(&trust, 0), []);
        assert_eq!(d.input_reply(TRUST_KEY, &Decision::approve()), [b"\r"]);
        let review = screen(&["Hooks need review", "› 1. Review hooks"], 600);
        assert_eq!(
            d.on_screen(&review, 0),
            [
                Report::Status(LiveStatus::Waiting(WaitReason::Question)),
                Report::Detail("Hooks need review".into())
            ]
        );
    }

    #[test]
    fn toml_strings_should_escape_quotes() {
        assert_eq!(toml_string("a\"b\\c"), "\"a\\\"b\\\\c\"");
    }

    #[test]
    fn a_rollout_should_count_what_the_run_added_to_the_sessions_total() {
        let since = utc_ms("2026-12-12T01:00:00Z").unwrap();
        let mut reader = CodexAdapter.record_reader(since).unwrap();
        let total = |at: &str, input: u64, output: u64| {
            json!({ "timestamp": at, "type": "event_msg", "payload": { "type": "token_count", "info": {
                "total_token_usage": { "input_tokens": input, "cached_input_tokens": input / 2, "output_tokens": output,
                    "reasoning_output_tokens": 1, "total_tokens": input + output } } } })
            .to_string()
        };
        for line in [
            total("2026-12-12T00:10:00.000Z", 1000, 50),
            r#"{"timestamp":"2026-12-12T01:00:01Z","payload":{"type":"token_count","info":null}}"#
                .to_owned(),
            total("2026-12-12T01:00:02.000Z", 3000, 80),
            // It repeats itself.
            total("2026-12-12T01:00:03.000Z", 3000, 80),
            total("2026-12-12T01:00:04.000Z", 3200, 90),
        ] {
            reader.line(&line);
        }
        assert_eq!(
            reader.usage(),
            UsageReport {
                input_tokens: Some(1100),
                output_tokens: Some(40),
                cache_read_tokens: Some(1100),
                cache_write_tokens: Some(0),
                ..UsageReport::default()
            }
        );
    }
}
