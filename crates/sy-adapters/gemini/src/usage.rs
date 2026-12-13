//! The tokens in Gemini CLI's record of a session (spec 0023): one JSON line
//! per message, written again as the message grows. It records no cost.

use sy_adapter_api::serde_json::{self, Value};
use sy_adapter_api::{
    RecordReader, Report, SessionRecord, Tally, Tokens, UsageReport, str_at, utc_ms,
};

/// Adds up one session.
pub struct Chat {
    since_ms: i64,
    tally: Tally,
}

impl Chat {
    pub fn new(since_ms: i64) -> Self {
        Self {
            since_ms,
            tally: Tally::default(),
        }
    }
}

/// The record a hook's input names. Subagents have theirs in a folder beside
/// it, named after the session.
pub fn record(input: &Value) -> Option<Report> {
    let file = str_at(input, "transcript_path").filter(|f| !f.is_empty())?;
    let folder = str_at(input, "session_id")
        .filter(|s| crate::safe_word(s) && !s.contains(['/', '.']))
        .and_then(|session| Some(format!("{}/{session}", file.rsplit_once('/')?.0)));
    Some(Report::Record(SessionRecord {
        file: file.to_owned(),
        folder,
    }))
}

impl RecordReader for Chat {
    fn line(&mut self, line: &str) {
        if !line.contains("\"tokens\"") {
            return;
        }
        let Ok(message) = serde_json::from_str::<Value>(line) else {
            return;
        };
        let at = str_at(&message, "timestamp").and_then(utc_ms);
        let (Some(id), Some(tokens)) = (str_at(&message, "id"), message.get("tokens")) else {
            return;
        };
        if at.is_none_or(|at| at < self.since_ms) {
            return;
        }
        let count = |key: &str| tokens.get(key).and_then(Value::as_u64).unwrap_or(0);
        // Its input has the cached part in it.
        let cached = count("cached");
        self.tally.set(
            id,
            Tokens {
                input: count("input").saturating_sub(cached) + count("tool"),
                output: count("output") + count("thoughts"),
                cache_read: cached,
                cache_write: 0,
            },
        );
    }

    fn usage(&self) -> UsageReport {
        self.tally.total().into()
    }
}

#[cfg(test)]
mod tests {
    use sy_adapter_api::serde_json::json;

    use super::*;

    #[test]
    fn only_this_runs_answers_should_count_each_once() {
        let mut chat = Chat::new(utc_ms("2026-12-13T09:00:00Z").unwrap());
        let answer = |id: &str, at: &str, output: u64| {
            json!({ "id": id, "timestamp": at, "type": "gemini", "tokens":
                { "input": 1200, "output": output, "cached": 1000, "thoughts": 5, "tool": 0, "total": 1245 } })
            .to_string()
        };
        chat.line(r#"{"sessionId":"s","kind":"main"}"#);
        chat.line(&answer("old", "2026-12-13T08:59:59.999Z", 40));
        chat.line(&answer("a", "2026-12-13T09:00:01.000Z", 1));
        chat.line(&answer("a", "2026-12-13T09:00:01.000Z", 40));
        chat.line(&answer("b", "2026-12-13T09:00:02.000Z", 10));
        chat.line(r#"{"id":"c","tokens":"#);
        assert_eq!(
            chat.usage(),
            UsageReport {
                input_tokens: Some(400),
                output_tokens: Some(60),
                cache_read_tokens: Some(2000),
                cache_write_tokens: Some(0),
                ..UsageReport::default()
            }
        );
    }

    #[test]
    fn its_subagents_should_be_looked_for_beside_the_record() {
        let input = json!({ "transcript_path": "/h/chats/session-1.jsonl", "session_id": "ab-1" });
        assert_eq!(
            record(&input),
            Some(Report::Record(SessionRecord {
                file: "/h/chats/session-1.jsonl".into(),
                folder: Some("/h/chats/ab-1".into()),
            }))
        );
    }
}
