//! The log pipeline every binary starts with (spec 0005, *Runtime shape*):
//! `registry` → `reload::Layer<EnvFilter>` → one `fmt::Layer` per sink, each
//! writing through a lossy non blocking worker that scrubs, caps and writes.

use std::fmt;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};

use tracing::level_filters::LevelFilter;
use tracing_appender::non_blocking::{NonBlockingBuilder, WorkerGuard};
use tracing_subscriber::Layer as _;
use tracing_subscriber::fmt::format::Writer;
use tracing_subscriber::fmt::time::FormatTime;
use tracing_subscriber::layer::SubscriberExt;
use tracing_subscriber::util::SubscriberInitExt;
use tracing_subscriber::{EnvFilter, Registry, reload};

use crate::rotate::RotatingFile;
use crate::scrub::{cap_event, scrub, warm};

/// `SWITCHYARD_LOG`: any `EnvFilter` directive, read at process start.
const FILTER_ENV: &str = "SWITCHYARD_LOG";
/// The start filter when `SWITCHYARD_LOG` is unset or invalid.
const DEFAULT_FILTER: &str = "info";

/// The targets Detailed logging raises to `debug` (AC-3). A new adapter crate
/// adds its target here.
pub const DETAILED_TARGETS: &[&str] = &[
    "sy_core",
    "sy_infra",
    "sy_daemon",
    // The engine binary's events carry its crate name, not the package name.
    "switchyardd",
    "sy_client",
    "sy_log",
    "sy_adapter_api",
    "sy_adapter_claude",
    "sy_adapter_fake",
    "switchyard_lib",
];

/// How a binary logs.
#[derive(Debug, Clone, Copy)]
pub struct Config<'a> {
    /// The logs dir (created `0700` by `sy-client`'s `ensure_dirs`).
    pub logs_dir: &'a Path,
    /// The file to write (`engine.log`, `app.log`), or `None` for stderr only.
    pub file_name: Option<&'a str>,
    /// Mirror to stderr (once a file is attached; before that, stderr is on).
    pub terminal: bool,
    /// Leave the file sink empty until [`LogGuard::attach_file`] (the engine,
    /// which may write `engine.log` only once it holds `engine.lock`).
    pub defer_file: bool,
}

/// Why logging could not start.
#[derive(Debug, thiserror::Error)]
pub enum InitError {
    /// A global subscriber was already set.
    #[error("a global log subscriber is already set")]
    AlreadySet,
    /// The log file could not be opened.
    #[error("could not open the log file")]
    Open(#[source] io::Error),
}

type FileSlot = Arc<Mutex<Option<RotatingFile>>>;

/// Keep this alive until exit: dropping it flushes the buffered lines.
#[must_use = "dropping the guard stops logging to the sinks"]
pub struct LogGuard {
    _workers: Vec<WorkerGuard>,
    slot: Option<FileSlot>,
    stderr_on: Arc<AtomicBool>,
    terminal: bool,
    logs_dir: PathBuf,
    file_name: Option<String>,
}

impl fmt::Debug for LogGuard {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("LogGuard")
            .field("file_name", &self.file_name)
            .finish_non_exhaustive()
    }
}

impl LogGuard {
    /// Open the log file and start writing to it. From then on stderr gets
    /// lines only when [`Config::terminal`] was set. Safe to call twice.
    pub fn attach_file(&self) -> io::Result<()> {
        let (Some(slot), Some(name)) = (&self.slot, &self.file_name) else {
            return Ok(());
        };
        let mut guard = slot.lock().unwrap_or_else(|e| e.into_inner());
        if guard.is_none() {
            *guard = Some(RotatingFile::open(&self.logs_dir, name)?);
        }
        self.stderr_on.store(self.terminal, Ordering::Relaxed);
        Ok(())
    }
}

/// Where a scrubbed event goes.
enum Sink {
    File(FileSlot),
    Stderr(Arc<AtomicBool>),
}

/// Runs on the worker thread: scrub, cap at 16 KiB, then write. Each `write`
/// is one whole formatted event.
struct ScrubWriter(Sink);

impl Write for ScrubWriter {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        let text = String::from_utf8_lossy(buf);
        let scrubbed = scrub(&text);
        let event = cap_event(&scrubbed.text);
        match &self.0 {
            Sink::File(slot) => {
                let mut guard = slot.lock().unwrap_or_else(|e| e.into_inner());
                if let Some(file) = guard.as_mut() {
                    file.write_all(event.as_bytes())?;
                }
            }
            Sink::Stderr(on) => {
                if on.load(Ordering::Relaxed) {
                    io::stderr().write_all(event.as_bytes())?;
                }
            }
        }
        Ok(buf.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        match &self.0 {
            Sink::File(slot) => slot
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .as_mut()
                .map_or(Ok(()), Write::flush),
            Sink::Stderr(_) => io::stderr().flush(),
        }
    }
}

/// RFC 3339 UTC to the millisecond: `2026-11-28T10:15:30.123Z`.
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct UtcMillis;

impl FormatTime for UtcMillis {
    fn format_time(&self, w: &mut Writer<'_>) -> fmt::Result {
        let format = time::macros::format_description!(
            "[year]-[month]-[day]T[hour]:[minute]:[second].[subsecond digits:3]Z"
        );
        let now = time::OffsetDateTime::now_utc();
        let text = now.format(format).map_err(|_| fmt::Error)?;
        w.write_str(&text)
    }
}

/// `t` as RFC 3339 UTC to the second (`2026-11-28T10:15:30Z`), or compact
/// (`20261128T101530Z`, for file names).
pub fn format_utc(t: std::time::SystemTime, compact: bool) -> String {
    let at = time::OffsetDateTime::from(t);
    let result = if compact {
        at.format(time::macros::format_description!(
            "[year][month][day]T[hour][minute][second]Z"
        ))
    } else {
        at.format(time::macros::format_description!(
            "[year]-[month]-[day]T[hour]:[minute]:[second]Z"
        ))
    };
    result.unwrap_or_default()
}

/// The process's filter state, set once by [`init`].
struct State {
    handle: reload::Handle<EnvFilter, Registry>,
    start: String,
    detailed: AtomicBool,
}

static STATE: OnceLock<State> = OnceLock::new();

/// Start logging for this process. Call once, early in `main`, and keep the
/// guard until exit.
pub fn init(config: Config<'_>) -> Result<LogGuard, InitError> {
    warm();
    let start = std::env::var(FILTER_ENV)
        .ok()
        .filter(|s| EnvFilter::try_new(s).is_ok())
        .unwrap_or_else(|| DEFAULT_FILTER.to_owned());
    let (filter, handle) = reload::Layer::new(EnvFilter::new(&start));

    let mut workers = Vec::new();
    let mut nb = |sink: Sink| {
        let (writer, guard) = NonBlockingBuilder::default()
            .lossy(true)
            .finish(ScrubWriter(sink));
        workers.push(guard);
        writer
    };

    let slot = config
        .file_name
        .map(|_| Arc::new(Mutex::new(None::<RotatingFile>)));
    let file_layer = slot.as_ref().map(|slot| {
        tracing_subscriber::fmt::layer()
            .with_ansi(false)
            .with_timer(UtcMillis)
            .with_writer(nb(Sink::File(Arc::clone(slot))))
    });
    let stderr_on = Arc::new(AtomicBool::new(
        config.terminal || config.file_name.is_none() || config.defer_file,
    ));
    // A switched off stderr sink costs nothing: its events aren't formatted.
    let gate = Arc::clone(&stderr_on);
    let stderr_layer = tracing_subscriber::fmt::layer()
        .with_ansi(false)
        .with_timer(UtcMillis)
        .with_writer(nb(Sink::Stderr(Arc::clone(&stderr_on))))
        .with_filter(tracing_subscriber::filter::filter_fn(move |_| {
            gate.load(Ordering::Relaxed)
        }));

    tracing_subscriber::registry()
        .with(filter)
        .with(file_layer)
        .with(stderr_layer)
        .try_init()
        .map_err(|_| InitError::AlreadySet)?;
    let _ = STATE.set(State {
        handle,
        start,
        detailed: AtomicBool::new(false),
    });

    let guard = LogGuard {
        _workers: workers,
        slot,
        stderr_on,
        terminal: config.terminal,
        logs_dir: config.logs_dir.to_path_buf(),
        file_name: config.file_name.map(str::to_owned),
    };
    if !config.defer_file {
        guard.attach_file().map_err(InitError::Open)?;
    }
    Ok(guard)
}

/// Turn Detailed logging on or off at once (AC-4); off restores the start
/// filter. Logs one info line on a change, and returns the new state.
pub fn set_detailed(on: bool) -> bool {
    let Some(state) = STATE.get() else {
        return false;
    };
    let directives = if on {
        detailed_filter(&state.start)
    } else {
        state.start.clone()
    };
    if state.handle.reload(EnvFilter::new(directives)).is_err() {
        return detailed();
    }
    let was = state.detailed.swap(on, Ordering::Relaxed);
    if was != on {
        if on {
            tracing::info!("detailed logging on");
        } else {
            tracing::info!("detailed logging off");
        }
    }
    on
}

/// Whether Detailed logging is on in this process.
pub fn detailed() -> bool {
    STATE
        .get()
        .is_some_and(|s| s.detailed.load(Ordering::Relaxed))
}

/// The start filter with `debug` added for each of [`DETAILED_TARGETS`]
/// that it doesn't already set to `debug` or `trace` (AC-3). It never
/// lowers a level, and never adds `trace` or a third party target.
pub fn detailed_filter(start: &str) -> String {
    let directives: Vec<&str> = start
        .split(',')
        .map(str::trim)
        .filter(|d| !d.is_empty())
        .collect();
    let level_of = |d: &str| d.parse::<LevelFilter>().ok();
    let default = directives
        .iter()
        .rev()
        .find_map(|d| (!d.contains('=')).then(|| level_of(d)).flatten());
    let verbose = |level: Option<LevelFilter>| level.is_some_and(|l| l >= LevelFilter::DEBUG);

    let mut out: Vec<String> = Vec::new();
    let mut add = Vec::new();
    for target in DETAILED_TARGETS {
        let own = directives.iter().rev().find_map(|d| {
            let (t, level) = d.split_once('=')?;
            (t == *target).then(|| level_of(level))
        });
        match own {
            Some(level) if verbose(level) => {}
            Some(_) => add.push(*target),
            None if verbose(default) => {}
            None => add.push(*target),
        }
    }
    for d in &directives {
        let lowered = d.split_once('=').is_some_and(|(t, _)| add.contains(&t));
        if !lowered {
            out.push((*d).to_owned());
        }
    }
    out.extend(add.iter().map(|t| format!("{t}=debug")));
    out.join(",")
}

#[cfg(test)]
mod tests {
    use super::detailed_filter;

    #[test]
    fn detailed_should_add_debug_for_every_target_after_info() {
        let f = detailed_filter("info");
        assert!(f.starts_with("info,sy_core=debug,"));
        assert!(f.ends_with("switchyard_lib=debug"));
        assert!(!f.contains("trace"));
    }

    #[test]
    fn detailed_should_never_lower_a_debug_or_trace_target() {
        let f = detailed_filter("warn,sy_core=trace,sy_infra=warn");
        assert!(f.contains("sy_core=trace") && !f.contains("sy_core=debug"));
        assert!(f.contains("sy_infra=debug") && !f.contains("sy_infra=warn"));
    }

    #[test]
    fn format_utc_should_give_rfc3339_and_compact_forms() {
        let t = std::time::UNIX_EPOCH + std::time::Duration::from_secs(1_795_860_930);
        assert_eq!(
            (super::format_utc(t, false), super::format_utc(t, true)),
            (
                "2026-11-28T10:15:30Z".to_owned(),
                "20261128T101530Z".to_owned()
            )
        );
    }

    #[test]
    fn detailed_with_a_trace_default_should_add_nothing() {
        assert_eq!(detailed_filter("trace"), "trace");
    }
}
