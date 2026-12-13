//! What Gemini CLI's screen says where its hooks say nothing: the trust
//! question at its start (its hooks only run in a folder it trusts), how a
//! turn ended that failed or was cut short, and a request answered in the
//! terminal. The wording is that of version 0.43.

use sy_adapter_api::serde_json::Value;
use sy_adapter_api::{ScreenView, one_line};

/// The input box says one of these while it is empty.
const EMPTY_BOX: [&str; 3] = [
    "Type your message",
    "Press 'i' for INSERT mode",
    "Press 'Esc' for NORMAL mode",
];
/// How it answers an Esc.
const CANCELLED: &str = "Request cancelled.";

/// The title it begins with.
const TITLE: &str = "Gemini CLI v";

/// The screen without what is left of an earlier start: it restarts itself
/// once you trust the folder, below the trust question.
pub fn current(screen: &ScreenView) -> ScreenView {
    let from = screen
        .rows
        .iter()
        .rposition(|r| r.contains(TITLE))
        .unwrap_or(0);
    ScreenView {
        rows: screen.rows[from..].to_vec(),
        ..screen.clone()
    }
}

/// It asks whether you trust the folder it runs in.
pub fn asks_trust(screen: &ScreenView) -> bool {
    screen.shows("Do you trust the files in this folder?")
}

/// Its input box is there, empty.
pub fn at_prompt(screen: &ScreenView) -> bool {
    EMPTY_BOX.iter().any(|text| screen.shows(text))
}

/// Its input box has vim keys and takes them as commands now.
pub fn takes_commands(screen: &ScreenView) -> bool {
    screen.shows("Press 'i' for INSERT mode")
}

/// A turn runs: "⠏ Thinking... (esc to cancel, 12s)". The end is cut off
/// where the row is too long for it.
pub fn works(screen: &ScreenView) -> bool {
    let spins = |r: &String| {
        r.trim_start()
            .starts_with(|c: char| ('\u{2801}'..='\u{28ff}').contains(&c))
    };
    screen.shows("(esc to cancel") || screen.rows.iter().any(spins)
}

/// A row without the box it is drawn in.
fn inside(row: &str) -> &str {
    row.trim_matches(|c: char| c == '│' || c.is_whitespace())
}

/// A question is open: a list with a choice picked ("● 1. Allow once"), a
/// text field, or the review of several answers.
pub fn asks(screen: &ScreenView) -> bool {
    screen.rows.iter().any(|row| {
        let row = inside(row);
        row.strip_prefix("● ")
            .is_some_and(|r| r.starts_with(|c: char| c.is_ascii_digit()))
            || row.starts_with("Enter to submit")
            || row.starts_with("Review your answers")
    })
}

/// The rows that begin with one of a list's choices ("2. Allow once").
fn choice(row: &str) -> bool {
    let row = inside(row);
    let row = row.strip_prefix("● ").unwrap_or(row);
    row.split_once(". ")
        .is_some_and(|(n, _)| !n.is_empty() && n.chars().all(|c| c.is_ascii_digit()))
}

/// What the open question asks: the row above its choices.
pub fn question(screen: &ScreenView) -> Option<String> {
    let picked = |r: &String| inside(r).starts_with("● ") && choice(r);
    let mut at = screen.rows.iter().rposition(picked)?;
    while at > 0 && choice(&screen.rows[at - 1]) {
        at -= 1;
    }
    let above = screen.rows[..at].iter().rev().map(|r| inside(r));
    let row = above
        .filter(|r| !r.is_empty())
        .find(|r| r.chars().any(char::is_alphabetic))?;
    Some(one_line(row, 200))
}

/// Which of the requests it has lined up is open: the 1 of "1 of 2".
pub fn number(screen: &ScreenView) -> Option<u32> {
    let title = screen
        .rows
        .iter()
        .rev()
        .map(|r| inside(r))
        .find(|r| r.starts_with("? "))?;
    let mut words = title.split_whitespace().rev();
    let _total: u32 = words.next()?.parse().ok()?;
    words.next().filter(|w| *w == "of")?;
    words.next()?.parse().ok()
}

/// The rows below your last message. Those are drawn as ` > text`, like the
/// input box below them all.
fn since_message(screen: &ScreenView) -> &[String] {
    let typed = |row: &String| row.trim_start().starts_with("> ");
    let mut boxes = (0..screen.rows.len())
        .rev()
        .filter(|at| typed(&screen.rows[*at]));
    let input = boxes.next().unwrap_or(screen.rows.len());
    let from = boxes.next().map_or(0, |at| at + 1);
    &screen.rows[from..input]
}

/// You (or a no) cut its last turn short.
pub fn cancelled(screen: &ScreenView) -> bool {
    since_message(screen).iter().any(|r| r.contains(CANCELLED))
}

/// The error its last turn ended on ("✕ [API Error: …]"), over as many rows
/// as it takes.
pub fn problem(screen: &ScreenView) -> Option<String> {
    let rows = since_message(screen);
    let at = rows
        .iter()
        .rposition(|r| r.trim_start().starts_with("✕ "))?;
    let more = rows[at + 1..].iter().map(|r| r.trim()).take_while(|r| {
        !r.is_empty() && !r.starts_with(['ℹ', '✦', '✓', '✕', '⚠', '─', '╭', '│', '>', '?'])
    });
    let first = rows[at].trim().trim_start_matches('✕').trim();
    let text = std::iter::once(first)
        .chain(more)
        .collect::<Vec<_>>()
        .join(" ");
    let error = text
        .strip_prefix("[API Error:")
        .map_or(text.as_str(), |e| e.trim().trim_end_matches(']'));
    // Often the service's own answer, as JSON.
    let answer: Option<Value> = sy_adapter_api::serde_json::from_str(error).ok();
    let said = answer.as_ref().and_then(|a| {
        let message = a.pointer("/error/message")?.as_str()?;
        Some(match a.pointer("/error/code").and_then(Value::as_u64) {
            Some(code) => format!("{code} {message}"),
            None => message.to_owned(),
        })
    });
    Some(one_line(said.as_deref().unwrap_or(error), 300)).filter(|e| !e.is_empty())
}

/// The first line of its last answer ("✦ All done.").
pub fn said(screen: &ScreenView) -> Option<String> {
    let row = since_message(screen)
        .iter()
        .rev()
        .find_map(|r| r.trim_start().strip_prefix("✦ "))?;
    Some(one_line(row, 200))
}
