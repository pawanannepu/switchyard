//! The macOS app menu: the default menu, with a Help submenu holding
//! **Detailed Logging** and **Export Diagnostics…** (spec 0005, AC-4, AC-10).
//! Labels are Rust strings, like the tray's, until feature 7's catalog.

use std::sync::Arc;

use tauri::menu::{CheckMenuItem, HELP_SUBMENU_ID, Menu, MenuEvent, MenuItem, MenuItemKind};
use tauri::{AppHandle, Manager, Runtime, Wry};

use crate::diagnostics::{self, Diagnostics};
use crate::engine::EngineLink;

const DETAILED: &str = "detailed_logging";
const EXPORT: &str = "export_diagnostics";

/// The Detailed Logging item, so its checkmark can follow the real state.
struct DetailedItem(CheckMenuItem<Wry>);

/// The default menu with the Help items appended.
pub fn build(app: &AppHandle) -> tauri::Result<Menu<Wry>> {
    let menu = Menu::default(app)?;
    let detailed =
        CheckMenuItem::with_id(app, DETAILED, "Detailed Logging", true, false, None::<&str>)?;
    let export = MenuItem::with_id(app, EXPORT, "Export Diagnostics…", true, None::<&str>)?;
    match menu.get(HELP_SUBMENU_ID) {
        Some(MenuItemKind::Submenu(help)) => {
            help.append(&detailed)?;
            help.append(&export)?;
        }
        _ => {
            let help = tauri::menu::Submenu::with_id_and_items(
                app,
                HELP_SUBMENU_ID,
                "Help",
                true,
                &[&detailed, &export],
            )?;
            menu.append(&help)?;
        }
    }
    app.manage(DetailedItem(detailed));
    Ok(menu)
}

/// Set the checkmark (always from a returned state, never from the click).
pub fn show_detailed<R: Runtime>(app: &AppHandle<R>, on: bool) {
    if let Some(item) = app.try_state::<DetailedItem>() {
        let _ = item.0.set_checked(on);
    }
}

/// Handle an app menu click.
pub fn on_event(app: &AppHandle, event: MenuEvent) {
    match event.id.as_ref() {
        DETAILED => {
            // The menu already flipped the checkmark; the wanted state is the opposite of the old one.
            let wanted = !sy_log::detailed();
            let app = app.clone();
            tauri::async_runtime::spawn(async move {
                let link = app
                    .try_state::<Arc<EngineLink>>()
                    .map(|l| Arc::clone(l.inner()));
                set_detailed(&app, link.as_deref(), wanted).await;
            });
        }
        EXPORT => {
            if let Some(diag) = app.try_state::<Arc<Diagnostics>>() {
                diagnostics::open_from_menu(app, &diag);
            }
        }
        _ => {}
    }
}

/// Apply Detailed logging to the host, and to the engine when connected.
/// Returns `(host detailed, engine applied)` and sets the checkmark from it.
pub async fn set_detailed(app: &AppHandle, link: Option<&EngineLink>, on: bool) -> (bool, bool) {
    let detailed = sy_log::set_detailed(on);
    let engine = match link {
        Some(link) => link.set_engine_detailed(on).await,
        None => None,
    };
    show_detailed(app, detailed);
    (detailed, engine == Some(on))
}
