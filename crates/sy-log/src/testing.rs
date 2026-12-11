//! Test helpers: capture this thread's log lines in the real format, and
//! check that a marker never reached any log file.

use std::io::{self, Write};
use std::path::Path;
use std::sync::{Arc, Mutex};

use tracing::level_filters::LevelFilter;
use tracing_subscriber::layer::SubscriberExt;

use crate::pipeline::UtcMillis;
use crate::scrub::{cap_event, scrub};

/// Lines logged on this thread while it lives, scrubbed and formatted as the
/// file sinks write them.
pub struct Capture {
    buf: Arc<Mutex<Vec<u8>>>,
    _guard: tracing::subscriber::DefaultGuard,
}

impl std::fmt::Debug for Capture {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Capture").finish_non_exhaustive()
    }
}

impl Capture {
    /// Everything captured so far.
    pub fn text(&self) -> String {
        let buf = self.buf.lock().unwrap_or_else(|e| e.into_inner());
        String::from_utf8_lossy(&buf).into_owned()
    }
}

#[derive(Clone)]
struct BufWriter(Arc<Mutex<Vec<u8>>>);

impl Write for BufWriter {
    fn write(&mut self, data: &[u8]) -> io::Result<usize> {
        let text = String::from_utf8_lossy(data);
        let scrubbed = scrub(&text);
        let event = cap_event(&scrubbed.text);
        self.0
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .extend_from_slice(event.as_bytes());
        Ok(data.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

/// Capture every event (all levels) on this thread until the result drops.
pub fn capture() -> Capture {
    let buf = Arc::new(Mutex::new(Vec::new()));
    let writer = BufWriter(Arc::clone(&buf));
    let subscriber = tracing_subscriber::registry()
        .with(LevelFilter::TRACE)
        .with(
            tracing_subscriber::fmt::layer()
                .with_ansi(false)
                .with_timer(UtcMillis)
                .with_writer(move || writer.clone()),
        );
    Capture {
        buf,
        _guard: tracing::subscriber::set_default(subscriber),
    }
}

/// Panic if `marker` appears in any file under `logs_dir`.
pub fn assert_no_marker(logs_dir: &Path, marker: &str) {
    let mut leaks = Vec::new();
    scan(logs_dir, marker.as_bytes(), &mut leaks);
    assert!(
        leaks.is_empty(),
        "marker found in log files: {}",
        leaks.join(", ")
    );
}

fn scan(dir: &Path, marker: &[u8], leaks: &mut Vec<String>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            scan(&path, marker, leaks);
        } else if let Ok(bytes) = std::fs::read(&path)
            && bytes.windows(marker.len()).any(|w| w == marker)
        {
            leaks.push(path.display().to_string());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn captured_line_should_have_the_utc_format_and_no_ansi() {
        let cap = capture();
        tracing::info!(run_id = %"r1", "run ended");
        let text = cap.text();
        let line = text.lines().next().unwrap();
        let (time, rest) = line.split_once(' ').unwrap();
        assert_eq!(time.len(), "2026-11-28T10:15:30.123Z".len());
        assert!(time.ends_with('Z') && time.as_bytes()[10] == b'T' && time.as_bytes()[19] == b'.');
        assert!(
            rest.starts_with(" INFO sy_log::testing::tests: run ended run_id=r1"),
            "{line}"
        );
        assert!(!text.contains('\u{1b}'));
    }

    #[test]
    fn span_context_should_lead_the_line() {
        let cap = capture();
        let span = tracing::info_span!(
            "rpc",
            connection_id = 3,
            request_id = 17,
            method = "run.attach"
        );
        span.in_scope(|| tracing::info!("handled"));
        assert!(
            cap.text()
                .contains(r#"INFO rpc{connection_id=3 request_id=17 method="run.attach"}: sy_log"#),
            "{}",
            cap.text()
        );
    }

    #[test]
    fn captured_line_should_be_scrubbed() {
        let cap = capture();
        let token = format!("ghp_{}", "Z9".repeat(18));
        tracing::warn!("using {token}");
        assert!(cap.text().contains("using [redacted:github_token]"));
    }

    #[test]
    fn assert_no_marker_should_panic_on_a_leak() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("a.log"), "has MARKER-123 in it").unwrap();
        assert_no_marker(dir.path(), "MARKER-999");
        let leaked = std::panic::catch_unwind(|| assert_no_marker(dir.path(), "MARKER-123"));
        assert!(leaked.is_err());
    }
}
