//! The native folder picker, for adding a project (spec 0007, AC-13). The
//! webview gets back only the path you chose; it never gets file access.

use tauri::AppHandle;
use tauri_plugin_dialog::DialogExt;

/// Show a folder picker; `None` when you cancel.
#[tauri::command]
pub async fn pick_folder(app: AppHandle, title: Option<String>) -> Result<Option<String>, String> {
    let mut dialog = app.dialog().file();
    if let Some(title) = title {
        dialog = dialog.set_title(title);
    }
    if let Some(home) = dirs::home_dir() {
        dialog = dialog.set_directory(home);
    }
    let chosen = tauri::async_runtime::spawn_blocking(move || dialog.blocking_pick_folder())
        .await
        .map_err(|e| e.to_string())?;
    Ok(chosen
        .and_then(|p| p.into_path().ok())
        .map(|p| p.to_string_lossy().into_owned()))
}

/// Open an https link in your browser (a pull request, a CI log; spec 0024).
/// Anything but a plain https URL is refused.
#[tauri::command]
pub fn open_external(url: String) -> Result<(), String> {
    let ok = url.starts_with("https://")
        && url.len() <= 4096
        && !url.chars().any(|c| c.is_control() || c.is_whitespace());
    if !ok {
        return Err("only https links open".into());
    }
    #[cfg(target_os = "macos")]
    let program = "/usr/bin/open";
    #[cfg(target_os = "linux")]
    let program = "xdg-open";
    #[cfg(target_os = "windows")]
    let program = "explorer";
    std::process::Command::new(program)
        .arg(&url)
        .spawn()
        .map(|_| ())
        .map_err(|e| e.to_string())
}
