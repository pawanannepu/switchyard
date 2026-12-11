//! `RotatingFile`: a size rotated log file shared safely between processes
//! (spec 0005, AC-2).

use std::fs::{File, OpenOptions, TryLockError};
use std::io::{self, Write};
use std::path::{Path, PathBuf};

/// A log rotates before a write would take it past this many bytes (10 MiB).
pub const LIMIT_BYTES: u64 = 10 * 1024 * 1024;
/// A writer that couldn't get the rotation lock tries again after this many
/// more bytes of its own.
const RETRY_BYTES: u64 = 1024 * 1024;
/// Rotated files kept: `.1` to `.5`.
const KEEP: u32 = 5;

/// An append only log file that rotates to `.1` … `.5` under a lock file.
#[derive(Debug)]
pub struct RotatingFile {
    path: PathBuf,
    lock_path: PathBuf,
    file: File,
    /// The file's length at open, plus what this writer has written since.
    len: u64,
    limit: u64,
    retry: u64,
    /// Don't try to rotate again until `len` reaches this (after a lost lock).
    next_try: u64,
}

impl RotatingFile {
    /// Open (or create) `dir/name`, with mode `0600`, rotating at 10 MiB.
    pub fn open(dir: &Path, name: &str) -> io::Result<Self> {
        Self::with_limit(dir, name, LIMIT_BYTES, RETRY_BYTES)
    }

    /// As [`open`](Self::open), with test sized limits.
    pub fn with_limit(dir: &Path, name: &str, limit: u64, retry: u64) -> io::Result<Self> {
        let path = dir.join(name);
        let file = open_private(&path)?;
        let len = file.metadata()?.len();
        Ok(Self {
            lock_path: dir.join(format!("{name}.lock")),
            path,
            file,
            len,
            limit,
            retry,
            next_try: 0,
        })
    }

    /// Rotate if this write would cross the limit and the lock is free.
    fn maybe_rotate(&mut self, incoming: u64) -> io::Result<()> {
        if self.len == 0 || self.len + incoming <= self.limit || self.len < self.next_try {
            return Ok(());
        }
        let lock = OpenOptions::new()
            .create(true)
            .truncate(false)
            .write(true)
            .open(&self.lock_path)?;
        set_private(&lock)?;
        match lock.try_lock() {
            Ok(()) => {}
            Err(TryLockError::WouldBlock) => {
                self.next_try = self.len + self.retry;
                return Ok(());
            }
            Err(TryLockError::Error(e)) => return Err(e),
        }
        // Under the lock: has another process already rotated this path?
        let real = std::fs::metadata(&self.path).map(|m| m.len()).ok();
        match real {
            Some(real) if real >= self.len => self.rotate()?,
            _ => self.reopen()?,
        }
        drop(lock);
        Ok(())
    }

    fn rotate(&mut self) -> io::Result<()> {
        let numbered = |n: u32| PathBuf::from(format!("{}.{n}", self.path.display()));
        match std::fs::remove_file(numbered(KEEP)) {
            Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(e),
            _ => {}
        }
        for n in (1..KEEP).rev() {
            match std::fs::rename(numbered(n), numbered(n + 1)) {
                Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(e),
                _ => {}
            }
        }
        std::fs::rename(&self.path, numbered(1))?;
        self.reopen()
    }

    fn reopen(&mut self) -> io::Result<()> {
        self.file = open_private(&self.path)?;
        self.len = self.file.metadata()?.len();
        self.next_try = 0;
        Ok(())
    }
}

impl Write for RotatingFile {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        // A failed rotation must not lose the line: keep appending.
        let _ = self.maybe_rotate(buf.len() as u64);
        self.file.write_all(buf)?;
        self.len += buf.len() as u64;
        Ok(buf.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        self.file.flush()
    }
}

/// Open for append, creating with mode `0600` and setting `0600` on an
/// existing file (old logs were `0644`).
fn open_private(path: &Path) -> io::Result<File> {
    let mut options = OpenOptions::new();
    options.create(true).append(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let file = options.open(path)?;
    set_private(&file)?;
    Ok(file)
}

#[cfg(unix)]
fn set_private(file: &File) -> io::Result<()> {
    use std::os::unix::fs::PermissionsExt;
    file.set_permissions(std::fs::Permissions::from_mode(0o600))
}

#[cfg(not(unix))]
fn set_private(_file: &File) -> io::Result<()> {
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(dir: &Path) -> Vec<String> {
        let mut v: Vec<String> = std::fs::read_dir(dir)
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .filter(|n| !n.ends_with(".lock"))
            .collect();
        v.sort();
        v
    }

    #[test]
    fn writing_past_the_limit_eight_times_should_keep_exactly_six_files() {
        let dir = tempfile::tempdir().unwrap();
        let mut f = RotatingFile::with_limit(dir.path(), "t.log", 100, 50).unwrap();
        for _ in 0..8 {
            f.write_all(&[b'x'; 90]).unwrap();
            f.write_all(&[b'y'; 20]).unwrap();
        }
        assert_eq!(
            names(dir.path()),
            [
                "t.log", "t.log.1", "t.log.2", "t.log.3", "t.log.4", "t.log.5"
            ]
        );
        assert!(std::fs::metadata(dir.path().join("t.log")).unwrap().len() <= 100);
    }

    #[test]
    fn writer_without_the_lock_should_append_without_rotating() {
        let dir = tempfile::tempdir().unwrap();
        let mut f = RotatingFile::with_limit(dir.path(), "t.log", 100, 50).unwrap();
        f.write_all(&[b'x'; 90]).unwrap();
        let holder = File::create(dir.path().join("t.log.lock")).unwrap();
        holder.lock().unwrap();
        f.write_all(&[b'y'; 20]).unwrap();
        assert_eq!(names(dir.path()), ["t.log"]);
        assert_eq!(
            std::fs::metadata(dir.path().join("t.log")).unwrap().len(),
            110
        );
    }

    #[test]
    fn writer_whose_path_was_rotated_by_another_should_reopen_not_rotate() {
        let dir = tempfile::tempdir().unwrap();
        let mut a = RotatingFile::with_limit(dir.path(), "t.log", 100, 50).unwrap();
        let mut b = RotatingFile::with_limit(dir.path(), "t.log", 100, 50).unwrap();
        a.write_all(&[b'a'; 90]).unwrap();
        b.len = 90;
        a.write_all(&[b'a'; 20]).unwrap(); // a rotates
        b.write_all(&[b'b'; 20]).unwrap(); // b sees a smaller file and reopens
        assert_eq!(names(dir.path()), ["t.log", "t.log.1"]);
        assert_eq!(
            std::fs::read_to_string(dir.path().join("t.log")).unwrap(),
            format!("{}{}", "a".repeat(20), "b".repeat(20))
        );
    }

    #[test]
    fn file_over_the_limit_at_open_should_rotate_before_its_first_write() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("t.log"), [b'o'; 150]).unwrap();
        let mut f = RotatingFile::with_limit(dir.path(), "t.log", 100, 50).unwrap();
        f.write_all(b"new\n").unwrap();
        assert_eq!(
            std::fs::read_to_string(dir.path().join("t.log")).unwrap(),
            "new\n"
        );
    }

    #[cfg(unix)]
    #[test]
    fn existing_0644_file_should_be_0600_after_open() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("t.log");
        std::fs::write(&path, b"old\n").unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o644)).unwrap();
        let _f = RotatingFile::open(dir.path(), "t.log").unwrap();
        let mode = std::fs::metadata(&path).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o600);
    }
}
