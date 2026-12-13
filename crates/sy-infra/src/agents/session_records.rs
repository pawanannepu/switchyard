//! The records agents keep of their sessions (spec 0023): JSON lines files in
//! the agent's own folder. Only ever read.

use std::fs::File;
use std::io::{BufRead, BufReader, Error, ErrorKind, Read, Result};
use std::path::{Path, PathBuf};

use sy_adapter_api::SessionRecord;
use sy_core::agents::ports::SessionRecords;

/// A longer line (an image, say) is skipped.
const MAX_LINE: u64 = 32 * 1024 * 1024;
/// How deep a folder of subagents may go, and most files in it.
const MAX_DEPTH: usize = 4;
const MAX_FILES: usize = 2000;

/// Reads them from disk.
#[derive(Debug, Default, Clone, Copy)]
pub struct FsSessionRecords;

fn is_record(path: &Path) -> bool {
    path.extension().is_some_and(|e| e == "jsonl")
}

fn lines(path: &Path, each: &mut dyn FnMut(&str)) -> Result<()> {
    if !path.is_absolute() || !is_record(path) || !path.metadata()?.is_file() {
        return Err(Error::new(ErrorKind::InvalidInput, "not a session record"));
    }
    let mut file = BufReader::new(File::open(path)?);
    let mut line = Vec::new();
    loop {
        line.clear();
        if file.by_ref().take(MAX_LINE).read_until(b'\n', &mut line)? == 0 {
            return Ok(());
        }
        // Cut short: too long, or still being written. Neither is JSON.
        if let Ok(text) = std::str::from_utf8(&line) {
            each(text.trim_end());
        }
    }
}

fn inside(folder: &Path, depth: usize, found: &mut Vec<PathBuf>) {
    let Ok(entries) = folder.read_dir() else {
        return;
    };
    for entry in entries.flatten() {
        // The type of the entry itself, so no link is followed.
        let Ok(kind) = entry.file_type() else {
            continue;
        };
        let path = entry.path();
        if kind.is_dir() && depth < MAX_DEPTH {
            inside(&path, depth + 1, found);
        } else if kind.is_file() && is_record(&path) && found.len() < MAX_FILES {
            found.push(path);
        }
    }
}

impl SessionRecords for FsSessionRecords {
    fn read(&self, record: &SessionRecord, each: &mut dyn FnMut(&str)) -> Result<()> {
        lines(Path::new(&record.file), each)?;
        let mut more = Vec::new();
        if let Some(folder) = &record.folder {
            inside(Path::new(folder), 1, &mut more);
        }
        for path in more {
            lines(&path, each)?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_record_should_include_its_subagents_and_nothing_else() {
        let dir = tempfile::tempdir().unwrap();
        let at = |name: &str| dir.path().join(name);
        std::fs::create_dir_all(at("s/subagents/deep")).unwrap();
        std::fs::write(at("s.jsonl"), "one\ntwo\nhalf").unwrap();
        std::fs::write(at("s/subagents/deep/a.jsonl"), "three\n").unwrap();
        std::fs::write(at("s/subagents/notes.txt"), "secret\n").unwrap();
        std::os::unix::fs::symlink(at("s/subagents/notes.txt"), at("s/subagents/link.jsonl"))
            .unwrap();
        let read = |file: &str| {
            let mut seen = Vec::new();
            let record = SessionRecord {
                file: at(file).to_string_lossy().into_owned(),
                folder: Some(at("s").to_string_lossy().into_owned()),
            };
            FsSessionRecords
                .read(&record, &mut |l| seen.push(l.to_owned()))
                .map(|()| seen)
                .ok()
        };
        assert_eq!(
            read("s.jsonl"),
            Some(["one", "two", "half", "three"].map(str::to_owned).into())
        );
        assert_eq!(
            (read("missing.jsonl"), read("s/subagents/notes.txt")),
            (None, None)
        );
    }
}
