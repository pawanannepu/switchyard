//! Builds a diagnostics bundle in memory from the log files (spec 0005,
//! AC-11 to AC-17), pages its text for the preview, and writes it as a zip.

use std::collections::BTreeMap;
use std::fs::OpenOptions;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::time::{Instant, SystemTime};

use serde::Serialize;
use sy_log::MaskCounts;

use super::identity::Identity;

/// All of `logs/` together, after redaction (AC-13).
pub const LOG_BUDGET: usize = 20 * 1024 * 1024;
/// One preview page of redacted text (AC-15).
pub const PAGE_BYTES: usize = 262_144;
/// The first line of a log file cut to its newest events.
const CUT_MARKER: &str = "[earlier lines left out]\n";

/// Every log file a bundle may hold; nothing else in the logs dir is read.
pub const LOG_NAMES: &[&str] = &[
    "engine.log",
    "engine.log.1",
    "engine.log.2",
    "engine.log.3",
    "engine.log.4",
    "engine.log.5",
    "app.log",
    "app.log.1",
    "app.log.2",
    "app.log.3",
    "app.log.4",
    "app.log.5",
    "engine.stderr.log",
    "engine.stderr.log.1",
];

/// The fixed explanation every README ends with (AC-17).
const README_PARAGRAPH: &str = "\
This bundle never holds run output, prompts, environment values, Keychain
values or the database. Secrets were masked by pattern, and your home folder,
username and host names were masked too. Repo paths and branch names stay
readable. Nothing was sent anywhere: you decide whether to share this file.
";

/// What a staged file is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum FileKind {
    /// `README.txt`.
    Readme,
    /// `system.json`.
    System,
    /// `engine.json`.
    Engine,
    /// A log under `logs/`.
    Log,
}

/// One file of a staged bundle: its redacted text.
#[derive(Debug, Clone)]
pub struct StagedFile {
    /// The path in the zip (`logs/engine.log.1`).
    pub path: String,
    pub kind: FileKind,
    /// Redacted UTF-8 text.
    pub text: String,
    /// `README.txt` and `system.json`: always saved.
    pub fixed: bool,
}

/// Whether the engine's snapshot made it into the bundle.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EngineFacts {
    Included,
    Unavailable { reason: String },
}

/// What the README is rendered from, so a save can render it again with the
/// files you left out.
#[derive(Debug, Clone)]
pub struct ReadmeFacts {
    pub created_at: String,
    pub app_version: String,
    pub engine_version: Option<String>,
    pub engine_reason: Option<String>,
    /// Older logs the budget left out: name and size on disk.
    pub left_out: Vec<(String, u64)>,
    /// Files that disappeared or couldn't be read.
    pub skipped: Vec<String>,
    pub counts: BTreeMap<String, u32>,
}

/// A prepared bundle, in host memory only (AC-18).
#[derive(Debug, Clone)]
pub struct StagedBundle {
    pub id: String,
    pub request_id: String,
    pub created_at: SystemTime,
    pub engine: EngineFacts,
    pub files: Vec<StagedFile>,
    pub readme: ReadmeFacts,
    pub identity: Identity,
    pub last_touched: Instant,
}

/// What a prepare needs from the outside.
pub struct BuildInput<'a> {
    pub logs_dir: &'a Path,
    pub identity: Identity,
    pub created_at: SystemTime,
    pub app_version: String,
    /// `system.json`, before masking.
    pub system: serde_json::Value,
    /// The engine snapshot, or why there is none.
    pub engine: Result<serde_json::Value, String>,
    pub request_id: String,
    pub id: String,
    pub now: Instant,
    /// The `logs/` budget: [`LOG_BUDGET`] (tests scale it down).
    pub log_budget: usize,
}

/// The logs dir itself couldn't be listed.
#[derive(Debug)]
pub struct LogsUnreadable;

/// A present log file, before reading.
struct Candidate {
    name: &'static str,
    modified: SystemTime,
    len: u64,
}

/// Scrub then identity mask `text` one event at a time. Log files split at
/// lines starting with a timestamp; everything else line by line.
fn redact(text: &str, by_event: bool, identity: &Identity, counts: &mut MaskCounts) -> Vec<String> {
    let mut events: Vec<String> = Vec::new();
    for line in text.split_inclusive('\n') {
        match events.last_mut() {
            Some(event) if by_event && !starts_event(line) => event.push_str(line),
            _ => events.push(line.to_owned()),
        }
    }
    events
        .into_iter()
        .map(|event| {
            let scrubbed = sy_log::scrub(&event);
            for (kind, n) in &scrubbed.counts {
                *counts.entry(kind).or_default() += n;
            }
            identity.mask(&scrubbed.text, counts)
        })
        .collect()
}

/// A log event starts with `YYYY-MM-DDT`.
fn starts_event(line: &str) -> bool {
    let b = line.as_bytes();
    b.len() >= 11
        && b[..4].iter().all(u8::is_ascii_digit)
        && b[4] == b'-'
        && b[7] == b'-'
        && b[10] == b'T'
}

fn redact_whole(text: &str, identity: &Identity, counts: &mut MaskCounts) -> String {
    redact(text, false, identity, counts).concat()
}

/// Build a bundle (AC-11 to AC-14, AC-17). Blocking: run it off the main thread.
pub fn build(input: BuildInput<'_>) -> Result<StagedBundle, LogsUnreadable> {
    let listing = std::fs::read_dir(input.logs_dir).map_err(|_| LogsUnreadable)?;
    drop(listing);
    let mut counts = MaskCounts::new();
    let identity = &input.identity;

    let mut candidates: Vec<Candidate> = LOG_NAMES
        .iter()
        .filter_map(|&name| {
            let meta = std::fs::metadata(input.logs_dir.join(name)).ok()?;
            meta.is_file().then(|| Candidate {
                name,
                modified: meta.modified().unwrap_or(SystemTime::UNIX_EPOCH),
                len: meta.len(),
            })
        })
        .collect();
    // Newest first; ties broken by name, descending.
    candidates.sort_by(|a, b| b.modified.cmp(&a.modified).then(b.name.cmp(a.name)));

    let mut logs = Vec::new();
    let mut left_out = Vec::new();
    let mut skipped = Vec::new();
    let mut used = 0;
    let mut full = false;
    for c in candidates {
        if full {
            left_out.push((c.name.to_owned(), c.len));
            continue;
        }
        let Ok(bytes) = std::fs::read(input.logs_dir.join(c.name)) else {
            skipped.push(c.name.to_owned());
            continue;
        };
        let text = String::from_utf8_lossy(&bytes);
        let by_event = !c.name.starts_with("engine.stderr.log");
        let events = redact(&text, by_event, identity, &mut counts);
        let size: usize = events.iter().map(String::len).sum();
        if used + size <= input.log_budget {
            used += size;
            logs.push(log_file(c.name, events.concat()));
            continue;
        }
        // The first file that doesn't fit keeps its newest events (AC-13).
        full = true;
        let room = input.log_budget - used;
        let mut kept = Vec::new();
        let mut kept_bytes = CUT_MARKER.len();
        for event in events.iter().rev() {
            if kept_bytes + event.len() > room {
                break;
            }
            kept_bytes += event.len();
            kept.push(event.as_str());
        }
        if kept.is_empty() {
            left_out.push((c.name.to_owned(), c.len));
            continue;
        }
        kept.reverse();
        used += kept_bytes;
        logs.push(log_file(c.name, format!("{CUT_MARKER}{}", kept.concat())));
    }

    let pretty = |v: &serde_json::Value| {
        let mut text = serde_json::to_string_pretty(v).unwrap_or_default();
        text.push('\n');
        text
    };
    let system = redact_whole(&pretty(&input.system), identity, &mut counts);
    let (engine_file, engine, engine_version) = match &input.engine {
        Ok(snapshot) => (
            Some(redact_whole(&pretty(snapshot), identity, &mut counts)),
            EngineFacts::Included,
            snapshot["engine_version"].as_str().map(str::to_owned),
        ),
        Err(reason) => {
            let reason = redact_whole(reason, identity, &mut counts);
            (None, EngineFacts::Unavailable { reason }, None)
        }
    };

    let readme = ReadmeFacts {
        created_at: sy_log::format_utc(input.created_at, false),
        app_version: input.app_version,
        engine_version,
        engine_reason: match &engine {
            EngineFacts::Included => None,
            EngineFacts::Unavailable { reason } => Some(reason.clone()),
        },
        left_out,
        skipped,
        counts: counts.into_iter().map(|(k, v)| (k.to_owned(), v)).collect(),
    };
    let mut files = vec![
        StagedFile {
            path: "README.txt".into(),
            kind: FileKind::Readme,
            text: String::new(),
            fixed: true,
        },
        StagedFile {
            path: "system.json".into(),
            kind: FileKind::System,
            text: system,
            fixed: true,
        },
    ];
    if let Some(text) = engine_file {
        files.push(StagedFile {
            path: "engine.json".into(),
            kind: FileKind::Engine,
            text,
            fixed: false,
        });
    }
    files.extend(logs);
    let mut bundle = StagedBundle {
        id: input.id,
        request_id: input.request_id,
        created_at: input.created_at,
        engine,
        files,
        readme,
        identity: input.identity,
        last_touched: input.now,
    };
    let readme_text = bundle.render_readme(&[]);
    if let Some(readme) = bundle.files.first_mut() {
        readme.text = readme_text;
    }
    Ok(bundle)
}

fn log_file(name: &str, text: String) -> StagedFile {
    StagedFile {
        path: format!("logs/{name}"),
        kind: FileKind::Log,
        text,
        fixed: false,
    }
}

impl StagedBundle {
    /// The README for a save that leaves out `excluded` (AC-17), masked again.
    pub fn render_readme(&self, excluded: &[String]) -> String {
        let r = &self.readme;
        let mut t = String::new();
        t.push_str("switchyard diagnostics bundle\n\n");
        t.push_str(&format!("Made: {} (UTC)\n", r.created_at));
        t.push_str(&format!("App version: {}\n", r.app_version));
        t.push_str(&format!(
            "Engine version: {}\n",
            r.engine_version.as_deref().unwrap_or("unknown")
        ));
        if let Some(reason) = &r.engine_reason {
            t.push_str(&format!("Engine facts left out: {reason}\n"));
        }
        t.push_str("\nFiles:\n");
        for f in self.files.iter().filter(|f| f.kind != FileKind::Readme) {
            if !excluded.contains(&f.path) {
                t.push_str(&format!("  {} ({} bytes)\n", f.path, f.text.len()));
            }
        }
        if !excluded.is_empty() {
            t.push_str("\nFiles you left out:\n");
            for path in excluded {
                t.push_str(&format!("  {path}\n"));
            }
        }
        if !r.left_out.is_empty() {
            t.push_str("\nOlder logs left out to keep logs/ under 20 MiB:\n");
            for (name, bytes) in &r.left_out {
                t.push_str(&format!("  {name} ({bytes} bytes on disk)\n"));
            }
        }
        if !r.skipped.is_empty() {
            t.push_str("\nFiles that couldn't be read:\n");
            for name in &r.skipped {
                t.push_str(&format!("  {name}\n"));
            }
        }
        t.push_str("\nMasks made while building this bundle (counts, never values):\n");
        let mut kinds: BTreeMap<&str, u32> = ["home", "user", "host"].map(|k| (k, 0)).into();
        for (kind, n) in &r.counts {
            kinds.insert(kind, *n);
        }
        for (kind, n) in kinds {
            t.push_str(&format!("  {kind}: {n}\n"));
        }
        t.push_str("  (Log lines already masked when they were written aren't counted again.)\n\n");
        t.push_str(README_PARAGRAPH);
        let mut ignored = MaskCounts::new();
        redact_whole(&t, &self.identity, &mut ignored)
    }

    pub fn file(&self, path: &str) -> Option<&StagedFile> {
        self.files.iter().find(|f| f.path == path)
    }
}

/// One page of `text` from `offset` (AC-15).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Page {
    pub text: String,
    pub next_offset: Option<usize>,
    pub total_bytes: usize,
}

/// The page starting at `offset`, which must be 0 or a `next_offset` this
/// returned before. `None` for any other offset.
pub fn page(text: &str, offset: usize) -> Option<Page> {
    let mut start = 0;
    loop {
        if start == offset && (offset < text.len() || offset == 0) {
            let end = text.floor_char_boundary((start + PAGE_BYTES).min(text.len()));
            let end = if end == start { text.len() } else { end };
            return Some(Page {
                text: text.get(start..end)?.to_owned(),
                next_offset: (end < text.len()).then_some(end),
                total_bytes: text.len(),
            });
        }
        if start >= offset || start >= text.len() {
            return None;
        }
        let end = text.floor_char_boundary((start + PAGE_BYTES).min(text.len()));
        start = if end == start { text.len() } else { end };
    }
}

/// Write the bundle (without `excluded`) to `target` as a deflate zip: first
/// `<target>.partial` (mode `0600`), then a rename. Nothing is left on failure.
pub fn write_zip(bundle: &StagedBundle, excluded: &[String], target: &Path) -> io::Result<()> {
    let partial = PathBuf::from(format!("{}.partial", target.display()));
    let result =
        write_partial(bundle, excluded, &partial).and_then(|()| std::fs::rename(&partial, target));
    if result.is_err() {
        let _ = std::fs::remove_file(&partial);
    }
    result
}

fn write_partial(bundle: &StagedBundle, excluded: &[String], partial: &Path) -> io::Result<()> {
    let mut options = OpenOptions::new();
    options.write(true).create(true).truncate(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    let file = options.open(partial)?;
    let mut zip = zip::ZipWriter::new(file);
    let entry = zip::write::SimpleFileOptions::default()
        .compression_method(zip::CompressionMethod::Deflated)
        .unix_permissions(0o600);
    let readme = bundle.render_readme(excluded);
    for f in &bundle.files {
        if excluded.contains(&f.path) {
            continue;
        }
        zip.start_file(f.path.as_str(), entry)
            .map_err(io::Error::other)?;
        let text = if f.kind == FileKind::Readme {
            &readme
        } else {
            &f.text
        };
        zip.write_all(text.as_bytes())?;
    }
    zip.finish().map_err(io::Error::other)?.sync_all()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn input(dir: &Path, identity: Identity) -> BuildInput<'_> {
        BuildInput {
            logs_dir: dir,
            identity,
            created_at: SystemTime::UNIX_EPOCH,
            app_version: "0.1.0".into(),
            system: serde_json::json!({ "arch": "aarch64" }),
            engine: Err("not running".into()),
            request_id: "r1".into(),
            id: "b1".into(),
            now: Instant::now(),
            log_budget: LOG_BUDGET,
        }
    }

    /// A log of `bytes` made of 100 byte events.
    fn log_of(bytes: usize) -> String {
        let event = format!("2026-11-28T10:15:30.123Z  INFO x: {}\n", "y".repeat(65));
        assert_eq!(event.len(), 100);
        event.repeat(bytes / 100)
    }

    fn set_mtime(path: &Path, secs: u64) {
        let f = std::fs::File::options().append(true).open(path).unwrap();
        f.set_modified(SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(secs))
            .unwrap();
    }

    #[test]
    fn thirty_units_of_logs_should_fit_a_20_unit_budget_with_the_newest_whole_and_a_cut() {
        // The 30 MiB over 20 MiB case, scaled down 1024 times so a debug build runs it fast.
        let budget = LOG_BUDGET / 1024;
        let dir = tempfile::tempdir().unwrap();
        for (i, name) in ["engine.log", "engine.log.1", "engine.log.2"]
            .iter()
            .enumerate()
        {
            let path = dir.path().join(name);
            std::fs::write(&path, log_of(budget / 2 + 1000)).unwrap();
            set_mtime(&path, 1_000_000 - i as u64);
        }
        let bundle = build(BuildInput {
            log_budget: budget,
            ..input(dir.path(), Identity::default())
        })
        .unwrap();
        let logs: Vec<&StagedFile> = bundle
            .files
            .iter()
            .filter(|f| f.kind == FileKind::Log)
            .collect();
        let total: usize = logs.iter().map(|f| f.text.len()).sum();
        assert!(total <= budget && total > budget - 200, "{total}");
        assert_eq!(logs[0].path, "logs/engine.log");
        assert!(!logs[0].text.starts_with(CUT_MARKER));
        assert_eq!(logs[1].path, "logs/engine.log.1");
        assert!(logs[1].text.starts_with(CUT_MARKER));
        assert!(logs[1].text[CUT_MARKER.len()..].starts_with("2026-"));
        assert_eq!(
            bundle.readme.left_out,
            vec![("engine.log.2".to_owned(), 11_200)]
        );
        assert!(
            bundle
                .file("README.txt")
                .unwrap()
                .text
                .contains("engine.log.2 (11200 bytes on disk)")
        );
    }

    #[test]
    fn identity_and_old_unscrubbed_token_should_be_masked_and_counted() {
        let dir = tempfile::tempdir().unwrap();
        let token = format!("ghp_{}", "k3".repeat(18));
        std::fs::write(
            dir.path().join("app.log.3"),
            format!(
                "2026-01-01T00:00:00.000Z  WARN x: at /Users/bob/repo by bob on bobs-mac {token}\n"
            ),
        )
        .unwrap();
        let id = Identity::new(
            vec!["/Users/bob".into()],
            vec!["bob".into()],
            vec!["bobs-mac".into()],
        );
        let bundle = build(input(dir.path(), id)).unwrap();
        let text = &bundle.file("logs/app.log.3").unwrap().text;
        assert!(
            text.contains("at ~/repo by <user> on <host> [redacted:github_token]"),
            "{text}"
        );
        let readme = &bundle.file("README.txt").unwrap().text;
        assert!(
            readme.contains("github_token: 1")
                && readme.contains("home: 1")
                && readme.contains("user: 1")
        );
    }

    #[test]
    fn engine_down_should_leave_out_engine_json_and_say_why() {
        let dir = tempfile::tempdir().unwrap();
        let bundle = build(input(dir.path(), Identity::default())).unwrap();
        assert!(bundle.file("engine.json").is_none());
        assert_eq!(
            bundle.engine,
            EngineFacts::Unavailable {
                reason: "not running".into()
            }
        );
        assert!(
            bundle
                .file("README.txt")
                .unwrap()
                .text
                .contains("Engine facts left out: not running")
        );
    }

    #[test]
    fn files_outside_the_fixed_names_should_never_be_read() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("other.log"), "x\n").unwrap();
        std::fs::write(dir.path().join("engine.stderr.log"), "raw\n").unwrap();
        let bundle = build(input(dir.path(), Identity::default())).unwrap();
        let paths: Vec<&str> = bundle.files.iter().map(|f| f.path.as_str()).collect();
        assert_eq!(
            paths,
            ["README.txt", "system.json", "logs/engine.stderr.log"]
        );
    }

    #[test]
    fn missing_logs_dir_should_be_unreadable() {
        let dir = tempfile::tempdir().unwrap();
        assert!(build(input(&dir.path().join("nope"), Identity::default())).is_err());
    }

    #[test]
    fn pages_should_cover_the_text_on_char_boundaries_and_refuse_other_offsets() {
        let text = "é".repeat(PAGE_BYTES);
        let first = page(&text, 0).unwrap();
        let next = first.next_offset.unwrap();
        assert_eq!(next, PAGE_BYTES);
        let second = page(&text, next).unwrap();
        assert_eq!(second.next_offset, None);
        assert_eq!(first.text.len() + second.text.len(), text.len());
        assert!(page(&text, 1).is_none() && page(&text, text.len()).is_none());
        assert_eq!(page("", 0).unwrap().next_offset, None);
    }

    #[test]
    fn zip_should_leave_out_excluded_files_list_them_in_readme_and_be_0600() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(
            dir.path().join("app.log"),
            "2026-01-01T00:00:00.000Z  INFO a: b\n",
        )
        .unwrap();
        let bundle = build(input(dir.path(), Identity::default())).unwrap();
        let target = dir.path().join("out.zip");
        write_zip(&bundle, &["logs/app.log".into()], &target).unwrap();
        let mut zip = zip::ZipArchive::new(std::fs::File::open(&target).unwrap()).unwrap();
        let names: Vec<String> = (0..zip.len())
            .map(|i| zip.by_index(i).unwrap().name().unwrap().into_owned())
            .collect();
        assert_eq!(names, ["README.txt", "system.json"]);
        let mut readme = String::new();
        std::io::Read::read_to_string(&mut zip.by_name("README.txt").unwrap(), &mut readme)
            .unwrap();
        assert!(readme.contains("Files you left out:\n  logs/app.log"));
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(
                std::fs::metadata(&target).unwrap().permissions().mode() & 0o777,
                0o600
            );
        }
        assert!(!dir.path().join("out.zip.partial").exists());
    }

    #[test]
    fn failed_write_should_leave_no_partial_file() {
        let dir = tempfile::tempdir().unwrap();
        let bundle = build(input(dir.path(), Identity::default())).unwrap();
        let target = dir.path().join("missing-dir").join("out.zip");
        assert!(write_zip(&bundle, &[], &target).is_err());
        assert!(
            !dir.path()
                .join("missing-dir")
                .join("out.zip.partial")
                .exists()
        );
    }
}
