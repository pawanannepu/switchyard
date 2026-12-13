//! Small text helpers every adapter needs.

use serde_json::Value;

use crate::ScreenView;

/// `text` cut to at most `max` bytes on a character boundary, with `…` when cut.
pub fn cut_text(text: &str, max: usize) -> String {
    if text.len() <= max {
        return text.to_owned();
    }
    let mut end = max;
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    format!("{}…", &text[..end])
}

/// The first line of `text` that isn't blank, trimmed and cut to `max`
/// characters: what fits on a card.
pub fn one_line(text: &str, max: usize) -> String {
    let line = text
        .lines()
        .map(str::trim)
        .find(|l| !l.is_empty())
        .unwrap_or_default();
    if line.chars().count() <= max {
        return line.to_owned();
    }
    let mut out: String = line.chars().take(max.saturating_sub(1)).collect();
    out.push('…');
    out
}

/// Types a message into an agent's prompt box: the text, then Enter on its
/// own. It goes in as a paste when the program knows those, or when it has
/// several lines, so that a line end doesn't send it early. Whoever wrote the
/// text, it can't press any other key: control characters are left out.
pub fn type_message(text: &str, screen: &ScreenView) -> Vec<Vec<u8>> {
    let clean: String = text
        .replace("\r\n", "\n")
        .replace('\r', "\n")
        .chars()
        .filter(|c| !c.is_control() || matches!(c, '\n' | '\t'))
        .collect();
    let typed = if screen.takes_paste || clean.contains('\n') {
        format!("\x1b[200~{clean}\x1b[201~")
    } else {
        clean
    };
    vec![typed.into_bytes(), b"\r".to_vec()]
}

/// The text at `key` of a JSON object.
pub fn str_at<'a>(value: &'a Value, key: &str) -> Option<&'a str> {
    value.get(key).and_then(Value::as_str)
}

/// `path` relative to the folder `base` when it is inside it.
pub fn relative_to(base: &str, path: &str) -> String {
    let base = base.trim_end_matches('/');
    if path == base {
        return ".".to_owned();
    }
    path.strip_prefix(base)
        .and_then(|rest| rest.strip_prefix('/'))
        .unwrap_or(path)
        .to_owned()
}

/// A diff without its `Index:` header, which repeats the path.
pub fn clean_diff(diff: &str) -> String {
    diff.lines()
        .filter(|l| !l.starts_with("Index: ") && !l.starts_with("====="))
        .collect::<Vec<_>>()
        .join("\n")
}

/// A replacement as diff lines: every old line removed, every new one added.
pub fn replacement_diff(old: &str, new: &str) -> String {
    let removed = old.lines().map(|l| format!("-{l}"));
    let added = new.lines().map(|l| format!("+{l}"));
    removed.chain(added).collect::<Vec<_>>().join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_message_should_be_pasted_then_sent_and_press_no_other_key() {
        let plain = ScreenView::default();
        let pastes = ScreenView {
            takes_paste: true,
            ..ScreenView::default()
        };
        let keys = |text: &str, screen: &ScreenView| {
            type_message(text, screen)
                .into_iter()
                .map(|k| String::from_utf8(k).unwrap())
                .collect::<Vec<_>>()
        };
        assert_eq!(keys("hi", &plain), ["hi", "\r"]);
        assert_eq!(keys("hi", &pastes), ["\x1b[200~hi\x1b[201~", "\r"]);
        assert_eq!(keys("a\r\nb", &plain), ["\x1b[200~a\nb\x1b[201~", "\r"]);
        // It can't end the paste early and answer a question, or press Ctrl C.
        assert_eq!(
            keys("a\x1b[201~\x03\u{9b}1Ay", &pastes),
            ["\x1b[200~a[201~1Ay\x1b[201~", "\r"]
        );
    }

    #[test]
    fn one_line_should_skip_blank_lines_and_cut_by_characters() {
        assert_eq!(
            [
                one_line("\n\n  done \nmore", 20),
                one_line("éééééé", 4),
                one_line("", 4)
            ],
            ["done".to_owned(), "ééé…".to_owned(), String::new()]
        );
    }

    #[test]
    fn cut_text_should_never_split_a_character() {
        assert_eq!(cut_text("aé", 2), "a…");
    }

    #[test]
    fn only_paths_inside_the_folder_should_become_relative() {
        assert_eq!(
            ["/w/t/a.rs", "/w/tt/a.rs", "/w/t", "a.rs"].map(|p| relative_to("/w/t/", p)),
            ["a.rs", "/w/tt/a.rs", ".", "a.rs"]
        );
    }
}
