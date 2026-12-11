//! The diagnostics bundle (spec 0005): prepared in host memory from the log
//! files plus an optional engine snapshot, previewed as redacted text pages,
//! and saved as a zip only to a path you pick. Nothing is sent anywhere.

pub mod bundle;
pub mod identity;

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, SystemTime};

use serde::Serialize;
use sy_client::EnginePaths;
use sy_protocol::HostConnectionState;
use tauri::{AppHandle, Emitter, State};
use tauri_plugin_dialog::DialogExt;

use crate::clock::Clock;
use crate::engine::EngineLink;
use bundle::{BuildInput, EngineFacts, StagedBundle};
use identity::{Identity, run_with_timeout};

/// A staged bundle no one read or saved for this long is dropped (AC-18).
pub const EXPIRY: Duration = Duration::from_secs(30 * 60);
/// The host event the Help menu sends to open the export dialog.
pub const OPEN_EVENT: &str = "diagnostics:open";

/// The host's one staged bundle, the paths saved this session, and the
/// menu's pending open request.
pub struct Diagnostics {
    /// One mutex: a save, a read, a prepare and an expiry never overlap.
    staged: Mutex<Option<StagedBundle>>,
    saved: Mutex<Vec<PathBuf>>,
    export_requested: AtomicBool,
    clock: Arc<dyn Clock>,
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Diagnostics {
    pub fn new(clock: Arc<dyn Clock>) -> Self {
        Self {
            staged: Mutex::new(None),
            saved: Mutex::new(Vec::new()),
            export_requested: AtomicBool::new(false),
            clock,
        }
    }

    /// The menu asked for the dialog before (or while) the UI loaded.
    pub fn request_export(&self) {
        self.export_requested.store(true, Ordering::Release);
    }

    /// Drop the staged bundle if it sat untouched past [`EXPIRY`].
    pub fn expire(&self) {
        let now = self.clock.now();
        let mut staged = lock(&self.staged);
        if staged
            .as_ref()
            .is_some_and(|b| now.duration_since(b.last_touched) >= EXPIRY)
        {
            tracing::debug!("staged diagnostics bundle expired");
            *staged = None;
        }
    }

    /// Run `f` on the staged bundle `id`, touching it, or `stale`.
    fn with<T>(
        &self,
        id: &str,
        f: impl FnOnce(&mut StagedBundle) -> Result<T, String>,
    ) -> Result<T, String> {
        self.expire();
        let now = self.clock.now();
        let mut staged = lock(&self.staged);
        match staged.as_mut() {
            Some(bundle) if bundle.id == id => {
                bundle.last_touched = now;
                let out = f(bundle);
                bundle.last_touched = self.clock.now();
                out
            }
            _ => Err("stale".into()),
        }
    }

    fn stage(&self, bundle: StagedBundle) {
        *lock(&self.staged) = Some(bundle);
    }

    fn discard(&self, id: &str) {
        let mut staged = lock(&self.staged);
        if staged.as_ref().is_some_and(|b| b.id == id) {
            *staged = None;
        }
    }
}

/// `engine` in the prepare answer.
#[derive(Debug, Serialize)]
pub struct EngineSummary {
    included: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    reason: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct FileSummary {
    path: String,
    /// The redacted size.
    bytes: usize,
    fixed: bool,
}

#[derive(Debug, Serialize)]
pub struct LeftOut {
    name: String,
    /// The size on disk.
    bytes: u64,
}

/// `diagnostics_prepare`'s answer.
#[derive(Debug, Serialize)]
pub struct Prepared {
    request_id: String,
    id: String,
    created_at: String,
    engine: EngineSummary,
    files: Vec<FileSummary>,
    left_out: Vec<LeftOut>,
    skipped: Vec<String>,
}

fn summary(b: &StagedBundle) -> Prepared {
    Prepared {
        request_id: b.request_id.clone(),
        id: b.id.clone(),
        created_at: sy_log::format_utc(b.created_at, false),
        engine: match &b.engine {
            EngineFacts::Included => EngineSummary {
                included: true,
                reason: None,
            },
            EngineFacts::Unavailable { reason } => EngineSummary {
                included: false,
                reason: Some(reason.clone()),
            },
        },
        files: b
            .files
            .iter()
            .map(|f| FileSummary {
                path: f.path.clone(),
                bytes: f.text.len(),
                fixed: f.fixed,
            })
            .collect(),
        left_out: b
            .readme
            .left_out
            .iter()
            .map(|(name, bytes)| LeftOut {
                name: name.clone(),
                bytes: *bytes,
            })
            .collect(),
        skipped: b.readme.skipped.clone(),
    }
}

fn random_id() -> String {
    let mut bytes = [0_u8; 16];
    let _ = getrandom::fill(&mut bytes);
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// `system.json` (spec 0005, *Value sourcing*), before masking.
fn system_json(
    app_version: &str,
    paths: &EnginePaths,
    engine_connected: bool,
    created_at: SystemTime,
) -> serde_json::Value {
    serde_json::json!({
        "app_version": app_version,
        "os_version": run_with_timeout("sw_vers", &["-productVersion"]),
        "os_build": run_with_timeout("sw_vers", &["-buildVersion"]),
        "arch": std::env::consts::ARCH,
        "data_dir": paths.data_dir.display().to_string(),
        "logs_dir": paths.logs_dir.display().to_string(),
        "data_dir_free_bytes": free_bytes(&paths.data_dir),
        "engine_connected": engine_connected,
        "detailed_logging": sy_log::detailed(),
        "created_at": sy_log::format_utc(created_at, false),
    })
}

#[cfg(unix)]
fn free_bytes(dir: &Path) -> Option<u64> {
    let s = rustix::fs::statvfs(dir).ok()?;
    Some(s.f_bavail.saturating_mul(s.f_frsize))
}

#[cfg(not(unix))]
fn free_bytes(_dir: &Path) -> Option<u64> {
    None
}

/// Read and clear the menu's open request (AC-10).
#[tauri::command]
pub fn diagnostics_take_request(diag: State<'_, Arc<Diagnostics>>) -> serde_json::Value {
    serde_json::json!({ "requested": diag.export_requested.swap(false, Ordering::AcqRel) })
}

/// Prepare a bundle, replacing any staged one (AC-11 to AC-14, AC-17).
#[tauri::command]
pub async fn diagnostics_prepare(
    app: AppHandle,
    link: State<'_, Arc<EngineLink>>,
    diag: State<'_, Arc<Diagnostics>>,
    request_id: String,
) -> Result<Prepared, String> {
    let created_at = SystemTime::now();
    let engine = link.diagnostics_snapshot().await;
    let connected = link.status().state == HostConnectionState::Connected;
    let paths = link.paths().clone();
    let app_version = app.package_info().version.to_string();
    let now = diag.clock.now();
    let built = tauri::async_runtime::spawn_blocking(move || {
        let system = system_json(&app_version, &paths, connected, created_at);
        bundle::build(BuildInput {
            logs_dir: &paths.logs_dir,
            identity: Identity::detect(),
            created_at,
            app_version,
            system,
            engine,
            request_id,
            id: random_id(),
            now,
            log_budget: bundle::LOG_BUDGET,
        })
    })
    .await
    .map_err(|e| format!("logs_unreadable: {e}"))?
    .map_err(|_| "logs_unreadable".to_owned())?;
    let answer = summary(&built);
    tracing::info!(
        count = answer.files.len(),
        included = answer.engine.included,
        "diagnostics bundle prepared"
    );
    diag.stage(built);
    Ok(answer)
}

/// One page of a staged file's redacted text (AC-15).
#[tauri::command]
pub fn diagnostics_read(
    diag: State<'_, Arc<Diagnostics>>,
    id: String,
    path: String,
    offset: usize,
) -> Result<bundle::Page, String> {
    diag.with(&id, |b| {
        let file = b.file(&path).ok_or("not_found")?;
        bundle::page(&file.text, offset).ok_or_else(|| "bad_offset".into())
    })
}

/// `name` with `.zip` added when it has no `.zip` extension (AC-16).
fn with_zip_extension(path: PathBuf) -> PathBuf {
    let is_zip = path
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("zip"));
    if is_zip {
        path
    } else {
        PathBuf::from(format!("{}.zip", path.display()))
    }
}

#[derive(Debug, Serialize)]
pub struct Saved {
    saved: Option<String>,
}

/// Ask where to save, then write the zip there (AC-16).
#[tauri::command]
pub async fn diagnostics_save(
    app: AppHandle,
    diag: State<'_, Arc<Diagnostics>>,
    id: String,
    exclude: Vec<String>,
) -> Result<Saved, String> {
    let default_name = diag.with(&id, |b| {
        if exclude.iter().any(|p| b.file(p).is_some_and(|f| f.fixed)) {
            return Err("fixed_excluded".into());
        }
        Ok(format!(
            "switchyard-diagnostics-{}.zip",
            sy_log::format_utc(b.created_at, true)
        ))
    })?;
    let dialog = app.dialog().file().set_file_name(default_name);
    let dialog = match dirs::download_dir() {
        Some(dir) => dialog.set_directory(dir),
        None => dialog,
    };
    let chosen = tauri::async_runtime::spawn_blocking(move || dialog.blocking_save_file())
        .await
        .map_err(|e| format!("write_failed: {e}"))?;
    let Some(chosen) = chosen.and_then(|p| p.into_path().ok()) else {
        return Ok(Saved { saved: None });
    };
    let target = with_zip_extension(chosen);
    let diag = Arc::clone(diag.inner());
    let written = target.clone();
    tauri::async_runtime::spawn_blocking(move || {
        diag.with(&id, |b| {
            bundle::write_zip(b, &exclude, &written).map_err(|e| {
                format!(
                    "write_failed: {}",
                    sy_log::scrub(&sy_log::chain(&e).to_string()).text
                )
            })
        })?;
        lock(&diag.saved).push(written);
        Ok::<_, String>(())
    })
    .await
    .map_err(|e| format!("write_failed: {e}"))??;
    tracing::info!("diagnostics bundle saved");
    Ok(Saved {
        saved: Some(target.display().to_string()),
    })
}

/// Show a bundle saved this session in Finder (`open -R`).
#[tauri::command]
pub fn diagnostics_reveal(diag: State<'_, Arc<Diagnostics>>, path: String) -> Result<(), String> {
    let path = PathBuf::from(path);
    if !lock(&diag.saved).contains(&path) {
        return Err("reveal_failed".into());
    }
    let status = std::process::Command::new("open")
        .arg("-R")
        .arg(&path)
        .status();
    match status {
        Ok(s) if s.success() => Ok(()),
        _ => Err("reveal_failed".into()),
    }
}

/// Drop the staged bundle `id` (the dialog closed, or a newer prepare won).
#[tauri::command]
pub fn diagnostics_discard(diag: State<'_, Arc<Diagnostics>>, id: String) {
    diag.discard(&id);
}

/// Open the export dialog from the Help menu: show the window, remember the
/// request for a UI that hasn't loaded yet, then tell the UI.
pub fn open_from_menu(app: &AppHandle, diag: &Diagnostics) {
    crate::show_main_window(app);
    diag.request_export();
    let _ = app.emit(OPEN_EVENT, ());
}

/// Drop an expired bundle once a minute, so it doesn't stay in memory.
pub fn spawn_expiry(diag: Arc<Diagnostics>) {
    tauri::async_runtime::spawn(async move {
        let mut tick = tokio::time::interval(Duration::from_secs(60));
        loop {
            tick.tick().await;
            diag.expire();
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::clock::TestClock;

    #[test]
    fn capability_should_let_the_ui_listen_for_diagnostics_open() {
        // The UI listens for `diagnostics:open` (AC-10). Without these two, a
        // menu click made after the UI loaded never reaches the dialog.
        let cap: serde_json::Value =
            serde_json::from_str(include_str!("../../capabilities/default.json")).unwrap();
        let granted: Vec<&str> = cap["permissions"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(serde_json::Value::as_str)
            .collect();
        for needed in ["core:event:allow-listen", "core:event:allow-unlisten"] {
            assert!(granted.contains(&needed), "missing {needed}");
        }
        assert!(
            !granted.contains(&"core:event:allow-emit"),
            "the UI never emits"
        );
    }

    fn staged(diag: &Diagnostics, id: &str) {
        let dir = tempfile::tempdir().unwrap();
        let b = bundle::build(BuildInput {
            logs_dir: dir.path(),
            identity: Identity::default(),
            created_at: SystemTime::UNIX_EPOCH,
            app_version: "0".into(),
            system: serde_json::json!({}),
            engine: Err("not running".into()),
            request_id: "r".into(),
            id: id.into(),
            now: diag.clock.now(),
            log_budget: bundle::LOG_BUDGET,
        })
        .unwrap();
        diag.stage(b);
    }

    #[test]
    fn untouched_bundle_should_be_stale_after_30_minutes() {
        let clock = Arc::new(TestClock::new());
        let diag = Diagnostics::new(clock.clone());
        staged(&diag, "a");
        clock.advance(Duration::from_secs(29 * 60));
        assert!(diag.with("a", |_| Ok(())).is_ok());
        clock.advance(Duration::from_secs(29 * 60));
        assert!(diag.with("a", |_| Ok(())).is_ok(), "a read is a touch");
        clock.advance(EXPIRY);
        assert_eq!(diag.with("a", |_| Ok(())), Err("stale".to_owned()));
    }

    #[test]
    fn second_prepare_should_make_the_first_id_stale() {
        let diag = Diagnostics::new(Arc::new(TestClock::new()));
        staged(&diag, "a");
        staged(&diag, "b");
        assert_eq!(diag.with("a", |_| Ok(())), Err("stale".to_owned()));
        assert!(diag.with("b", |_| Ok(())).is_ok());
    }

    #[test]
    fn discard_should_drop_only_its_own_bundle() {
        let diag = Diagnostics::new(Arc::new(TestClock::new()));
        staged(&diag, "a");
        diag.discard("other");
        assert!(diag.with("a", |_| Ok(())).is_ok());
        diag.discard("a");
        assert!(diag.with("a", |_| Ok(())).is_err());
    }

    #[test]
    fn take_request_should_read_and_clear_the_flag() {
        let diag = Diagnostics::new(Arc::new(TestClock::new()));
        diag.request_export();
        assert!(diag.export_requested.swap(false, Ordering::AcqRel));
        assert!(!diag.export_requested.load(Ordering::Acquire));
    }

    #[test]
    fn zip_extension_should_be_added_only_when_missing() {
        assert_eq!(with_zip_extension("/x/a".into()), PathBuf::from("/x/a.zip"));
        assert_eq!(
            with_zip_extension("/x/a.ZIP".into()),
            PathBuf::from("/x/a.ZIP")
        );
    }
}
