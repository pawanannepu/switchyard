//! `switchyardd`, the engine daemon. One instance per user.
//!
//! It is the only owner of agents, PTYs, the database, git operations and
//! secrets. Clients (the desktop app, later a CLI) speak JSON-RPC to it over a
//! user only local socket. See docs/specs/0001-stack-architecture/index.md.

mod api;
mod changes;
mod config;
#[cfg(feature = "devtools")]
mod dev;
mod dispatch;
mod engine;
mod envvars;
mod extensions;
mod faults;
mod launch;
mod lifecycle;
mod lock;
mod outbox;
mod pause;
mod queue;
mod repair;
mod server;
mod storage;
mod wire;

use std::io::IsTerminal;
use std::process::ExitCode;
use std::sync::Arc;
use std::time::Duration;

use anyhow::Context;
use sy_client::EnginePaths;
use sy_core::adapters::AdapterRegistry;

/// This engine's version, reported in `session.hello` and `engine.info`.
pub const ENGINE_VERSION: &str = env!("CARGO_PKG_VERSION");

#[allow(
    clippy::disallowed_macros,
    reason = "--version output, and the fatal error once it is logged (spec 0005)"
)]
fn main() -> ExitCode {
    if std::env::args().any(|a| a == "--version" || a == "-V") {
        println!("switchyardd {ENGINE_VERSION}");
        return ExitCode::SUCCESS;
    }
    let paths = match EnginePaths::resolve().and_then(|p| p.ensure_dirs().map(|()| p)) {
        Ok(paths) => paths,
        Err(err) => {
            eprintln!("switchyardd: {}", sy_log::chain(&err));
            return ExitCode::FAILURE;
        }
    };
    // Held here, so the fatal error below still reaches the log (AC-7). The
    // file sink stays empty until this engine holds `engine.lock` (AC-2).
    let log = match sy_log::init(sy_log::Config {
        logs_dir: &paths.logs_dir,
        file_name: Some("engine.log"),
        terminal: std::io::stderr().is_terminal(),
        defer_file: true,
    }) {
        Ok(guard) => guard,
        Err(err) => {
            eprintln!("switchyardd: {}", sy_log::chain(&err));
            return ExitCode::FAILURE;
        }
    };
    match run(paths, &log) {
        Ok(code) => code,
        Err(err) => {
            tracing::error!(err = %sy_log::chain(err.as_ref()), "engine failed");
            drop(log);
            eprintln!("switchyardd: {}", sy_log::chain(err.as_ref()));
            ExitCode::FAILURE
        }
    }
}

/// Log every panic's location at error, with the run whose supervision it
/// happened in (spec 0004, AC-11): a `JoinError` carries no location. The
/// payload is left out, since it may hold data the logs never keep.
fn install_panic_hook() {
    std::panic::set_hook(Box::new(|info| {
        let location = info
            .location()
            .map(|l| format!("{}:{}:{}", l.file(), l.line(), l.column()));
        let run_id = sy_core::agents::current_run_id();
        tracing::error!(
            run_id = run_id.as_deref(),
            location = location.as_deref(),
            thread = std::thread::current().name(),
            "panic"
        );
    }));
}

fn run(paths: EnginePaths, log: &sy_log::LogGuard) -> anyhow::Result<ExitCode> {
    install_panic_hook();
    if cfg!(panic = "abort") {
        tracing::error!(
            "built with panic = \"abort\": a panic in one run's supervision stops the whole engine"
        );
    }

    let lock = match lock::acquire(&paths.lock)
        .with_context(|| format!("opening {}", paths.lock.display()))?
    {
        lock::Outcome::Acquired(file) => file,
        lock::Outcome::AlreadyRunning => {
            // Another engine holds the lock. Leave its socket and its log alone.
            tracing::info!(path = %paths.lock.display(), "already running");
            return Ok(ExitCode::SUCCESS);
        }
    };
    log.attach_file().context("opening engine.log")?;

    // Many runs and held hooks need more than the macOS default of 256 (spec 0004, AC-13).
    let open_file_limit = match sy_infra::limits::raise_nofile_limit(4096) {
        Ok(limit) => {
            tracing::debug!(limit, "open file limit");
            Some(limit)
        }
        Err(err) => {
            tracing::warn!(err = %sy_log::chain(&err), "could not raise the open file limit");
            None
        }
    };

    let config = config::Config::from_env();

    // Each adapter registers here: one line per agent, nothing in sy-core.
    let adapters = AdapterRegistry::default();
    adapters.register(Arc::new(sy_adapter_claude::ClaudeAdapter));
    adapters.register(Arc::new(sy_adapter_codex::CodexAdapter));
    adapters.register(Arc::new(sy_adapter_gemini::GeminiAdapter));
    adapters.register(Arc::new(sy_adapter_opencode::OpenCodeAdapter));
    #[cfg(feature = "devtools")]
    adapters.register(Arc::new(sy_adapter_fake::FakeAdapter::new(
        config.helper("sy-fake-agent"),
    )));

    let runtime = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()?;
    runtime.block_on(server::run(paths, config, adapters, open_file_limit))?;
    // Everything that must finish has. What is left asks agents for their
    // version or counts changes, and nobody waits for the answer any more.
    runtime.shutdown_timeout(Duration::from_secs(1));
    // Released last, after the socket is gone, so the next engine starts clean.
    drop(lock);
    Ok(ExitCode::SUCCESS)
}
