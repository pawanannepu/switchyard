//! The menu bar item: engine state, how many agents run and how many need you
//! (also beside its icon and on the Dock icon), open the window, quit.

use sy_protocol::{HostConnection, HostConnectionState};
use tauri::menu::{Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::TrayIconBuilder;
use tauri::{App, AppHandle, Manager, Wry};

const TRAY_ID: &str = "main";
const OPEN: &str = "open";
const QUIT: &str = "quit";

/// What the engine counts.
#[derive(Debug, Clone, Copy, Default)]
pub struct Counts {
    /// Live agents.
    pub running: u32,
    /// Workspaces that need you.
    pub needs_you: u32,
}

struct StatusItem(MenuItem<Wry>);

pub fn create(app: &mut App) -> tauri::Result<()> {
    let status = MenuItem::with_id(app, "status", "Engine: starting…", false, None::<&str>)?;
    let open = MenuItem::with_id(app, OPEN, "Open switchyard", true, None::<&str>)?;
    let quit = MenuItem::with_id(app, QUIT, "Quit switchyard", true, None::<&str>)?;
    let menu = Menu::with_items(
        app,
        &[&status, &PredefinedMenuItem::separator(app)?, &open, &quit],
    )?;

    let mut builder = TrayIconBuilder::with_id(TRAY_ID)
        .tooltip("switchyard")
        .menu(&menu)
        .show_menu_on_left_click(true)
        .on_menu_event(|app, event| match event.id.as_ref() {
            OPEN => crate::show_main_window(app),
            QUIT => crate::quit::request(app),
            _ => {}
        });
    if cfg!(target_os = "macos") {
        // A template image: macOS draws it black or white to suit the menu bar.
        builder = builder
            .icon(tauri::include_image!("icons/tray.png"))
            .icon_as_template(true);
    } else if let Some(icon) = app.default_window_icon() {
        builder = builder.icon(icon.clone());
    }
    builder.build(app)?;
    app.manage(StatusItem(status));
    Ok(())
}

fn describe(status: &HostConnection, counts: Counts) -> String {
    match status.state {
        HostConnectionState::Connecting => "Engine: starting…".into(),
        HostConnectionState::Connected => {
            let agents = match counts.running {
                0 => "No agents running".to_owned(),
                1 => "1 agent running".to_owned(),
                n => format!("{n} agents running"),
            };
            match counts.needs_you {
                0 => agents,
                1 => format!("1 needs you · {agents}"),
                n => format!("{n} need you · {agents}"),
            }
        }
        HostConnectionState::Stopped => "Engine stopped".into(),
        HostConnectionState::Failed => "Engine didn't start".into(),
        HostConnectionState::Incompatible => "Engine needs a restart".into(),
    }
}

pub fn show_status(app: &AppHandle, status: &HostConnection, counts: Counts) {
    let text = describe(status, counts);
    let waiting = (status.state == HostConnectionState::Connected && counts.needs_you > 0)
        .then_some(counts.needs_you);
    if let Some(item) = app.try_state::<StatusItem>() {
        let _ = item.0.set_text(&text);
    }
    if let Some(tray) = app.tray_by_id(TRAY_ID) {
        let _ = tray.set_tooltip(Some(format!("switchyard · {text}")));
        let _ = tray.set_title(waiting.map(|n| n.to_string()));
    }
    if let Some(window) = app.get_webview_window(crate::MAIN_WINDOW) {
        let _ = window.set_badge_count(waiting.map(i64::from));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_status_line_should_lead_with_who_needs_you() {
        let status = HostConnection {
            state: HostConnectionState::Connected,
            hello: None,
            message: None,
            logs_dir: None,
        };
        let line = |running, needs_you| describe(&status, Counts { running, needs_you });
        assert_eq!(line(0, 0), "No agents running");
        assert_eq!(line(5, 0), "5 agents running");
        assert_eq!(line(5, 1), "1 needs you · 5 agents running");
        assert_eq!(line(1, 2), "2 need you · 1 agent running");
    }
}
