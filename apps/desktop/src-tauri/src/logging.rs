//! The host's logging: `app.log` through `sy-log` (spec 0005), and the
//! `log_ui` command that brings UI errors into it.

use std::path::Path;

use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use tauri::State;

use crate::clock::Clock;
use crate::engine::EngineLink;

/// Start logging to `app.log`. Keep the guard until exit. A dev build also
/// mirrors to stderr.
pub fn init(logs_dir: &Path) -> Option<sy_log::LogGuard> {
    sy_log::init(sy_log::Config {
        logs_dir,
        file_name: Some("app.log"),
        terminal: cfg!(debug_assertions),
        defer_file: false,
    })
    .ok()
}

/// UI lines accepted per window (AC-9).
const UI_LINES_PER_WINDOW: u32 = 20;
const UI_WINDOW: Duration = Duration::from_secs(10);
const UI_MESSAGE_BYTES: usize = 2048;
const UI_STACK_BYTES: usize = 8192;

/// The levels the UI may log at.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum UiLevel {
    Error,
    Warn,
}

/// A fixed window that starts with the first line after the last one ended.
#[derive(Debug, Default)]
struct Window {
    started: Option<Instant>,
    accepted: u32,
    dropped: u32,
}

/// The host side rate limit on UI log lines.
pub struct UiLog {
    window: Mutex<Window>,
    clock: Arc<dyn Clock>,
}

/// What to do with one UI line.
#[derive(Debug, PartialEq, Eq)]
enum Admit {
    /// Write it, after a warn about `dropped` earlier lines when non zero.
    Write {
        dropped: u32,
    },
    Drop,
}

impl UiLog {
    pub fn new(clock: Arc<dyn Clock>) -> Self {
        Self {
            window: Mutex::new(Window::default()),
            clock,
        }
    }

    fn admit(&self) -> Admit {
        let now = self.clock.now();
        let mut w = self.window.lock().unwrap_or_else(PoisonError::into_inner);
        let mut dropped = 0;
        if w.started.is_none_or(|s| now.duration_since(s) >= UI_WINDOW) {
            dropped = w.dropped;
            *w = Window {
                started: Some(now),
                accepted: 0,
                dropped: 0,
            };
        }
        if w.accepted >= UI_LINES_PER_WINDOW {
            w.dropped += 1;
            return Admit::Drop;
        }
        w.accepted += 1;
        Admit::Write { dropped }
    }
}

/// A UI error or warning, into `app.log` at target `ui` (AC-9).
#[tauri::command]
pub fn log_ui(ui: State<'_, Arc<UiLog>>, level: UiLevel, message: String, stack: Option<String>) {
    let Admit::Write { dropped } = ui.admit() else {
        return;
    };
    if dropped > 0 {
        tracing::warn!(target: "ui", count = dropped, "ui log lines dropped");
    }
    let message = sy_log::truncate_marked(&message, UI_MESSAGE_BYTES);
    let stack = stack
        .as_deref()
        .map(|s| sy_log::truncate_marked(s, UI_STACK_BYTES));
    match (level, stack) {
        (UiLevel::Error, Some(stack)) => tracing::error!(target: "ui", stack = %stack, "{message}"),
        (UiLevel::Error, None) => tracing::error!(target: "ui", "{message}"),
        (UiLevel::Warn, Some(stack)) => tracing::warn!(target: "ui", stack = %stack, "{message}"),
        (UiLevel::Warn, None) => tracing::warn!(target: "ui", "{message}"),
    }
}

#[derive(Debug, Serialize)]
pub struct DetailedState {
    detailed: bool,
    engine_applied: bool,
}

/// Turn Detailed logging on or off, here and in the engine (AC-4).
#[tauri::command]
pub async fn log_set_detailed(
    app: tauri::AppHandle,
    link: State<'_, Arc<EngineLink>>,
    on: bool,
) -> Result<DetailedState, String> {
    let (detailed, engine_applied) = crate::menu::set_detailed(&app, Some(link.inner()), on).await;
    Ok(DetailedState {
        detailed,
        engine_applied,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::clock::TestClock;

    #[test]
    fn twenty_five_lines_in_one_window_should_pass_twenty_then_report_the_drops() {
        let clock = Arc::new(TestClock::new());
        let ui = UiLog::new(clock.clone());
        let passed = (0..25).filter(|_| ui.admit() != Admit::Drop).count();
        assert_eq!(passed, 20);
        clock.advance(UI_WINDOW);
        assert_eq!(ui.admit(), Admit::Write { dropped: 5 });
        assert_eq!(ui.admit(), Admit::Write { dropped: 0 });
    }
}
