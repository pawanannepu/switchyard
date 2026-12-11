//! Reading and writing one text file inside a worktree (spec 0017, AC-3):
//! relative paths only, never under `.git`, resolved through symlinks to
//! stay inside the worktree, at most 2 MiB, and a write refused when the
//! file changed since it was read.

use std::hash::{Hash, Hasher};
use std::io::Write as _;
use std::path::{Component, Path, PathBuf};

/// Largest file read or written, in bytes.
pub const MAX_FILE_BYTES: usize = 2 * 1024 * 1024;

/// Why a file operation was refused.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum FileError {
    /// The path leaves the worktree or names git's own files.
    #[error("that path is outside the worktree")]
    Outside,
    /// Too large, or not text.
    #[error("{0}")]
    Unsupported(String),
    /// It changed since it was read.
    #[error("the file changed since you opened it; reload it and edit again")]
    Changed,
    /// An I/O failure.
    #[error("{0}")]
    Io(String),
}

/// A content hash for change detection (not a security hash).
pub fn content_hash(bytes: &[u8]) -> String {
    let mut h = std::collections::hash_map::DefaultHasher::new();
    bytes.hash(&mut h);
    format!("{:016x}-{}", h.finish(), bytes.len())
}

fn resolve(root: &str, rel: &str, must_exist: bool) -> Result<PathBuf, FileError> {
    let rel_path = Path::new(rel);
    if rel.is_empty()
        || rel_path.is_absolute()
        || rel_path
            .components()
            .any(|c| !matches!(c, Component::Normal(_)))
        || rel_path
            .components()
            .next()
            .is_some_and(|c| c.as_os_str() == ".git")
    {
        return Err(FileError::Outside);
    }
    let root = std::fs::canonicalize(root).map_err(|e| FileError::Io(e.to_string()))?;
    let joined = root.join(rel_path);
    let real = if must_exist || joined.exists() {
        std::fs::canonicalize(&joined).map_err(|e| FileError::Io(e.to_string()))?
    } else {
        let parent = joined.parent().ok_or(FileError::Outside)?;
        let parent = std::fs::canonicalize(parent).map_err(|e| FileError::Io(e.to_string()))?;
        parent.join(joined.file_name().ok_or(FileError::Outside)?)
    };
    if !real.starts_with(&root) || real.starts_with(root.join(".git")) {
        return Err(FileError::Outside);
    }
    Ok(real)
}

/// Read a text file: its content and hash.
pub fn read(root: &str, rel: &str) -> Result<(String, String), FileError> {
    let path = resolve(root, rel, true)?;
    let meta = std::fs::metadata(&path).map_err(|e| FileError::Io(e.to_string()))?;
    if !meta.is_file() {
        return Err(FileError::Unsupported("not a file".into()));
    }
    if meta.len() > MAX_FILE_BYTES as u64 {
        return Err(FileError::Unsupported("the file is over 2 MiB".into()));
    }
    let bytes = std::fs::read(&path).map_err(|e| FileError::Io(e.to_string()))?;
    let hash = content_hash(&bytes);
    let text = String::from_utf8(bytes)
        .map_err(|_| FileError::Unsupported("not a UTF-8 text file".into()))?;
    Ok((text, hash))
}

/// Write a text file, if it still has `expected_hash` (or doesn't exist and
/// `expected_hash` is empty). Returns the new hash.
pub fn write(
    root: &str,
    rel: &str,
    content: &str,
    expected_hash: &str,
) -> Result<String, FileError> {
    if content.len() > MAX_FILE_BYTES {
        return Err(FileError::Unsupported("the file is over 2 MiB".into()));
    }
    let path = resolve(root, rel, false)?;
    let current = match std::fs::read(&path) {
        Ok(bytes) => content_hash(&bytes),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => String::new(),
        Err(e) => return Err(FileError::Io(e.to_string())),
    };
    if current != expected_hash {
        return Err(FileError::Changed);
    }
    let tmp = path.with_extension(format!("switchyard-{}.tmp", std::process::id()));
    {
        let mut file = std::fs::File::create(&tmp).map_err(|e| FileError::Io(e.to_string()))?;
        file.write_all(content.as_bytes())
            .map_err(|e| FileError::Io(e.to_string()))?;
    }
    if let Ok(meta) = std::fs::metadata(&path) {
        let _ = std::fs::set_permissions(&tmp, meta.permissions());
    }
    std::fs::rename(&tmp, &path).map_err(|e| FileError::Io(e.to_string()))?;
    Ok(content_hash(content.as_bytes()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn escapes_should_be_refused() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().to_string_lossy().into_owned();
        assert_eq!(read(&root, "../x"), Err(FileError::Outside));
        assert_eq!(read(&root, ".git/config"), Err(FileError::Outside));
        assert_eq!(read(&root, "/etc/hosts"), Err(FileError::Outside));
    }

    #[test]
    fn a_stale_write_should_be_refused() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().to_string_lossy().into_owned();
        std::fs::write(dir.path().join("a.txt"), "one").unwrap();
        let (_, hash) = read(&root, "a.txt").unwrap();
        std::fs::write(dir.path().join("a.txt"), "two").unwrap();
        assert_eq!(
            write(&root, "a.txt", "three", &hash),
            Err(FileError::Changed)
        );
    }
}
