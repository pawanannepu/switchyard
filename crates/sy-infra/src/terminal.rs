//! The terminal model (spec 0032): sy-core's `Terminals` port on `avt`,
//! asciinema's virtual terminal.
//!
//! `avt` keeps both screens, the scrollback and the cursors, and can write
//! that state as escape codes. Around it this module does three things:
//!
//! - It holds back an unfinished escape sequence or character at the end of a
//!   chunk until the rest arrives, and appends it to a redraw. A client that
//!   joins there continues as if it had been there all along.
//! - It remembers the modes `avt` has no use for but a client needs: mouse
//!   reporting, focus events, the keypad, the cursor's shape.
//! - It keeps the last frame of a full screen program as it leaves.

use avt::{Cell, Color, Row, ScreenKind, Terminal};
use sy_adapter_api::{PtySize, ScreenView};
use sy_core::terminal::{Frame, TerminalScreen, Terminals, last_words};

/// Lines kept above the screen of a program that doesn't draw full screen.
const SCROLLBACK: usize = 5000;
/// Longest unfinished sequence held back. A longer one is given up on.
const MAX_PARTIAL: usize = 1024 * 1024;

/// Terminals on `avt`.
#[derive(Debug, Default, Clone, Copy)]
pub struct VirtualTerminals;

impl Terminals for VirtualTerminals {
    fn open(&self, size: PtySize) -> Box<dyn TerminalScreen> {
        Box::new(VirtualScreen::new(size))
    }
}

/// Where the byte stream stands between two bytes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum At {
    /// Between characters and sequences: a safe place to cut.
    Ground,
    /// Inside a UTF-8 character, with this many bytes to come.
    Character(u8),
    /// After ESC.
    Escape,
    /// After ESC and an intermediate byte (`ESC (`).
    EscapeIntermediate,
    /// Inside `ESC [ …`.
    Csi,
    /// Inside a string (`ESC ]`, `ESC P`, …), which ends with BEL or ESC \.
    Text,
    /// After an ESC inside a string.
    TextEscape,
}

impl At {
    const fn ground(byte: u8) -> Self {
        match byte {
            0x1b => Self::Escape,
            0xc2..=0xdf => Self::Character(1),
            0xe0..=0xef => Self::Character(2),
            0xf0..=0xf4 => Self::Character(3),
            _ => Self::Ground,
        }
    }

    const fn after_escape(byte: u8) -> Self {
        match byte {
            b'[' => Self::Csi,
            b']' | b'P' | b'X' | b'^' | b'_' => Self::Text,
            0x1b | 0x00..=0x17 | 0x19 | 0x1c..=0x1f => Self::Escape,
            0x20..=0x2f => Self::EscapeIntermediate,
            _ => Self::Ground,
        }
    }

    const fn next(self, byte: u8) -> Self {
        match (self, byte) {
            (Self::Character(left), 0x80..=0xbf) if left > 1 => Self::Character(left - 1),
            (Self::Character(_), 0x80..=0xbf) => Self::Ground,
            (Self::Ground | Self::Character(_), _) => Self::ground(byte),
            // CAN and SUB cancel any sequence.
            (_, 0x18 | 0x1a) => Self::Ground,
            (Self::Text, 0x1b) => Self::TextEscape,
            (Self::Text, 0x07) => Self::Ground,
            (Self::Text, _) => Self::Text,
            (Self::TextEscape, b'\\') => Self::Ground,
            (_, 0x1b) => Self::Escape,
            (Self::TextEscape | Self::Escape, _) => Self::after_escape(byte),
            (Self::EscapeIntermediate, 0x30..=0x7e) => Self::Ground,
            (Self::EscapeIntermediate, _) => Self::EscapeIntermediate,
            (Self::Csi, 0x40..=0x7e) => Self::Ground,
            (Self::Csi, _) => Self::Csi,
        }
    }

    /// Where the sequence `byte` (at `i`) belongs to began: it began there,
    /// with the ESC that cut a string short, or where it was (`start`).
    const fn start(self, byte: u8, now: Self, start: usize, i: usize) -> usize {
        match (self, now) {
            (Self::Ground, _) => i,
            (Self::TextEscape, _) if byte != b'\\' => i - 1,
            (_, Self::Ground) => start,
            (_, Self::Escape) if byte == 0x1b => i,
            (Self::Character(_), Self::Character(_)) if byte >= 0xc2 => i,
            _ => start,
        }
    }
}

/// Modes a client's terminal needs that `avt` doesn't keep.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
struct Modes {
    /// Mouse reporting: 9, 1000, 1002 or 1003.
    mouse: Option<u16>,
    /// How positions are reported: 1006 or 1016.
    mouse_encoding: Option<u16>,
    /// Focus events.
    focus: bool,
    /// The application keypad.
    keypad: bool,
    /// The cursor's shape (`CSI n SP q`).
    cursor_style: Option<u16>,
    /// Inside a synchronized update: the frame isn't finished.
    updating: bool,
    /// Pasted text is marked as such. `avt` restores this one itself.
    paste: bool,
}

impl Modes {
    fn set(&mut self, mode: u16, on: bool) {
        match mode {
            9 | 1000 | 1002 | 1003 => self.mouse = on.then_some(mode),
            1006 | 1016 => self.mouse_encoding = on.then_some(mode),
            1004 => self.focus = on,
            66 => self.keypad = on,
            2026 => self.updating = on,
            2004 => self.paste = on,
            _ => {}
        }
    }

    fn restore(&self, out: &mut Vec<u8>) {
        let on = [
            self.mouse,
            self.mouse_encoding,
            self.focus.then_some(1004),
            self.keypad.then_some(66),
        ];
        for mode in on.into_iter().flatten() {
            out.extend_from_slice(format!("\x1b[?{mode}h").as_bytes());
        }
        if let Some(style) = self.cursor_style {
            out.extend_from_slice(format!("\x1b[{style} q").as_bytes());
        }
    }
}

/// A finished sequence this module cares about.
#[derive(Debug, PartialEq, Eq)]
enum Control {
    /// `CSI ? … h` or `l`.
    Private { modes: Vec<u16>, on: bool },
    /// `CSI n SP q`.
    CursorStyle(u16),
    /// `ESC =` and `ESC >`.
    Keypad(bool),
    /// `ESC c`.
    Reset,
}

impl Control {
    fn parse(sequence: &[u8]) -> Option<Self> {
        match sequence {
            b"\x1bc" => return Some(Self::Reset),
            b"\x1b=" => return Some(Self::Keypad(true)),
            b"\x1b>" => return Some(Self::Keypad(false)),
            _ => {}
        }
        let (last, body) = sequence.strip_prefix(b"\x1b[")?.split_last()?;
        let body = std::str::from_utf8(body).ok()?;
        match last {
            b'h' | b'l' => Some(Self::Private {
                modes: body
                    .strip_prefix('?')?
                    .split(';')
                    .filter_map(|m| m.parse().ok())
                    .collect(),
                on: *last == b'h',
            }),
            b'q' => Some(Self::CursorStyle(
                body.strip_suffix(' ')?.parse().unwrap_or(0),
            )),
            _ => None,
        }
    }

    /// It ends the full screen program's screen.
    fn leaves_full_screen(&self) -> bool {
        match self {
            Self::Private { modes, on: false } => {
                modes.iter().any(|m| matches!(m, 47 | 1047 | 1049))
            }
            Self::Reset => true,
            _ => false,
        }
    }
}

struct VirtualScreen {
    terminal: Terminal,
    size: PtySize,
    at: At,
    /// The unfinished sequence or character the last chunk ended in.
    partial: Vec<u8>,
    modes: Modes,
    /// The last frame of a full screen program that left.
    left: Option<Vec<u8>>,
}

const fn clamp(size: PtySize) -> PtySize {
    PtySize {
        cols: if size.cols == 0 { 1 } else { size.cols },
        rows: if size.rows == 0 { 1 } else { size.rows },
    }
}

impl VirtualScreen {
    fn new(size: PtySize) -> Self {
        let size = clamp(size);
        let (cols, rows) = (usize::from(size.cols), usize::from(size.rows));
        let terminal = match Terminal::with_scrollback(cols, rows, Some(SCROLLBACK)) {
            Ok(terminal) => terminal,
            // `clamp` leaves no zero, the only size refused.
            Err(_) => unreachable!("a clamped size is valid"),
        };
        Self {
            terminal,
            size,
            at: At::Ground,
            partial: Vec::new(),
            modes: Modes::default(),
            left: None,
        }
    }

    /// Whole characters and sequences only.
    fn draw(&mut self, bytes: &[u8]) {
        if !bytes.is_empty() {
            let text = String::from_utf8_lossy(bytes);
            self.terminal.feed(text.as_ref());
        }
    }

    fn apply(&mut self, control: &Control) {
        match control {
            Control::Private { modes, on } => {
                for mode in modes {
                    self.modes.set(*mode, *on);
                }
            }
            Control::CursorStyle(style) => self.modes.cursor_style = Some(*style),
            Control::Keypad(on) => self.modes.keypad = *on,
            Control::Reset => self.modes = Modes::default(),
        }
    }

    fn full_screen(&self) -> bool {
        self.terminal.active_screen_kind() == ScreenKind::Alternate
    }

    /// The visible rows of the active screen as a drawing, without the blank
    /// rows below it.
    fn visible(&self) -> Vec<u8> {
        let rows: Vec<&Row> = self.terminal.screen().visible_rows().collect();
        let mut out = Vec::new();
        draw_rows(&rows[..down_to(&rows, |r| !blank(r))], &mut out);
        out
    }
}

impl TerminalScreen for VirtualScreen {
    fn feed(&mut self, output: &[u8]) {
        let mut bytes = std::mem::take(&mut self.partial);
        let seen = bytes.len();
        bytes.extend_from_slice(output);
        // What `avt` has so far, and where the open sequence began.
        let (mut drawn, mut start) = (0, 0);
        for i in seen..bytes.len() {
            let (was, byte) = (self.at, bytes[i]);
            self.at = was.next(byte);
            start = was.start(byte, self.at, start, i);
            if was == At::Ground || self.at != At::Ground {
                continue;
            }
            let Some(control) = Control::parse(&bytes[start..=i]) else {
                continue;
            };
            if control.leaves_full_screen() {
                self.draw(&bytes[drawn..start]);
                drawn = start;
                if self.full_screen() {
                    self.left = Some(self.visible());
                }
            }
            self.apply(&control);
        }
        let end = if self.at == At::Ground {
            bytes.len()
        } else {
            start
        };
        if bytes.len() - end > MAX_PARTIAL {
            // Nothing sensible is this long: draw it as it is and start over.
            self.draw(&bytes[drawn..]);
            self.at = At::Ground;
            return;
        }
        self.draw(&bytes[drawn..end]);
        self.partial = bytes.split_off(end);
    }

    fn resize(&mut self, size: PtySize) {
        self.size = clamp(size);
        self.terminal
            .resize(usize::from(self.size.cols), usize::from(self.size.rows));
    }

    fn size(&self) -> PtySize {
        self.size
    }

    fn redraw(&self) -> Vec<u8> {
        let drawn = |rows: Vec<&Row>| {
            // What is above the screen only gets there when every row below
            // it is drawn, blank or not.
            let scrolled = rows.len() > usize::from(self.size.rows);
            let end = if scrolled {
                rows.len()
            } else {
                down_to(&rows, |r| !r.cells().iter().all(plain))
            };
            let mut out = Vec::new();
            draw_rows(&rows[..end], &mut out);
            String::from_utf8(out).unwrap_or_default()
        };
        let cursor = self.terminal.cursor();
        let waits_to_wrap = cursor.col >= usize::from(self.size.cols);
        let pending = self
            .terminal
            .screen()
            .row(cursor.row)
            .filter(|_| waits_to_wrap)
            .map(|row| last_cell(row, self.size.cols));
        let state = restate(
            &self.terminal.dump(),
            &drawn(self.terminal.primary_screen().all_rows().collect()),
            &drawn(self.terminal.screen().visible_rows().collect()),
            pending,
        );
        let mut out = Vec::with_capacity(state.len() + self.partial.len() + 64);
        self.modes.restore(&mut out);
        out.extend_from_slice(state.as_bytes());
        out.extend_from_slice(&self.partial);
        out
    }

    fn view(&self, quiet_ms: i64) -> ScreenView {
        let cursor = self.terminal.cursor();
        ScreenView {
            rows: self
                .terminal
                .screen()
                .visible_rows()
                .map(|r| r.text().trim_end().to_owned())
                .collect(),
            cursor: (cursor.row, cursor.col),
            full_screen: self.full_screen(),
            takes_paste: self.modes.paste,
            quiet_ms: if self.modes.updating || !self.partial.is_empty() {
                0
            } else {
                quiet_ms
            },
        }
    }

    fn last_frame(&self) -> Frame {
        let full_screen = self.full_screen();
        let mut data = match &self.left {
            Some(left) if !full_screen => {
                let mut data = left.clone();
                data.extend_from_slice(b"\x1b[0m\r\n\r\n");
                data
            }
            _ => Vec::new(),
        };
        if full_screen || self.left.is_some() {
            data.extend(self.visible());
        } else {
            data = self.redraw();
        }
        Frame {
            size: self.size,
            full_screen: full_screen || self.left.is_some(),
            data,
        }
    }

    fn last_line(&self) -> Option<String> {
        if self.full_screen() {
            return None;
        }
        let mut lines = vec![String::new()];
        for row in self.terminal.screen().visible_rows() {
            let line = lines.last_mut()?;
            line.push_str(&row.text());
            if !row.wraps_to_next() {
                lines.push(String::new());
            }
        }
        last_words(lines.iter().map(String::as_str))
    }
}

fn blank(row: &Row) -> bool {
    row.cells()
        .iter()
        .all(|c| c.char() == ' ' && c.pen().background().is_none() && !c.pen().is_inverse())
}

/// A cell nothing was ever drawn in, or one erased to that.
fn plain(cell: &Cell) -> bool {
    cell.char() == ' ' && cell.pen().is_default()
}

/// How many rows there are down to the last `kept` one.
fn down_to(rows: &[&Row], kept: impl Fn(&Row) -> bool) -> usize {
    rows.iter().rposition(|r| kept(r)).map_or(0, |i| i + 1)
}

/// Rows as text with colours, one line each; a wrapped row runs on.
fn draw_rows(rows: &[&Row], out: &mut Vec<u8>) {
    for (i, row) in rows.iter().enumerate() {
        let cells = row.cells();
        let used = if row.wraps_to_next() {
            cells.len()
        } else {
            cells.iter().rposition(|c| !plain(c)).map_or(0, |i| i + 1)
        };
        for run in cells[..used].chunk_by(|a, b| a.pen() == b.pen()) {
            let styled = !run[0].pen().is_default();
            if styled {
                out.extend_from_slice(sgr(&run[0]).as_bytes());
            }
            let text: String = run
                .iter()
                .filter(|c| c.width() > 0)
                .map(Cell::char)
                .collect();
            out.extend_from_slice(text.as_bytes());
            if styled {
                out.extend_from_slice(b"\x1b[0m");
            }
        }
        if i + 1 < rows.len() && !row.wraps_to_next() {
            out.extend_from_slice(b"\r\n");
        }
    }
}

/// The cell's style as one SGR sequence, from a clean slate.
fn sgr(cell: &Cell) -> String {
    let pen = cell.pen();
    let mut codes = vec!["0".to_owned()];
    let flags = [
        (pen.is_bold(), "1"),
        (pen.is_faint(), "2"),
        (pen.is_italic(), "3"),
        (pen.is_underline(), "4"),
        (pen.is_blink(), "5"),
        (pen.is_inverse(), "7"),
        (pen.is_strikethrough(), "9"),
    ];
    codes.extend(
        flags
            .iter()
            .filter(|(on, _)| *on)
            .map(|(_, code)| (*code).to_owned()),
    );
    let color = |color: Option<Color>, base: u8| match color? {
        Color::Indexed(c) if c < 8 => Some((base + c).to_string()),
        Color::Indexed(c) if c < 16 => Some((base + 52 + c).to_string()),
        Color::Indexed(c) => Some(format!("{};5;{c}", base + 8)),
        Color::RGB(c) => Some(format!("{};2;{};{};{}", base + 8, c.r, c.g, c.b)),
    };
    codes.extend(color(pen.foreground(), 30));
    codes.extend(color(pen.background(), 40));
    format!("\x1b[{}m", codes.join(";"))
}

/// The last character of a full row, where a terminal waits before it wraps:
/// the column it starts in (from 1), its style and the character.
fn last_cell(row: &Row, cols: u16) -> (u16, String) {
    let cells = row.cells();
    let wide = cells.last().is_some_and(|c| c.width() == 0);
    let back = usize::from(wide) + 1;
    let Some(cell) = cells.len().checked_sub(back).map(|i| &cells[i]) else {
        return (cols, String::new());
    };
    (
        cols.saturating_sub(u16::from(wide)).max(1),
        format!("{}{}", sgr(cell), cell.char()),
    )
}

/// One piece of `avt`'s dump.
#[derive(Debug, PartialEq, Eq)]
enum Piece<'a> {
    /// Text, line ends, styles and repeats: what a screen holds.
    Content,
    /// A cursor report ([`CURSOR_REPORT`]): its row and column.
    Cursor(u16, u16),
    /// Any other sequence.
    State(&'a str),
}

/// How a dump restores a cursor: a DECRSPS report only `avt` understands.
const CURSOR_REPORT: &str = "\u{90}1$t";

fn next_piece(dump: &str) -> (Piece<'_>, &str) {
    if let Some(report) = dump.strip_prefix(CURSOR_REPORT) {
        let (fields, rest) = report.split_once('\u{9c}').unwrap_or((report, ""));
        let mut numbers = fields.split(';').map(|f| f.parse::<u16>().unwrap_or(1));
        let (row, col) = (numbers.next().unwrap_or(1), numbers.next().unwrap_or(1));
        return (Piece::Cursor(row, col), rest);
    }
    let end = if let Some(body) = dump.strip_prefix("\x1b[") {
        2 + body
            .find(|c: char| ('@'..='~').contains(&c))
            .map_or(body.len(), |i| i + 1)
    } else if let Some(body) = dump.strip_prefix('\x1b') {
        // `ESC 7`, or `ESC ( 0`.
        1 + body
            .find(|c: char| ('0'..='~').contains(&c))
            .map_or(body.len(), |i| i + 1)
    } else {
        let end = dump.find(['\x1b', '\u{90}']).unwrap_or(dump.len());
        // Shift out is state, not text.
        return if dump[..end] == *"\x0e" {
            (Piece::State(&dump[..end]), &dump[end..])
        } else {
            (Piece::Content, &dump[end..])
        };
    };
    let (piece, rest) = dump.split_at(end);
    if piece.starts_with("\x1b[") && piece.ends_with(['m', 'b']) {
        (Piece::Content, rest)
    } else {
        (Piece::State(piece), rest)
    }
}

/// `avt`'s dump for any terminal: the state it restores, around our own
/// drawing of what its screens hold (`primary` with its scrollback, and
/// `active`). With `pending` the live cursor waits to wrap: drawing the row's
/// last character again puts a terminal in that state.
fn restate(dump: &str, primary: &str, active: &str, pending: Option<(u16, String)>) -> String {
    let live = dump.rfind(CURSOR_REPORT);
    let mut out = primary.to_owned();
    let mut rest = dump;
    while !rest.is_empty() {
        let at = dump.len() - rest.len();
        let past_live = live.is_none_or(|live| at > live);
        let (piece, after) = next_piece(rest);
        match piece {
            // After the live cursor only its style is left, and its modes.
            Piece::Content if past_live => out.push_str(&rest[..rest.len() - after.len()]),
            Piece::Content => {}
            Piece::Cursor(row, col) => match pending.as_ref().filter(|_| Some(at) == live) {
                Some((col, cell)) => out.push_str(&format!("\x1b[{row};{col}H{cell}")),
                None => out.push_str(&format!("\x1b[{row};{col}H")),
            },
            Piece::State(code) => {
                out.push_str(code);
                // It just switched to the full screen and went to its top.
                if code == "\x1b[1;1H" {
                    out.push_str(active);
                }
            }
        }
        rest = after;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const SIZE: PtySize = PtySize { cols: 24, rows: 6 };

    fn screen(bytes: &[u8]) -> VirtualScreen {
        let mut s = VirtualScreen::new(SIZE);
        s.feed(bytes);
        s
    }

    /// Everything a client can see, and what decides how it goes on.
    fn state(s: &VirtualScreen) -> (Vec<String>, String, Modes, bool) {
        let mut styled = Vec::new();
        let rows: Vec<&Row> = s.terminal.screen().visible_rows().collect();
        draw_rows(&rows, &mut styled);
        (
            s.terminal.primary_screen().text(),
            format!(
                "{} {:?}",
                String::from_utf8(styled).unwrap(),
                s.terminal.cursor()
            ),
            // An update under way is never handed on: a client that joins in
            // the middle of one shows it as it comes.
            Modes {
                updating: false,
                ..s.modes.clone()
            },
            s.full_screen(),
        )
    }

    #[test]
    fn the_last_line_should_be_the_last_thing_a_program_said() {
        let said = |bytes: &[u8]| screen(bytes).last_line();
        assert_eq!(said(b""), None);
        // Whole, though it wrapped, and not the line drawn under it.
        assert_eq!(
            said(b"loading\r\n\x1b[31merror: unknown option '--nope'\x1b[0m\r\n----\r\n")
                .as_deref(),
            Some("error: unknown option '--nope'")
        );
        // The bottom of a full screen program is no sentence, but what it
        // says after it left is.
        assert_eq!(said(b"$ agent\r\n\x1b[?1049h\x1b[2Jctrl+p commands"), None);
        assert_eq!(
            said(b"$ agent\r\n\x1b[?1049h\x1b[2Jctrl+p commands\x1b[?1049lNo such model\r\n")
                .as_deref(),
            Some("No such model")
        );
    }

    /// A line mode program, then a full screen one, with every kind of
    /// sequence: styles, links, titles, wide characters, modes, a scroll
    /// region, synchronized updates, and back.
    const SESSION: &str = concat!(
        "$ agent --run\r\n",
        "a long line that wraps past the right edge of it\r\n",
        "\x1b[1;38;2;10;200;30mgreen\x1b[0m \x1b[48;5;238mgrey\x1b[0m caf\u{e9} \u{6f22}\u{5b57}\r\n",
        "1\r\n2\r\n3\r\n4\r\n5\r\n\x1b[31mred stays",
        "\x1b]0;a title\x07\x1b[?1049h\x1b[?1000h\x1b[?1003h\x1b[?1006h\x1b[?2004h\x1b[?25l",
        "\x1b[?2026h\x1b[2J\x1b[H\x1b[100m panel \x1b[49m\x1b]8;;https://example.com\x1b\\link\x1b]8;;\x1b\\",
        "\x1b[6;20HX\x1b[2;4r\x1b[4;1H\nscrolled\x1b[r\x1b[3;5H\x1b[7minverse\x1b[27m\x1b[?2026l",
        "\x1b[5;1H\u{23fa} working\x1b[2 q",
        "\x1b[?1003l\x1b[?1049l\x1b[?25h\x1b[0m\r\nbye\r\n",
    );

    #[test]
    fn joining_at_any_byte_should_end_in_the_same_state() {
        let all = SESSION.as_bytes();
        let whole = state(&screen(all));
        for at in 0..=all.len() {
            let early = screen(&all[..at]);
            let mut late = screen(&early.redraw());
            assert_eq!(state(&late), state(&early), "right after joining at {at}");
            late.feed(&all[at..]);
            assert_eq!(state(&late), whole, "joined at {at}");
        }
    }

    #[test]
    fn chunks_of_any_size_should_draw_the_same() {
        let whole = state(&screen(SESSION.as_bytes()));
        for size in 1..40 {
            let mut s = VirtualScreen::new(SIZE);
            SESSION.as_bytes().chunks(size).for_each(|c| s.feed(c));
            assert_eq!(state(&s), whole, "chunks of {size}");
        }
    }

    #[test]
    fn a_redraw_should_use_only_codes_every_terminal_knows() {
        let full = SESSION.find("\x1b[?1003l").unwrap();
        let drawn = String::from_utf8(screen(&SESSION.as_bytes()[..full]).redraw()).unwrap();
        assert!(!drawn.contains('\u{90}') && !drawn.contains('\u{9c}'));
        for mode in [1003, 1006, 2004] {
            assert!(drawn.contains(&format!("\x1b[?{mode}h")), "{mode}");
        }
    }

    #[test]
    fn a_full_line_should_wrap_after_joining() {
        let line = "x".repeat(usize::from(SIZE.cols));
        let mut late = screen(&screen(line.as_bytes()).redraw());
        late.feed(b"next");
        assert_eq!(late.view(0).rows[..2], [line, "next".to_owned()]);
    }

    #[test]
    fn a_full_screen_programs_last_frame_should_survive_its_exit() {
        let s = screen(SESSION.as_bytes());
        let frame = s.last_frame();
        let text = String::from_utf8(frame.data.clone()).unwrap();
        assert!(frame.full_screen && frame.size == SIZE);
        assert!(text.contains("working") && text.contains("bye"), "{text}");
        let shown = screen(&frame.data).terminal.primary_screen().text();
        assert!(shown.iter().any(|l| l.contains("inverse")), "{shown:?}");
    }

    #[test]
    fn a_view_should_say_whether_pastes_are_marked() {
        let mut s = screen(b"\x1b[?2004h");
        assert!(s.view(0).takes_paste);
        assert!(screen(&s.redraw()).view(0).takes_paste);
        s.feed(b"\x1b[?2004l");
        assert!(!s.view(0).takes_paste);
    }

    #[test]
    fn an_unfinished_update_should_never_read_as_quiet() {
        let mut s = screen(b"\x1b[?2026hhalf");
        assert_eq!(s.view(5000).quiet_ms, 0);
        s.feed(b"\x1b[?2026l");
        assert_eq!(s.view(5000).quiet_ms, 5000);
        assert_eq!(s.view(0).rows[0], "half");
    }

    #[test]
    fn an_endless_sequence_should_not_grow_forever() {
        let mut s = VirtualScreen::new(SIZE);
        s.feed(b"\x1b]52;c;");
        for _ in 0..(MAX_PARTIAL / 65536 + 2) {
            s.feed(&vec![b'a'; 65536]);
        }
        assert!(s.partial.len() <= MAX_PARTIAL);
    }

    #[test]
    fn a_short_screen_should_not_bring_the_blank_rows_below_it() {
        let drawn = screen(b"ready\r\n$ ").redraw();
        assert!(drawn.starts_with(b"ready\r\n$"), "{drawn:?}");
        assert_eq!(drawn.iter().filter(|b| **b == b'\n').count(), 1);
    }

    #[test]
    fn history_should_come_back_above_the_screen() {
        let lines: String = (0..50).map(|i| format!("line {i}\r\n")).collect();
        let late = screen(&screen(lines.as_bytes()).redraw());
        let text = late.terminal.primary_screen().text();
        assert_eq!((text[0].as_str(), text[49].as_str()), ("line 0", "line 49"));
        assert_eq!(late.view(0).rows[0], "line 45");
    }
}
