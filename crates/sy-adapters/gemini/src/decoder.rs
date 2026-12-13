//! Reads one Gemini CLI run: its hooks first, and its screen for what they
//! leave out. It asks one thing at a time, so requests wait in line and only
//! the one on its screen is passed on: keys always answer that one.

use std::collections::VecDeque;

use sy_adapter_api::serde_json::{self, Value};
use sy_adapter_api::{
    AgentEvent, ApprovalDetail, ApprovalRequest, Decision, ExitInfo, ExitOutcome, FileChange,
    HookCall, HookOutcome, HookReply, HookResponse, LiveStatus, MessageRole, Question,
    QuestionOption, Report, RunDecoder, ScreenView, SettledOutcome, StopPlan, Verdict, WaitReason,
    clean_diff, cut_text, one_line, relative_to, str_at, type_message,
};

use crate::{safe_word, screen, usage};

const MESSAGE_BYTES: usize = 16 * 1024;
/// What it reports as its answer when there was none.
const NO_ANSWER: &str = "[no response text]";
/// Where it keeps files of its own, such as its plans.
const ITS_FILES: &str = "/.gemini/tmp/";
/// The screen must hold still this long (ms) before it counts.
const SETTLED_MS: i64 = 900;
/// Its input box must be there this long (ms) before it is typed into.
const READY_MS: i64 = 750;
/// This long (ms) after a message was typed, the box says nothing about it.
const TYPED_MS: i64 = 3000;
/// This long (ms) after its turn ended, the screen says how.
const ENDED_MS: i64 = 600;
/// A dialog must be gone this long (ms) before that means an answer.
const GONE_MS: i64 = 600;

/// A tool call it announced: the tool and its input.
type Call = (String, Value);

pub struct GeminiDecoder {
    cwd: String,
    /// A message to type once its input box is ready.
    typed: Option<String>,
    /// When that was last done.
    typed_at: Option<i64>,
    /// Since when its empty input box is there.
    box_at: Option<i64>,
    /// The request on its screen that was passed on.
    asked: Option<Asked>,
    /// The requests it shows after that one.
    next: VecDeque<Value>,
    /// The last answer was only just typed, so its dialog may still show.
    answering: bool,
    /// The trust question is answered, and shows until Gemini CLI restarts.
    trusted: bool,
    /// Tool calls announced and not finished.
    calls: Vec<Call>,
    /// The last Markdown file it wrote: its name and text. Its plan is one.
    plan: Option<(String, String)>,
    next_key: u64,
    status: Option<LiveStatus>,
    /// Its hooks run. They don't in a folder it doesn't trust.
    hooked: bool,
    /// You refused something, which ends its turn.
    refused: bool,
    /// When its turn ended with no answer: the screen says why.
    silent: Option<i64>,
    /// The number of the request that was answered last, as in "1 of 2".
    passed: Option<u32>,
    /// The dialog on its screen offers "Allow for this session".
    session_choice: bool,
}

/// A request that was passed on.
struct Asked {
    key: String,
    what: Dialog,
    /// Its dialog has been on the screen.
    shown: bool,
    /// Since when that is gone.
    gone_at: Option<i64>,
    /// Its number, as in "1 of 2".
    number: Option<u32>,
}

/// Which dialog it is, so which keys answer it.
enum Dialog {
    Trust,
    Tool(Option<Call>),
    Plan,
    Questions(Vec<Field>),
}

/// How one question is answered.
enum Field {
    Text,
    /// Its options, and whether several may be picked.
    Pick(Vec<String>, bool),
}

fn reply(reports: Vec<Report>) -> HookOutcome {
    HookOutcome {
        reports,
        response: HookResponse::Reply(HookReply::default()),
    }
}

/// Text for one of its one line fields: no key but printable ones.
fn field_text(text: &str) -> Vec<u8> {
    let line: Vec<&str> = text.split_whitespace().collect();
    let clean: String = line.join(" ").chars().filter(|c| !c.is_control()).collect();
    clean.into_bytes()
}

/// The digit that picks item `at` (from 0) of a list. Lists go up to 9.
fn digit(at: usize) -> Option<Vec<u8>> {
    let n = u32::try_from(at + 1).ok()?;
    let digit = char::from_digit(n, 10)?;
    Some(digit.to_string().into_bytes())
}

/// The keys that give `answers` to `fields`. `None` when one is missing.
fn answer_keys(fields: &[Field], answers: &[Vec<String>]) -> Option<Vec<Vec<u8>>> {
    let enter = || b"\r".to_vec();
    let mut keys = Vec::new();
    for (i, field) in fields.iter().enumerate() {
        let given = answers.get(i).filter(|a| a.iter().any(|t| !t.is_empty()))?;
        match field {
            Field::Text => keys.extend([field_text(given.first()?), enter()]),
            Field::Pick(options, multiple) => {
                let mut picked = Vec::new();
                let mut own = None;
                for answer in given {
                    match options.iter().position(|o| o == answer) {
                        Some(at) => picked.push(digit(at)?),
                        None => own = Some(field_text(answer)),
                    }
                }
                // After the options: "All of the above" when several can be
                // picked, an answer of your own, and "Done".
                let all = usize::from(*multiple && options.len() > 1);
                let own_at = options.len() + all;
                match (own, multiple) {
                    (None, false) => keys.push(picked.into_iter().next()?),
                    (None, true) => {
                        keys.extend(picked);
                        keys.push(digit(own_at + 1)?);
                    }
                    (Some(text), _) => {
                        keys.extend(picked);
                        keys.extend([digit(own_at)?, text, enter()]);
                    }
                }
            }
        }
    }
    // Several answers are reviewed before they are sent.
    if fields.len() > 1 {
        keys.push(enter());
    }
    Some(keys)
}

/// The questions of an `ask_user` call, and how each is answered.
fn questions(input: &Value) -> (Vec<Question>, Vec<Field>) {
    let option = |o: &Value| QuestionOption {
        label: str_at(o, "label").unwrap_or_default().to_owned(),
        description: str_at(o, "description").unwrap_or_default().to_owned(),
    };
    let one = |q: &Value| {
        let kind = str_at(q, "type").unwrap_or("choice");
        let options: Vec<QuestionOption> = match kind {
            "text" => Vec::new(),
            "yesno" => ["Yes", "No"]
                .map(|label| QuestionOption {
                    label: label.to_owned(),
                    description: String::new(),
                })
                .into(),
            _ => {
                let list = q.get("options").and_then(Value::as_array);
                list.into_iter().flatten().map(option).collect()
            }
        };
        let multiple =
            kind == "choice" && q.get("multiSelect").and_then(Value::as_bool) == Some(true);
        let field = if kind == "text" {
            Field::Text
        } else {
            Field::Pick(options.iter().map(|o| o.label.clone()).collect(), multiple)
        };
        let question = Question {
            question: str_at(q, "question").unwrap_or_default().to_owned(),
            header: str_at(q, "header").unwrap_or_default().to_owned(),
            options,
            multiple,
            custom: kind != "yesno",
        };
        (question, field)
    };
    let list = input.get("questions").and_then(Value::as_array);
    list.into_iter().flatten().map(one).unzip()
}

/// The last part of a path.
fn file_name(path: &str) -> &str {
    path.rsplit('/').next().unwrap_or(path)
}

/// The exit code it names in a command's output. It leaves out a 0.
fn exit_code(response: &Value) -> Option<i32> {
    let output = str_at(response, "llmContent")?;
    match output
        .lines()
        .rev()
        .find_map(|l| l.strip_prefix("Exit Code: "))
    {
        Some(code) => code.trim().parse().ok(),
        None => (!output.lines().any(|l| l.starts_with("Error: "))).then_some(0),
    }
}

impl GeminiDecoder {
    pub const fn new(cwd: String, typed: Option<String>) -> Self {
        Self {
            cwd,
            typed,
            typed_at: None,
            box_at: None,
            asked: None,
            next: VecDeque::new(),
            answering: false,
            trusted: false,
            calls: Vec::new(),
            plan: None,
            next_key: 1,
            status: None,
            hooked: false,
            refused: false,
            silent: None,
            passed: None,
            session_choice: false,
        }
    }

    const fn now(&mut self, status: LiveStatus) -> Report {
        self.status = Some(status);
        Report::Status(status)
    }

    /// The request that was passed on is answered.
    fn settle(&mut self, outcome: SettledOutcome) -> Option<Report> {
        let asked = self.asked.take()?;
        self.passed = asked.number;
        Some(Report::ApprovalSettled {
            key: asked.key,
            outcome,
        })
    }

    /// Nothing it asked is open any more.
    fn settle_all(&mut self) -> Vec<Report> {
        self.next.clear();
        self.answering = false;
        self.settle(SettledOutcome::Unknown).into_iter().collect()
    }

    fn ask(&mut self, what: Dialog, request: impl FnOnce(String) -> ApprovalRequest) -> Report {
        let key = format!("ask-{}", self.next_key);
        self.next_key += 1;
        self.asked = Some(Asked {
            key: key.clone(),
            what,
            shown: false,
            gone_at: None,
            number: None,
        });
        Report::ApprovalRequested(request(key))
    }

    /// Pass on the request whose turn it is.
    fn ask_next(&mut self) -> Option<Report> {
        if self.asked.is_some() || self.answering {
            return None;
        }
        let input = self.next.pop_front()?;
        Some(self.permission(input))
    }

    fn file(&self, input: &Value) -> Option<String> {
        str_at(input, "file_path")
            .or_else(|| str_at(input, "absolute_path"))
            .map(|p| relative_to(&self.cwd, p))
    }

    /// What a tool call means, for a card.
    fn doing(&self, tool: &str, input: &Value) -> String {
        let named = |verb: &str, what: Option<String>| match what {
            Some(what) if !what.is_empty() => format!("{verb} {}", one_line(&what, 160)),
            _ => verb.to_owned(),
        };
        let text = |key: &str| str_at(input, key).map(str::to_owned);
        match tool {
            "run_shell_command" => named("Running", text("command")),
            "write_file" | "replace" | "edit" => match self.file(input) {
                Some(path) if path.contains(ITS_FILES) => "Planning".to_owned(),
                path => named("Editing", path),
            },
            "read_file" => named("Reading", self.file(input)),
            "read_many_files" => "Reading files".to_owned(),
            "list_directory" => named(
                "Listing",
                str_at(input, "dir_path").map(|p| relative_to(&self.cwd, p)),
            ),
            "search_file_content" | "grep_search" | "glob" | "grep" => {
                named("Searching for", text("pattern"))
            }
            "web_fetch" => "Fetching a web page".to_owned(),
            "google_web_search" => named("Searching the web for", text("query")),
            "write_todos" => "Planning".to_owned(),
            other => format!("Using {other}"),
        }
    }

    /// The announced call that a request is about. It names none, so the
    /// first that fits.
    fn call_for(&self, details: &Value) -> Option<Call> {
        let same = |key: &str, of: &Value, with: &str| str_at(of, key) == str_at(details, with);
        let fits = |(tool, input): &&Call| match str_at(details, "type") {
            Some("exec") => tool == "run_shell_command" && same("command", input, "command"),
            Some("edit") => same("file_path", input, "filePath"),
            Some("info") => tool.starts_with("web_") || tool.starts_with("google_"),
            Some("mcp") => str_at(details, "toolName").is_some_and(|name| tool.ends_with(name)),
            Some("ask_user") => tool == "ask_user",
            Some("exit_plan_mode") => tool == "exit_plan_mode",
            _ => false,
        };
        self.calls.iter().find(fits).cloned()
    }

    fn permission(&mut self, raw: Value) -> Report {
        let details = raw.get("details").cloned().unwrap_or(Value::Null);
        let text = |key: &str| str_at(&details, key).unwrap_or_default().to_owned();
        let call = self.call_for(&details);
        let input = call.as_ref().map_or(Value::Null, |(_, i)| i.clone());
        let why = |key: &str| str_at(&input, key).map(|d| cut_text(d, 1000));
        let mut what = Dialog::Tool(call);
        let (summary, reason, detail, always) = match str_at(&details, "type") {
            Some("exec") => {
                let command = text("command");
                let roots = text("rootCommand");
                (
                    one_line(&command, 200),
                    why("description"),
                    ApprovalDetail::Command {
                        command,
                        cwd: Some(self.cwd.clone()),
                    },
                    Some(if roots.is_empty() {
                        "this command, in this session".to_owned()
                    } else {
                        format!("{roots} commands, in this session")
                    }),
                )
            }
            Some("edit") => {
                let path = relative_to(&self.cwd, &text("filePath"));
                (
                    path.clone(),
                    why("instruction"),
                    ApprovalDetail::FileEdit {
                        path,
                        diff: str_at(&details, "fileDiff").map(clean_diff),
                    },
                    Some("every file edit, in this session".to_owned()),
                )
            }
            Some("mcp") => {
                let (server, tool) = (text("serverName"), text("toolName"));
                (
                    format!("{tool} from {server}"),
                    None,
                    ApprovalDetail::McpTool {
                        server: server.clone(),
                        tool: tool.clone(),
                        input: input.clone(),
                    },
                    Some(format!("{tool} from {server}, in this session")),
                )
            }
            Some("info") => {
                let url = details.pointer("/urls/0").and_then(Value::as_str);
                let prompt = text("prompt");
                let url = url.map_or_else(|| one_line(&prompt, 400), str::to_owned);
                (
                    one_line(&url, 200),
                    Some(prompt).filter(|p| *p != url && !p.is_empty()),
                    ApprovalDetail::Fetch { url },
                    Some("every web page, in this session".to_owned()),
                )
            }
            Some("ask_user") if input.get("questions").is_some() => {
                let (questions, fields) = questions(&input);
                what = Dialog::Questions(fields);
                (
                    questions
                        .first()
                        .map(|q| one_line(&q.question, 200))
                        .unwrap_or_default(),
                    None,
                    ApprovalDetail::Question { questions },
                    None,
                )
            }
            Some("exit_plan_mode") => {
                what = Dialog::Plan;
                let file = str_at(&input, "plan_filename").unwrap_or_default();
                let plan = match &self.plan {
                    Some((name, text)) if name == file_name(file) => text.clone(),
                    _ => "Its terminal shows the plan.".to_owned(),
                };
                (
                    one_line(&plan, 200)
                        .trim_start_matches(['#', ' '])
                        .to_owned(),
                    None,
                    ApprovalDetail::Plan { plan },
                    Some("every file edit while it carries out the plan".to_owned()),
                )
            }
            kind => {
                let message = str_at(&raw, "message").unwrap_or("A tool needs permission");
                (
                    one_line(str_at(&details, "title").unwrap_or(message), 200),
                    None,
                    ApprovalDetail::Other {
                        tool: kind.unwrap_or("tool").to_owned(),
                        input: details.clone(),
                    },
                    None,
                )
            }
        };
        self.ask(what, |key| ApprovalRequest {
            key,
            summary,
            reason,
            detail,
            always,
            raw,
        })
    }

    fn trust(&mut self) -> Report {
        let path = self.cwd.clone();
        self.ask(Dialog::Trust, |key| ApprovalRequest {
            key,
            summary: "Trust the files in this folder".to_owned(),
            reason: Some(
                "Gemini CLI asks this once for a folder it hasn't worked in. Without a yes it \
                 still works, but can't report what it does: then answer it in its terminal."
                    .to_owned(),
            ),
            detail: ApprovalDetail::Trust { path },
            always: Some("every workspace of this project".to_owned()),
            raw: Value::Null,
        })
    }

    /// What a finished call did, for the journal.
    fn did(&self, (tool, input): &Call, response: &Value) -> Option<Report> {
        match tool.as_str() {
            "run_shell_command" => Some(Report::Event(AgentEvent::CommandRun {
                argv: vec![cut_text(str_at(input, "command")?, 4096)],
                exit_code: exit_code(response),
            })),
            "write_file" | "replace" | "edit" => {
                if response.get("error").is_some_and(|e| !e.is_null()) {
                    return None;
                }
                // Its plans are its own business.
                let path = self.file(input).filter(|p| !p.contains(ITS_FILES))?;
                let created = response.pointer("/returnDisplay/isNewFile");
                Some(Report::Event(AgentEvent::FileChanged {
                    path,
                    change: if created.and_then(Value::as_bool) == Some(true) {
                        FileChange::Added
                    } else {
                        FileChange::Modified
                    },
                    from_path: None,
                }))
            }
            _ => None,
        }
    }

    /// A call finished, so it was allowed if it asked.
    fn finished(&mut self, call: &Call, response: &Value) -> Vec<Report> {
        if let Some(at) = self.calls.iter().position(|c| c == call) {
            self.calls.remove(at);
        }
        let about_it = self.asked.as_ref().is_some_and(|a| match &a.what {
            Dialog::Tool(of) => of.as_ref().is_none_or(|of| of == call),
            Dialog::Questions(_) => call.0 == "ask_user",
            Dialog::Plan => call.0 == "exit_plan_mode",
            Dialog::Trust => false,
        });
        let mut out = Vec::new();
        if about_it {
            out.extend(self.settle(SettledOutcome::Approved));
        }
        let written = response
            .pointer("/returnDisplay/newContent")
            .and_then(Value::as_str);
        if let (Some(path), Some(text)) = (str_at(&call.1, "file_path"), written)
            && path.ends_with(".md")
        {
            self.plan = Some((file_name(path).to_owned(), text.to_owned()));
        }
        out.push(self.now(LiveStatus::Running));
        out.push(Report::Detail(String::new()));
        out.extend(self.did(call, response));
        out
    }

    /// A request answered in its terminal: its dialog is gone, or the next
    /// one is there.
    fn answered_there(&mut self, screen: &ScreenView, now_ms: i64) -> Option<Report> {
        let asked = self.asked.as_mut()?;
        let trust = matches!(asked.what, Dialog::Trust);
        let open = if trust {
            screen::asks_trust(screen)
        } else {
            screen::asks(screen)
        };
        if open {
            asked.shown = true;
            asked.gone_at = None;
            // The dialog of the request before it may still show.
            let number = screen::number(screen).filter(|n| Some(*n) > self.passed);
            if trust || number <= asked.number {
                return None;
            }
            // It only goes on to the next after a yes.
            return match asked.number.replace(number?) {
                Some(_) => self.settle(SettledOutcome::Approved),
                None => None,
            };
        }
        if !asked.shown || now_ms - *asked.gone_at.get_or_insert(now_ms) < GONE_MS {
            return None;
        }
        let outcome = if !trust && screen::cancelled(screen) {
            self.next.clear();
            self.refused = true;
            SettledOutcome::Denied
        } else if !trust && screen::works(screen) {
            SettledOutcome::Approved
        } else if trust || screen::at_prompt(screen) {
            SettledOutcome::Unknown
        } else {
            return None;
        };
        self.settle(outcome)
    }

    /// Its turn ended and no hook said how.
    fn ended(&mut self, screen: &ScreenView) -> Vec<Report> {
        self.silent = None;
        let refused = std::mem::take(&mut self.refused);
        let (reason, detail) = if let Some(problem) = screen::problem(screen) {
            (WaitReason::Error, problem)
        } else if refused {
            (WaitReason::TurnDone, "Stopped after your no".to_owned())
        } else if screen::cancelled(screen) {
            (WaitReason::TurnDone, "Interrupted".to_owned())
        } else {
            (
                WaitReason::TurnDone,
                screen::said(screen).unwrap_or_default(),
            )
        };
        self.calls.clear();
        vec![
            self.now(LiveStatus::Waiting(reason)),
            Report::Detail(detail),
        ]
    }

    /// Its status, as far as only the screen tells.
    fn status_on(&mut self, screen: &ScreenView, now_ms: i64) -> Vec<Report> {
        let asking = Some(LiveStatus::Waiting(WaitReason::Question));
        if screen::asks(screen) {
            if screen.quiet_ms < SETTLED_MS || self.status == asking {
                return Vec::new();
            }
            let question = screen::question(screen);
            return vec![
                self.now(LiveStatus::Waiting(WaitReason::Question)),
                Report::Detail(question.unwrap_or_else(|| "Asks something in its terminal".into())),
            ];
        }
        if let Some(at) = self.silent {
            return if now_ms - at >= ENDED_MS {
                self.ended(screen)
            } else {
                Vec::new()
            };
        }
        // Its spinner goes on for seconds, for the hooks that ran last.
        if self.refused && screen::cancelled(screen) {
            return self.ended(screen);
        }
        if screen::works(screen) {
            let on =
                self.status == asking || (!self.hooked && self.status != Some(LiveStatus::Running));
            return if on {
                vec![self.now(LiveStatus::Running)]
            } else {
                Vec::new()
            };
        }
        let waits = screen::at_prompt(screen) || screen::cancelled(screen);
        let just_typed = self.typed_at.is_some_and(|at| now_ms - at < TYPED_MS);
        let over = matches!(self.status, None | Some(LiveStatus::Running)) || self.status == asking;
        if over && waits && !just_typed && screen.quiet_ms >= SETTLED_MS {
            return self.ended(screen);
        }
        Vec::new()
    }
}

impl RunDecoder for GeminiDecoder {
    fn on_output(&mut self, _chunk: &[u8], _now_ms: i64) -> Vec<Report> {
        Vec::new()
    }

    fn on_hook(&mut self, call: &HookCall, now_ms: i64) -> HookOutcome {
        let Ok(input) = serde_json::from_slice::<Value>(&call.stdin) else {
            return reply(Vec::new());
        };
        self.hooked = true;
        let tool = || {
            (
                str_at(&input, "tool_name").unwrap_or_default().to_owned(),
                input.get("tool_input").cloned().unwrap_or(Value::Null),
            )
        };
        match call.hook.as_str() {
            "session_start" => reply(
                str_at(&input, "session_id")
                    .filter(|s| safe_word(s))
                    .map(|s| Report::SessionRef(s.to_owned()))
                    .into_iter()
                    .chain(usage::record(&input))
                    .collect(),
            ),
            "prompt" => {
                let mut r = self.settle_all();
                (self.refused, self.silent) = (false, None);
                self.calls.clear();
                r.push(self.now(LiveStatus::Running));
                r.push(Report::Detail(String::new()));
                if let Some(p) = str_at(&input, "prompt") {
                    r.push(Report::Event(AgentEvent::Message {
                        role: MessageRole::User,
                        text: cut_text(p, MESSAGE_BYTES),
                    }));
                }
                reply(r)
            }
            "stop" => {
                let text = str_at(&input, "prompt_response").unwrap_or_default();
                let mut r = self.settle_all();
                if text.is_empty() || text == NO_ANSWER {
                    self.silent = Some(now_ms);
                    return reply(r);
                }
                // Calls whose end got lost: it reports one only up to a size.
                let lost = std::mem::take(&mut self.calls);
                r.extend(lost.iter().filter_map(|c| self.did(c, &Value::Null)));
                r.push(Report::Event(AgentEvent::Message {
                    role: MessageRole::Agent,
                    text: cut_text(text, MESSAGE_BYTES),
                }));
                r.push(self.now(LiveStatus::Waiting(WaitReason::TurnDone)));
                r.push(Report::Detail(one_line(text, 200)));
                reply(r)
            }
            "pre_tool" => {
                let call = tool();
                self.passed = None;
                let mut r = vec![self.now(LiveStatus::Running)];
                // These ask you something, which says enough.
                if !matches!(call.0.as_str(), "ask_user" | "exit_plan_mode") {
                    r.push(Report::Detail(self.doing(&call.0, &call.1)));
                }
                self.calls.push(call);
                reply(r)
            }
            "post_tool" => {
                let response = input.get("tool_response").cloned().unwrap_or(Value::Null);
                reply(self.finished(&tool(), &response))
            }
            "notify" if str_at(&input, "notification_type") == Some("ToolPermission") => {
                self.next.push_back(input);
                reply(self.ask_next().into_iter().collect())
            }
            _ => reply(Vec::new()),
        }
    }

    fn on_tick(&mut self, _now_ms: i64) -> Vec<Report> {
        if std::mem::take(&mut self.answering) {
            return Vec::new();
        }
        self.ask_next().into_iter().collect()
    }

    fn on_screen(&mut self, screen: &ScreenView, now_ms: i64) -> Vec<Report> {
        let screen = &screen::current(screen);
        self.session_choice = screen.shows("for this session");
        if screen::asks_trust(screen) {
            if self.trusted {
                return Vec::new();
            }
            if self.asked.is_none() {
                return vec![self.trust()];
            }
        } else {
            self.trusted = false;
        }
        if screen::at_prompt(screen) && !screen::asks(screen) {
            self.box_at.get_or_insert(now_ms);
        } else {
            self.box_at = None;
        }
        let mut out: Vec<Report> = self.answered_there(screen, now_ms).into_iter().collect();
        if self.asked.is_some() || !self.next.is_empty() {
            return out;
        }
        if self.typed.is_some() {
            // At its start and after a no, only hooks can still make it spin.
            let idle = self.status.is_none() || self.refused || !screen::works(screen);
            let ready = idle && self.box_at.is_some_and(|at| now_ms - at >= READY_MS);
            if ready && let Some(text) = self.typed.take() {
                self.typed_at = Some(now_ms);
                (self.refused, self.silent) = (false, None);
                out.push(self.now(LiveStatus::Running));
                out.push(Report::Send(text));
                return out;
            }
            // It is about to go on, so a box that isn't ready is no news.
            if !screen::asks(screen) {
                return out;
            }
        }
        out.extend(self.status_on(screen, now_ms));
        out
    }

    fn hold_reply(&mut self, _key: &str, _decision: &Decision) -> HookReply {
        HookReply::default()
    }

    /// Its lists take a digit at once, and Esc refuses. A refusal ends its
    /// turn, so your message goes on with it once its box is back.
    fn input_reply(&mut self, key: &str, decision: &Decision) -> Vec<Vec<u8>> {
        let Some(asked) = self.asked.take_if(|a| a.key == key) else {
            return Vec::new();
        };
        self.answering = true;
        self.passed = asked.number;
        let keys = |text: &str| vec![text.as_bytes().to_vec()];
        let message = decision
            .message
            .as_deref()
            .filter(|m| !m.trim().is_empty())
            .map(str::to_owned);
        let no = |this: &mut Self| {
            this.next.clear();
            this.refused = true;
            this.typed = message.clone();
            keys("\x1b")
        };
        let yes = decision.verdict == Verdict::Approve;
        match (asked.what, yes) {
            (Dialog::Trust, _) => {
                self.trusted = true;
                keys(match (yes, decision.always) {
                    (true, false) => "1",
                    (true, true) => "2",
                    (false, _) => "3",
                })
            }
            (Dialog::Tool(_), true) if decision.always && self.session_choice => keys("2"),
            (Dialog::Tool(_), true) => keys("1"),
            (Dialog::Plan, true) => keys(if decision.always { "1" } else { "2" }),
            // It takes what to change right there, and plans on.
            (Dialog::Plan, false) if message.is_some() => {
                let text = field_text(message.as_deref().unwrap_or_default());
                vec![b"3".to_vec(), text, b"\r".to_vec()]
            }
            (Dialog::Questions(fields), true) => {
                answer_keys(&fields, &decision.answers).unwrap_or_else(|| no(self))
            }
            (Dialog::Tool(_) | Dialog::Plan | Dialog::Questions(_), false) => no(self),
        }
    }

    /// A space after a file or command name at the end closes the list of
    /// matches, which would take the Enter.
    fn message(&mut self, text: &str, screen: &ScreenView) -> Vec<Vec<u8>> {
        let text = text.trim_end();
        let word = text.split_whitespace().next_back().unwrap_or_default();
        let text = if word.starts_with(['@', '/']) {
            format!("{text} ")
        } else {
            text.to_owned()
        };
        let mut keys = type_message(&text, screen);
        if screen::takes_commands(screen) {
            keys.insert(0, b"i".to_vec());
        }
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
mod tests;
