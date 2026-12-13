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

/// Open a link in your browser: a pull request, a CI log (spec 0024), or one
/// an agent printed (spec 0032). Anything but a plain http(s) URL is refused.
#[tauri::command]
pub fn open_external(url: String) -> Result<(), String> {
    if !is_web_link(&url) {
        return Err("only http and https links open".into());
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

fn is_web_link(url: &str) -> bool {
    let host = url
        .strip_prefix("https://")
        .or_else(|| url.strip_prefix("http://"));
    host.is_some_and(|h| !h.is_empty())
        && url.len() <= 4096
        && !url.chars().any(|c| c.is_control() || c.is_whitespace())
}

#[cfg(test)]
mod tests {
    use super::is_web_link;

    #[test]
    fn only_web_links_should_open() {
        for ok in ["https://github.com/a/b/pull/1", "http://localhost:5173/"] {
            assert!(is_web_link(ok), "{ok}");
        }
        for bad in [
            "file:///etc/passwd",
            "vscode://open",
            "-a Calculator",
            "https://",
            "https://a.b/ -a Calculator",
            "https://a.b/\n",
        ] {
            assert!(!is_web_link(bad), "{bad}");
        }
    }
}
