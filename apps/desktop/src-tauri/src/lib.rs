//! The app host: a thin client with no business logic.
//!
//! It owns the window, the menu bar item and (later) OS notifications, starts
//! the engine when it isn't running, holds one engine connection, and relays
//! frames between the webview and the engine. Closing the window only hides
//! it; the engine and its agents keep running.

mod clock;
mod diagnostics;
mod engine;
mod launcher;
mod logging;
mod menu;
mod notify;
mod pick;
mod quit;
mod tray;
mod update;
mod window;

use std::sync::Arc;

use sy_client::EnginePaths;
use tauri::webview::PageLoadEvent;
use tauri::{Manager, RunEvent, WindowEvent};

/// The label of the app's one window.
pub const MAIN_WINDOW: &str = "main";

/// Why the app could not start.
#[derive(Debug)]
pub enum RunError {
    /// The engine paths could not be resolved or created.
    Paths(sy_client::paths::PathError),
    /// Tauri failed to build or run the app.
    Tauri(tauri::Error),
}

impl std::fmt::Display for RunError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            RunError::Paths(e) => write!(f, "{e}"),
            RunError::Tauri(e) => write!(f, "{e}"),
        }
    }
}

impl std::error::Error for RunError {}

/// Show and focus the main window (from the menu bar item or the Dock).
pub fn show_main_window(app: &tauri::AppHandle) {
    if let Some(window) = app.get_webview_window(MAIN_WINDOW) {
        let _ = window.show();
        let _ = window.unminimize();
        let _ = window.set_focus();
    }
}

/// After a recent notification, activating the app opens its workspace (spec 0009, AC-4).
fn open_notified_workspace(app: &tauri::AppHandle) {
    let (Some(notifier), Some(link)) = (
        app.try_state::<Arc<notify::Notifier>>(),
        app.try_state::<Arc<engine::EngineLink>>(),
    ) else {
        return;
    };
    if let Some(id) = notifier.take_navigation() {
        link.send_to_ui(notify::Notifier::navigate_line(id));
    }
}

/// The generated app context. Tauri's macro expands to an `eprintln!`, which
/// the workspace bans elsewhere (spec 0005, AC-20).
#[allow(clippy::disallowed_macros, reason = "inside tauri::generate_context!")]
fn context() -> tauri::Context<tauri::Wry> {
    tauri::generate_context!()
}

/// Start the app and block until it quits.
#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() -> Result<(), RunError> {
    let paths = EnginePaths::resolve().map_err(RunError::Paths)?;
    paths.ensure_dirs().map_err(RunError::Paths)?;
    let _log_guard = logging::init(&paths.logs_dir);
    let place = window::Memory::new(&paths);
    let link = Arc::new(engine::EngineLink::new(paths));
    let clock: Arc<dyn clock::Clock> = Arc::new(clock::SystemClock);
    let diag = Arc::new(diagnostics::Diagnostics::new(Arc::clone(&clock)));
    let ui_log = Arc::new(logging::UiLog::new(clock));
    let notifier = notify::Notifier::new();

    let app = tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_notification::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .manage(Arc::clone(&link))
        .manage(Arc::clone(&notifier))
        .manage(Arc::clone(&diag))
        .manage(ui_log)
        .manage(place)
        .menu(menu::build)
        .on_menu_event(menu::on_event)
        .invoke_handler(tauri::generate_handler![
            engine::engine_subscribe,
            engine::engine_send,
            engine::engine_restart,
            logging::log_ui,
            logging::log_set_detailed,
            diagnostics::diagnostics_take_request,
            diagnostics::diagnostics_prepare,
            diagnostics::diagnostics_read,
            diagnostics::diagnostics_save,
            diagnostics::diagnostics_reveal,
            diagnostics::diagnostics_discard,
            pick::pick_folder,
            pick::open_external,
            notify::focus_workspace,
            menu::menu_state,
            update::update_check,
            update::update_install,
            update::update_restart
        ])
        .on_page_load(|webview, page| {
            if page.event() == PageLoadEvent::Finished {
                window::reveal(webview.app_handle());
            }
        })
        .setup(move |app| {
            window::restore(app.handle());
            update::on_start(&link);
            tray::create(app)?;
            notify::request_permission(app.handle());
            {
                let (notifier, handle) = (Arc::clone(&notifier), app.handle().clone());
                let counts = Arc::downgrade(&link);
                link.set_tap(Arc::new(move |line: &str| {
                    if let Some(link) = counts.upgrade() {
                        link.on_line(line);
                    }
                    notifier.on_line(&handle, line);
                }));
            }
            diagnostics::spawn_expiry(diag);
            link.connect(app.handle().clone());
            Ok(())
        })
        .on_window_event(|window, event| match event {
            WindowEvent::CloseRequested { api, .. } => {
                // Closing the window never stops the engine or its agents.
                api.prevent_close();
                window::remember(window.app_handle());
                let _ = window.hide();
            }
            WindowEvent::Focused(focused) => {
                let app = window.app_handle();
                if !focused {
                    window::remember(app);
                }
                if let Some(notifier) = app.try_state::<Arc<notify::Notifier>>() {
                    notifier.set_window_focused(*focused);
                    if *focused {
                        open_notified_workspace(app);
                    }
                }
            }
            _ => {}
        })
        .build(context())
        .map_err(RunError::Tauri)?;

    app.run(|app, event| match event {
        RunEvent::ExitRequested { api, .. } => {
            window::remember(app);
            quit::on_exit_requested(app, &api);
        }
        #[cfg(target_os = "macos")]
        RunEvent::Reopen { .. } => {
            show_main_window(app);
            open_notified_workspace(app);
        }
        _ => {}
    });
    Ok(())
}
