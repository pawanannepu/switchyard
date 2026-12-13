//! The terminal model port (spec 0032): what a run's output drew.
//!
//! The run hub feeds every byte of a run's output to one [`TerminalScreen`],
//! in order. It answers three things the raw bytes can't: how to draw the
//! terminal for someone who opens it now, what it shows as text (for agents
//! that report no other way), and what it showed last. `sy-infra` has the real
//! one; [`PlainTerminals`] keeps the raw bytes, for tests and as a fallback.

use sy_adapter_api::{PtySize, ScreenView};

/// What a terminal shows, to keep after its run ended.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Frame {
    /// The terminal's size.
    pub size: PtySize,
    /// A full screen program drew it.
    pub full_screen: bool,
    /// Bytes that draw it on an empty terminal of that size.
    pub data: Vec<u8>,
}

/// One run's terminal.
pub trait TerminalScreen: Send {
    /// Draw more of the run's output.
    fn feed(&mut self, output: &[u8]);

    /// The terminal changed size.
    fn resize(&mut self, size: PtySize);

    /// Its size now.
    fn size(&self) -> PtySize;

    /// Bytes that bring an empty terminal of [`TerminalScreen::size`] to this
    /// exact state, scrollback included, so the output that follows continues
    /// it, even from inside an escape sequence.
    fn redraw(&self) -> Vec<u8>;

    /// What it shows as text. `quiet_ms` is how long no output came; a frame
    /// that is only half drawn reads as 0.
    fn view(&self, quiet_ms: i64) -> ScreenView;

    /// What is worth keeping once the run ended: the last full screen frame
    /// when a full screen program drew one, with what it printed after it.
    fn last_frame(&self) -> Frame;

    /// The last line it printed that says something, whole even where it
    /// wrapped. `None` while a full screen program draws: its last line is
    /// only the bottom of its screen.
    fn last_line(&self) -> Option<String> {
        let view = self.view(0);
        if view.full_screen {
            return None;
        }
        last_words(view.rows.iter().map(String::as_str))
    }
}

/// The last of `lines` with a letter or a digit in it, trimmed.
pub fn last_words<'a>(lines: impl DoubleEndedIterator<Item = &'a str>) -> Option<String> {
    lines
        .rev()
        .map(str::trim)
        .find(|line| line.chars().any(char::is_alphanumeric))
        .map(str::to_owned)
}

/// Opens terminals.
pub trait Terminals: Send + Sync {
    /// An empty terminal.
    fn open(&self, size: PtySize) -> Box<dyn TerminalScreen>;
}

/// Terminals that keep the newest bytes as they came.
#[derive(Debug, Clone, Copy)]
pub struct PlainTerminals {
    /// Most bytes kept.
    pub keep: usize,
}

struct PlainScreen {
    keep: usize,
    size: PtySize,
    bytes: Vec<u8>,
}

impl Terminals for PlainTerminals {
    fn open(&self, size: PtySize) -> Box<dyn TerminalScreen> {
        Box::new(PlainScreen {
            keep: self.keep,
            size,
            bytes: Vec::new(),
        })
    }
}

impl TerminalScreen for PlainScreen {
    fn feed(&mut self, output: &[u8]) {
        self.bytes.extend_from_slice(output);
        let over = self.bytes.len().saturating_sub(self.keep);
        self.bytes.drain(..over);
    }

    fn resize(&mut self, size: PtySize) {
        self.size = size;
    }

    fn size(&self) -> PtySize {
        self.size
    }

    fn redraw(&self) -> Vec<u8> {
        self.bytes.clone()
    }

    fn view(&self, quiet_ms: i64) -> ScreenView {
        let text = String::from_utf8_lossy(&self.bytes);
        let rows: Vec<String> = text.lines().map(str::to_owned).collect();
        let from = rows.len().saturating_sub(usize::from(self.size.rows));
        ScreenView {
            rows: rows[from..].to_vec(),
            quiet_ms,
            ..ScreenView::default()
        }
    }

    fn last_frame(&self) -> Frame {
        Frame {
            size: self.size,
            full_screen: false,
            data: self.bytes.clone(),
        }
    }
}
