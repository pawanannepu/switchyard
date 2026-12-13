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

/// Unix ms of a time as agents write it: `2026-12-12T00:09:29.598Z`, always UTC.
pub fn utc_ms(text: &str) -> Option<i64> {
    let (date, time) = text.strip_suffix('Z')?.split_once('T')?;
    let mut date = date.splitn(3, '-').map(str::parse::<i64>);
    let (year, month, day) = (date.next()?.ok()?, date.next()?.ok()?, date.next()?.ok()?);
    let (time, fraction) = time.split_once('.').unwrap_or((time, "0"));
    let mut time = time.splitn(3, ':').map(str::parse::<i64>);
    let (h, m, s) = (time.next()?.ok()?, time.next()?.ok()?, time.next()?.ok()?);
    if !(1..=12).contains(&month) || !(1..=31).contains(&day) || !(1970..=9999).contains(&year) {
        return None;
    }
    let ms: i64 = format!("{fraction:0<3}").get(..3)?.parse().ok()?;
    // Days since 1970, with years that begin in March (Howard Hinnant).
    let y = if month > 2 { year } else { year - 1 };
    let year_of_era = y % 400;
    let day_of_year = (153 * ((month + 9) % 12) + 2) / 5 + day - 1;
    let day_of_era = year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year;
    let days = y / 400 * 146_097 + day_of_era - 719_468;
    Some((((days * 24 + h) * 60 + m) * 60 + s) * 1000 + ms)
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
    fn utc_ms_should_read_agents_times() {
        assert_eq!(
            [
                "1970-01-01T00:00:00Z",
                "2026-12-12T00:09:29.598Z",
                "2028-02-29T23:59:59.5Z",
                "2026-12-12 00:09",
                "2026-13-12T00:09:29Z",
            ]
            .map(utc_ms),
            [
                Some(0),
                Some(1_797_034_169_598),
                Some(1_835_481_599_500),
                None,
                None
            ]
        );
    }

    #[test]
    fn only_paths_inside_the_folder_should_become_relative() {
        assert_eq!(
            ["/w/t/a.rs", "/w/tt/a.rs", "/w/t", "a.rs"].map(|p| relative_to("/w/t/", p)),
            ["a.rs", "/w/tt/a.rs", ".", "a.rs"]
        );
    }
}
