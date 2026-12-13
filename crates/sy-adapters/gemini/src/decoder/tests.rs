use sy_adapter_api::serde_json::json;

use super::*;

const TITLE: &str = " ▝▜▄     Gemini CLI v0.43.0";
const BOX: &str = " >   Type your message or @path/to/file";

fn decoder(typed: Option<&str>) -> GeminiDecoder {
    GeminiDecoder::new("/w/t".into(), typed.map(str::to_owned))
}

fn hook_at(d: &mut GeminiDecoder, name: &str, payload: Value, now_ms: i64) -> Vec<Report> {
    d.on_hook(
        &HookCall {
            hook: name.into(),
            args: vec![],
            stdin: payload.to_string().into_bytes(),
        },
        now_ms,
    )
    .reports
}

fn hook(d: &mut GeminiDecoder, name: &str, payload: Value) -> Vec<Report> {
    hook_at(d, name, payload, 0)
}

/// What the terminal shows, below the title.
fn screen(rows: &[&str]) -> ScreenView {
    ScreenView {
        rows: std::iter::once(&TITLE)
            .chain(rows)
            .map(|r| (*r).to_owned())
            .collect(),
        quiet_ms: 5000,
        ..ScreenView::default()
    }
}

fn dialog(title: &str) -> ScreenView {
    screen(&[
        " > Add notes",
        title,
        "│ Allow execution of [Shell]?                    │",
        "│                                                │",
        "│ ● 1. Allow once                                │",
        "│   2. Allow for this session                    │",
        "│   3. No, suggest changes (esc)                 │",
    ])
}

fn trust_question() -> ScreenView {
    screen(&[
        " │ Do you trust the files in this folder?       │",
        " │ of the CLI.                                  │",
        " │ ● 1. Trust folder (add-notes)                │",
        " │   2. Trust parent folder (repo)              │",
        " │   3. Don't trust                             │",
    ])
}

fn command(command: &str) -> Value {
    json!({ "tool_name": "run_shell_command",
        "tool_input": { "command": command, "description": "Check it" } })
}

fn asks_command(command: &str) -> Value {
    json!({ "notification_type": "ToolPermission", "message": "Tool requires execution",
        "details": { "type": "exec", "title": "Confirm", "command": command, "rootCommand": "npm" } })
}

fn asks_edit(path: &str) -> Value {
    json!({ "notification_type": "ToolPermission",
        "details": { "type": "edit", "fileName": "a.txt", "filePath": path,
            "fileDiff": "Index: a.txt\n=====\n--- a.txt\n+++ a.txt\n+one" } })
}

fn asked(reports: &[Report]) -> &ApprovalRequest {
    match reports {
        [Report::ApprovalRequested(r)] => r,
        other => panic!("no request: {other:?}"),
    }
}

fn keys(keys: Vec<Vec<u8>>) -> Vec<String> {
    keys.into_iter()
        .map(|k| String::from_utf8(k).unwrap())
        .collect()
}

fn settled(key: &str, outcome: SettledOutcome) -> Report {
    Report::ApprovalSettled {
        key: key.into(),
        outcome,
    }
}

const fn waits(reason: WaitReason) -> Report {
    Report::Status(LiveStatus::Waiting(reason))
}

#[test]
fn the_prompt_should_be_typed_once_its_box_is_there() {
    let mut d = decoder(Some("fix it"));
    assert_eq!(
        d.on_screen(&screen(&[" Waiting for authentication"]), 0),
        []
    );
    assert_eq!(d.on_screen(&screen(&[BOX]), 1000), [], "only just drawn");
    assert_eq!(
        d.on_screen(&screen(&[BOX]), 2000),
        [
            Report::Status(LiveStatus::Running),
            Report::Send("fix it".into())
        ]
    );
    assert_eq!(
        d.on_screen(&screen(&[BOX]), 3000),
        [],
        "not its end: the message was only just typed"
    );
}

#[test]
fn the_trust_question_should_be_a_request_and_hold_the_prompt_back() {
    for (decision, key) in [
        (Decision::approve(), "1"),
        (
            Decision {
                always: true,
                ..Decision::approve()
            },
            "2",
        ),
        (Decision::deny(None), "3"),
    ] {
        let mut d = decoder(Some("fix it"));
        let out = d.on_screen(&trust_question(), 0);
        let request = asked(&out);
        assert_eq!(
            request.detail,
            ApprovalDetail::Trust {
                path: "/w/t".into()
            }
        );
        let id = request.key.clone();
        assert_eq!(d.on_screen(&trust_question(), 500), [], "asked once");
        assert_eq!(keys(d.input_reply(&id, &decision)), [key]);
        assert_eq!(
            d.on_screen(&trust_question(), 1000),
            [],
            "until it restarts"
        );
        // It restarts below its question, which stays on the screen.
        let mut restarted = trust_question();
        restarted.rows.extend([
            " Gemini CLI is restarting to apply the trust changes...".into(),
            TITLE.into(),
            BOX.into(),
        ]);
        assert_eq!(d.on_screen(&restarted, 2000), []);
        assert_eq!(
            d.on_screen(&restarted, 3000)[1],
            Report::Send("fix it".into())
        );
    }
}

#[test]
fn requests_made_together_should_be_asked_one_at_a_time() {
    let mut d = decoder(None);
    hook(&mut d, "pre_tool", command("npm test"));
    hook(
        &mut d,
        "pre_tool",
        json!({ "tool_name": "write_file", "tool_input": { "file_path": "/w/t/a.txt", "content": "one" } }),
    );
    let out = hook(&mut d, "notify", asks_command("npm test"));
    let first = asked(&out);
    assert_eq!(
        (
            first.summary.as_str(),
            first.reason.as_deref(),
            first.always.as_deref()
        ),
        (
            "npm test",
            Some("Check it"),
            Some("npm commands, in this session")
        )
    );
    assert_eq!(hook(&mut d, "notify", asks_edit("/w/t/a.txt")), []);
    d.on_screen(&dialog("│ ? Shell npm test          1 of 2 │"), 0);
    assert_eq!(
        keys(d.input_reply(
            "ask-1",
            &Decision {
                always: true,
                ..Decision::approve()
            }
        )),
        ["2"]
    );
    assert_eq!(d.on_tick(0), [], "its key still has to arrive");
    let out = d.on_tick(250);
    assert_eq!(
        asked(&out).detail,
        ApprovalDetail::FileEdit {
            path: "a.txt".into(),
            diff: Some("--- a.txt\n+++ a.txt\n+one".into())
        }
    );
    // The first dialog still shows, then the second: neither is an answer.
    for title in [
        "│ ? Shell npm test     1 of 2 │",
        "│ ? WriteFile a.txt    2 of 2 │",
    ] {
        assert_eq!(d.on_screen(&dialog(title), 300), []);
    }
}

#[test]
fn an_answer_in_its_terminal_should_settle_the_request_it_was_for() {
    let mut d = decoder(None);
    hook(&mut d, "pre_tool", command("npm test"));
    hook(&mut d, "pre_tool", command("npm run lint"));
    hook(&mut d, "notify", asks_command("npm test"));
    hook(&mut d, "notify", asks_command("npm run lint"));
    d.on_screen(&dialog("│ ? Shell npm test      1 of 2 │"), 0);
    assert_eq!(
        d.on_screen(&dialog("│ ? Shell npm run lint  2 of 2 │"), 1000),
        [settled("ask-1", SettledOutcome::Approved)]
    );
    assert_eq!(asked(&d.on_tick(1000)).summary, "npm run lint");
    d.on_screen(&dialog("│ ? Shell npm run lint  2 of 2 │"), 1200);
    // Esc there cancels the turn.
    let over = screen(&[" > Add notes", " ℹ Request cancelled.", BOX]);
    assert_eq!(d.on_screen(&over, 2000), []);
    assert_eq!(
        d.on_screen(&over, 3000),
        [
            settled("ask-2", SettledOutcome::Denied),
            waits(WaitReason::TurnDone),
            Report::Detail("Stopped after your no".into())
        ]
    );
}

#[test]
fn a_call_that_ran_should_settle_only_its_own_request() {
    let mut d = decoder(None);
    hook(&mut d, "pre_tool", command("npm test"));
    hook(&mut d, "pre_tool", command("ls"));
    hook(&mut d, "notify", asks_command("npm test"));
    let done = |name: &str, output: &str| {
        let mut call = command(name);
        call["tool_response"] = json!({ "llmContent": output });
        call
    };
    let ran = |argv: &str, code: i32| {
        Report::Event(AgentEvent::CommandRun {
            argv: vec![argv.into()],
            exit_code: Some(code),
        })
    };
    assert_eq!(
        hook(&mut d, "post_tool", done("ls", "Output: a.txt")),
        [
            Report::Status(LiveStatus::Running),
            Report::Detail(String::new()),
            ran("ls", 0)
        ]
    );
    assert_eq!(
        hook(
            &mut d,
            "post_tool",
            done("npm test", "Output: no\nExit Code: 254")
        ),
        [
            settled("ask-1", SettledOutcome::Approved),
            Report::Status(LiveStatus::Running),
            Report::Detail(String::new()),
            ran("npm test", 254)
        ]
    );
}

#[test]
fn a_no_should_end_the_turn_and_go_on_with_your_message() {
    let mut d = decoder(None);
    hook(&mut d, "pre_tool", command("npm test"));
    hook(&mut d, "pre_tool", command("ls"));
    hook(&mut d, "notify", asks_command("npm test"));
    hook(&mut d, "notify", asks_command("ls"));
    let no = Decision::deny(Some("use pnpm".into()));
    assert_eq!(keys(d.input_reply("ask-1", &no)), ["\x1b"]);
    d.on_tick(0);
    assert_eq!(d.on_tick(250), [], "it drops the requests after it");
    let over = screen(&[" > Add notes", " ℹ Request cancelled.", BOX]);
    d.on_screen(&over, 1000);
    assert_eq!(
        d.on_screen(&over, 2000),
        [
            Report::Status(LiveStatus::Running),
            Report::Send("use pnpm".into())
        ]
    );
}

#[test]
fn a_turn_without_an_answer_should_end_as_the_screen_says() {
    let error = r#"✕ [API Error: {"error":{"code":401,"message":"API key expired. Please"#;
    let rest = r#"renew the API key.","status":"UNAUTHENTICATED"}}]"#;
    for (rows, reason, detail) in [
        (
            vec![" > Hi", error, rest, "ℹ This request failed."],
            WaitReason::Error,
            "401 API key expired. Please renew the API key.",
        ),
        (
            vec![" > Hi", "ℹ Request cancelled."],
            WaitReason::TurnDone,
            "Interrupted",
        ),
        // An error of the turn before it is old news.
        (
            vec![" > Hi", error, rest, " > Again", "✦ All done."],
            WaitReason::TurnDone,
            "All done.",
        ),
    ] {
        let mut d = decoder(None);
        hook(&mut d, "prompt", json!({ "prompt": "Hi" }));
        assert_eq!(
            hook_at(
                &mut d,
                "stop",
                json!({ "prompt_response": NO_ANSWER }),
                5000
            ),
            []
        );
        let mut rows = rows.clone();
        rows.extend([" ⠼ Executing Hook: switchyard", BOX]);
        assert_eq!(d.on_screen(&screen(&rows), 5100), []);
        assert_eq!(
            d.on_screen(&screen(&rows), 5700),
            [waits(reason), Report::Detail(detail.into())]
        );
    }
}

#[test]
fn without_its_hooks_the_screen_should_tell_its_status() {
    let mut d = decoder(None);
    let works = screen(&[" > Hi", " ⠏ Thinking... (esc to cancel, 12s)", BOX]);
    assert_eq!(
        d.on_screen(&works, 0),
        [Report::Status(LiveStatus::Running)]
    );
    let asks = dialog("│ ? Shell npm test │");
    assert_eq!(
        d.on_screen(&asks, 1000),
        [
            waits(WaitReason::Question),
            Report::Detail("Allow execution of [Shell]?".into())
        ]
    );
    assert_eq!(d.on_screen(&asks, 2000), [], "said once");
    assert_eq!(
        d.on_screen(&works, 3000),
        [Report::Status(LiveStatus::Running)]
    );
    assert_eq!(
        d.on_screen(&screen(&[" > Hi", "✦ All done.", BOX]), 4000),
        [
            waits(WaitReason::TurnDone),
            Report::Detail("All done.".into())
        ]
    );
}

fn asks_questions(d: &mut GeminiDecoder, questions: Value) -> Vec<Report> {
    let call = json!({ "tool_name": "ask_user", "tool_input": { "questions": questions } });
    hook(d, "pre_tool", call);
    let asks = json!({ "notification_type": "ToolPermission", "details": { "type": "ask_user", "title": "Ask User" } });
    hook(d, "notify", asks)
}

#[test]
fn answers_should_press_the_keys_of_its_question_form() {
    let pick = json!({ "question": "Store?", "header": "S", "type": "choice",
        "options": [{ "label": "A", "description": "a" }, { "label": "B", "description": "b" }] });
    let mut several = pick.clone();
    several["multiSelect"] = json!(true);
    let text = json!({ "question": "Name?", "header": "N", "type": "text" });
    let yes_no = json!({ "question": "Go?", "header": "G", "type": "yesno" });
    for (questions, answers, pressed) in [
        (json!([pick]), vec![vec!["B"]], vec!["2"]),
        (
            json!([pick]),
            vec![vec!["my\nown"]],
            vec!["3", "my own", "\r"],
        ),
        (json!([several]), vec![vec!["A", "B"]], vec!["1", "2", "5"]),
        (
            json!([several]),
            vec![vec!["B", "mine"]],
            vec!["2", "4", "mine", "\r"],
        ),
        (json!([yes_no]), vec![vec!["No"]], vec!["2"]),
        (
            json!([pick, text]),
            vec![vec!["A"], vec!["Desk"]],
            vec!["1", "Desk", "\r", "\r"],
        ),
        // It can't be sent with an answer missing.
        (json!([pick, text]), vec![vec!["A"], vec![]], vec!["\x1b"]),
    ] {
        let mut d = decoder(None);
        let out = asks_questions(&mut d, questions);
        assert!(matches!(
            asked(&out).detail,
            ApprovalDetail::Question { .. }
        ));
        let answers = answers
            .iter()
            .map(|a| a.iter().map(|t| (*t).to_owned()).collect())
            .collect();
        let decision = Decision {
            answers,
            ..Decision::approve()
        };
        assert_eq!(keys(d.input_reply("ask-1", &decision)), pressed);
    }
}

#[test]
fn a_plan_should_show_its_text_and_take_what_to_change() {
    let always = Decision {
        always: true,
        ..Decision::approve()
    };
    for (decision, pressed) in [
        (Decision::approve(), vec!["2"]),
        (always, vec!["1"]),
        (Decision::deny(None), vec!["\x1b"]),
        (
            Decision::deny(Some("Fewer steps".into())),
            vec!["3", "Fewer steps", "\r"],
        ),
    ] {
        let mut d = decoder(None);
        let path = "/home/.gemini/tmp/t/plans/notes.md";
        let write = json!({ "tool_name": "write_file", "tool_input": { "file_path": path, "content": "x" },
            "tool_response": { "llmContent": "ok", "returnDisplay": { "newContent": "# Notes\n1. Do it", "isNewFile": true } } });
        assert_eq!(
            hook(&mut d, "post_tool", write).len(),
            2,
            "not a change to the project"
        );
        let exit =
            json!({ "tool_name": "exit_plan_mode", "tool_input": { "plan_filename": "notes.md" } });
        hook(&mut d, "pre_tool", exit);
        let out = hook(
            &mut d,
            "notify",
            json!({ "notification_type": "ToolPermission", "details": { "type": "exit_plan_mode" } }),
        );
        let request = asked(&out);
        assert_eq!(request.summary, "Notes");
        assert_eq!(
            request.detail,
            ApprovalDetail::Plan {
                plan: "# Notes\n1. Do it".into()
            }
        );
        assert_eq!(keys(d.input_reply("ask-1", &decision)), pressed);
    }
}

#[test]
fn a_finished_turn_should_say_so_and_journal_calls_whose_end_got_lost() {
    let mut d = decoder(None);
    hook(&mut d, "pre_tool", command("npm test"));
    assert_eq!(
        hook(&mut d, "stop", json!({ "prompt_response": "Done." })),
        [
            Report::Event(AgentEvent::CommandRun {
                argv: vec!["npm test".into()],
                exit_code: None
            }),
            Report::Event(AgentEvent::Message {
                role: MessageRole::Agent,
                text: "Done.".into()
            }),
            waits(WaitReason::TurnDone),
            Report::Detail("Done.".into())
        ]
    );
}

#[test]
fn a_message_that_ends_on_a_file_should_not_pick_from_its_matches() {
    let mut d = decoder(None);
    let mut typed = |text: &str, row: &str| keys(d.message(text, &screen(&[row])));
    assert_eq!(typed("see @a.ts", BOX), ["see @a.ts ", "\r"]);
    assert_eq!(typed("see a.ts", BOX), ["see a.ts", "\r"]);
    assert_eq!(
        typed("hi", " > Press 'i' for INSERT mode."),
        ["i", "hi", "\r"]
    );
}
