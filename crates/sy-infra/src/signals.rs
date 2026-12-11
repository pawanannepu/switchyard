//! Process signals that should stop the engine cleanly.

/// Resolves on SIGTERM (for example at logout) or SIGINT (Ctrl+C when run by hand).
#[cfg(unix)]
pub async fn terminate() -> std::io::Result<&'static str> {
    use tokio::signal::unix::{SignalKind, signal};
    let mut term = signal(SignalKind::terminate())?;
    let mut int = signal(SignalKind::interrupt())?;
    tokio::select! {
        _ = term.recv() => Ok("SIGTERM"),
        _ = int.recv() => Ok("SIGINT"),
    }
}

#[cfg(not(unix))]
pub async fn terminate() -> std::io::Result<&'static str> {
    tokio::signal::ctrl_c().await?;
    Ok("Ctrl+C")
}

/// Pause (SIGSTOP) or continue (SIGCONT) a process group (spec 0025, AC-5).
#[cfg(unix)]
pub fn pause_group(pgid: i64, pause: bool) -> std::io::Result<()> {
    use rustix::process::{Pid, Signal, kill_process_group};
    let pid = i32::try_from(pgid)
        .ok()
        .and_then(Pid::from_raw)
        .ok_or_else(|| std::io::Error::other("not a process group"))?;
    kill_process_group(pid, if pause { Signal::STOP } else { Signal::CONT })
        .map_err(std::io::Error::from)
}
