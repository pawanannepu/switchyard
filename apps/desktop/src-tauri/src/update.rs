//! Safe auto update (spec 0029): check, verify and install through Tauri's
//! updater (it refuses an update whose signature doesn't match the built in
//! public key), keep the previous bundle, and roll back an update that never
//! reaches its engine.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use serde::Serialize;
use tauri::{AppHandle, Emitter, State};
use tauri_plugin_updater::UpdaterExt;

use crate::engine::EngineLink;

const MARKER: &str = "update-pending.json";
const BACKUP_DIR: &str = "update-backup";
/// Starts without reaching the engine before the backup is restored.
const MAX_ATTEMPTS: u64 = 2;

/// An available update.
#[derive(Debug, Clone, Serialize)]
pub struct Available {
    version: String,
    date: Option<String>,
    notes: Option<String>,
}

/// The running `.app` bundle, from the executable's path.
fn bundle() -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?;
    let bundle = exe.parent()?.parent()?.parent()?.to_path_buf();
    (bundle.extension().is_some_and(|e| e == "app")).then_some(bundle)
}

fn copy_bundle(from: &Path, to: &Path) -> std::io::Result<()> {
    if to.exists() {
        std::fs::remove_dir_all(to)?;
    }
    if let Some(parent) = to.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let status = std::process::Command::new("/usr/bin/ditto")
        .arg(from)
        .arg(to)
        .status()?;
    if status.success() {
        Ok(())
    } else {
        Err(std::io::Error::other("ditto failed"))
    }
}

fn data_dir(link: &EngineLink) -> PathBuf {
    link.paths().data_dir.clone()
}

/// At startup: count this start of an updated app; restore the previous
/// bundle when it keeps failing to reach its engine (AC-3).
pub fn on_start(link: &EngineLink) {
    let dir = data_dir(link);
    let marker = dir.join(MARKER);
    let Ok(text) = std::fs::read_to_string(&marker) else {
        return;
    };
    let mut state: serde_json::Value = serde_json::from_str(&text).unwrap_or_default();
    let attempts = state
        .get("attempts")
        .and_then(serde_json::Value::as_u64)
        .unwrap_or(0)
        + 1;
    if attempts > MAX_ATTEMPTS {
        tracing::error!(
            attempts,
            "the update never reached its engine; restoring the previous version"
        );
        if let (Some(current), backup) = (bundle(), dir.join(BACKUP_DIR).join("switchyard.app"))
            && backup.is_dir()
            && copy_bundle(&backup, &current).is_ok()
        {
            let _ = std::fs::remove_file(&marker);
            let _ = std::process::Command::new("/usr/bin/open")
                .arg("-n")
                .arg(&current)
                .spawn();
            std::process::exit(0);
        }
        let _ = std::fs::remove_file(&marker);
        return;
    }
    state["attempts"] = attempts.into();
    let _ = std::fs::write(&marker, state.to_string());
}

/// The updated app reached its engine: the update is good (AC-3).
pub fn on_healthy(link: &EngineLink) {
    let dir = data_dir(link);
    if std::fs::remove_file(dir.join(MARKER)).is_ok() {
        let _ = std::fs::remove_dir_all(dir.join(BACKUP_DIR));
        tracing::info!("the update is healthy; removed the previous version's copy");
    }
}

#[tauri::command]
pub async fn update_check(app: AppHandle) -> Result<Option<Available>, String> {
    let update = app
        .updater()
        .map_err(|e| e.to_string())?
        .check()
        .await
        .map_err(|e| e.to_string())?;
    Ok(update.map(|u| Available {
        version: u.version.clone(),
        date: u.date.map(|d| d.to_string()),
        notes: u.body.clone(),
    }))
}

#[tauri::command]
pub async fn update_install(
    app: AppHandle,
    link: State<'_, Arc<EngineLink>>,
) -> Result<(), String> {
    let update = app
        .updater()
        .map_err(|e| e.to_string())?
        .check()
        .await
        .map_err(|e| e.to_string())?
        .ok_or_else(|| "no update is available".to_owned())?;
    let dir = data_dir(&link);
    let current = bundle();
    if let Some(current) = &current {
        let backup = dir.join(BACKUP_DIR).join("switchyard.app");
        let (from, to) = (current.clone(), backup.clone());
        tauri::async_runtime::spawn_blocking(move || copy_bundle(&from, &to))
            .await
            .map_err(|e| e.to_string())?
            .map_err(|e| format!("could not keep a copy of this version: {e}"))?;
    }
    let mut downloaded = 0_usize;
    let progress = app.clone();
    let result = update
        .download_and_install(
            move |chunk, total| {
                downloaded += chunk;
                let _ = progress.emit("update:progress", (downloaded, total));
            },
            || {},
        )
        .await;
    match result {
        Ok(()) => {
            let marker = serde_json::json!({ "to": update.version, "attempts": 0 });
            std::fs::write(dir.join(MARKER), marker.to_string()).map_err(|e| e.to_string())?;
            tracing::info!(version = %update.version, "update installed; restart to use it");
            Ok(())
        }
        Err(err) => {
            // Put the previous version back if the install left no app.
            if let Some(current) = &current
                && !current.join("Contents/Info.plist").is_file()
            {
                let _ = copy_bundle(&dir.join(BACKUP_DIR).join("switchyard.app"), current);
            }
            Err(format!("the update could not be installed: {err}"))
        }
    }
}

/// Restart into the installed update. Refuses while agents run unless
/// forced; agents keep running in the engine either way.
#[tauri::command]
pub async fn update_restart(
    app: AppHandle,
    link: State<'_, Arc<EngineLink>>,
    force: bool,
) -> Result<(), String> {
    let running = link.refresh_running_agents(&app).await;
    if running > 0 && !force {
        return Err(format!("agents_running:{running}"));
    }
    app.restart();
}
