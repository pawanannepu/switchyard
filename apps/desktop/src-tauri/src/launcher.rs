//! Starts `switchyardd` detached from the app, so it outlives it.

use std::fs::OpenOptions;
use std::io;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use sy_client::EnginePaths;

/// The engine binary sits next to the app's own executable: `Contents/MacOS/`
/// in the bundle (a Tauri `externalBin`), `target/<profile>/` in development.
pub fn engine_binary() -> io::Result<PathBuf> {
    let exe = std::env::current_exe()?;
    let dir = exe
        .parent()
        .ok_or_else(|| io::Error::other("app executable has no parent directory"))?;
    let bin = dir.join(if cfg!(windows) {
        "switchyardd.exe"
    } else {
        "switchyardd"
    });
    if bin.is_file() {
        Ok(bin)
    } else {
        Err(io::Error::new(
            io::ErrorKind::NotFound,
            format!("engine binary not found at {}", bin.display()),
        ))
    }
}

/// Spawn the engine in a new session, with stdout and stderr going to
/// `engine.stderr.log`. Safe to repeat: if another engine wins the lock, this
/// one exits 0 and the caller simply connects to the winner.
pub fn spawn(paths: &EnginePaths) -> io::Result<()> {
    let bin = engine_binary()?;
    let stderr_log = paths.logs_dir.join(STDERR_LOG);
    rotate_stderr_log(&stderr_log);
    let mut options = OpenOptions::new();
    options.create(true).append(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    let log = options.open(&stderr_log)?;
    let mut cmd = Command::new(&bin);
    cmd.stdin(Stdio::null())
        .stdout(log.try_clone()?)
        .stderr(log);
    detach(&mut cmd);
    let mut child = cmd.spawn()?;
    tracing::info!(path = %bin.display(), pid = child.id(), "spawned engine");
    // Reap it whenever it exits; its exit code doesn't matter here.
    std::thread::spawn(move || {
        let _ = child.wait();
    });
    Ok(())
}

/// The engine's raw early output: the one log not written through `sy-log`.
pub const STDERR_LOG: &str = "engine.stderr.log";
/// `engine.stderr.log` is capped only here, at each spawn (spec 0005, AC-2).
const STDERR_LOG_LIMIT: u64 = 1024 * 1024;

/// Rename `engine.stderr.log` to `.1` (replacing it) when it's over 1 MiB.
fn rotate_stderr_log(path: &Path) {
    let over = std::fs::metadata(path).is_ok_and(|m| m.len() > STDERR_LOG_LIMIT);
    if over {
        let rotated = PathBuf::from(format!("{}.1", path.display()));
        if let Err(err) = std::fs::rename(path, &rotated) {
            tracing::warn!(err = %sy_log::chain(&err), "could not rotate engine.stderr.log");
        }
    }
}

#[cfg(unix)]
fn detach(cmd: &mut Command) {
    use std::os::unix::process::CommandExt;
    #[expect(
        unsafe_code,
        reason = "pre_exec is unsafe; setsid is async signal safe, as the hook requires"
    )]
    // SAFETY: the hook only calls setsid(2), which is async signal safe and
    // touches no memory shared with the parent.
    unsafe {
        cmd.pre_exec(|| {
            rustix::process::setsid()
                .map(|_| ())
                .map_err(io::Error::from)
        });
    }
}

#[cfg(not(unix))]
fn detach(_cmd: &mut Command) {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stderr_log_over_1_mib_should_move_to_dot_1_and_a_small_one_stay() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(STDERR_LOG);
        std::fs::write(&path, vec![b'x'; 10]).unwrap();
        rotate_stderr_log(&path);
        assert!(path.exists());
        std::fs::write(&path, vec![b'x'; 1024 * 1024 + 1]).unwrap();
        std::fs::write(dir.path().join("engine.stderr.log.1"), b"old").unwrap();
        rotate_stderr_log(&path);
        assert!(!path.exists());
        assert_eq!(
            std::fs::metadata(dir.path().join("engine.stderr.log.1"))
                .unwrap()
                .len(),
            1024 * 1024 + 1
        );
    }
}
