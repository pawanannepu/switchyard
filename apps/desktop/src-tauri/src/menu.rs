//! The macOS menu bar (spec 0033): the standard menus, the app's own
//! commands, and **Detailed Logging** and **Export Diagnostics…** under Help
//! (spec 0005, AC-4, AC-10). The UI runs the commands, and says which ones it
//! can run now; the others are disabled. Labels are Rust strings, like the
//! tray's.

use std::sync::Arc;

use serde::Deserialize;
use sy_protocol::{HostCommand, HostCommandId as Id, methods, notification_line};
use tauri::menu::{
    AboutMetadata, CheckMenuItem, HELP_SUBMENU_ID, Menu, MenuEvent, MenuItem, PredefinedMenuItem,
    Submenu, WINDOW_SUBMENU_ID,
};
use tauri::{AppHandle, Manager, Runtime, State, Wry};

use crate::diagnostics::{self, Diagnostics};
use crate::engine::EngineLink;

const DETAILED: &str = "detailed_logging";
const EXPORT: &str = "export_diagnostics";

/// One line of a menu.
enum Row {
    /// A command the UI runs: its usual label and its keys. The page gets a
    /// key press first; the menu shows the keys, and catches what the page
    /// leaves (while you type, for some).
    Command(Id, &'static str, Option<&'static str>),
    /// An item macOS knows.
    System(fn(&AppHandle) -> tauri::Result<PredefinedMenuItem<Wry>>),
    /// A line between two groups.
    Line,
}

use Row::{Command, Line, System};

const APP: &[Row] = &[
    System(about),
    Line,
    Command(Id::Settings, "Settings…", Some("CmdOrCtrl+,")),
    Line,
    System(|app| PredefinedMenuItem::services(app, None)),
    Line,
    System(|app| PredefinedMenuItem::hide(app, None)),
    System(|app| PredefinedMenuItem::hide_others(app, None)),
    System(|app| PredefinedMenuItem::show_all(app, None)),
    Line,
    System(|app| PredefinedMenuItem::quit(app, None)),
];

const FILE: &[Row] = &[
    Command(Id::NewTask, "New Task…", Some("CmdOrCtrl+N")),
    Command(Id::AddProject, "Add Project…", Some("CmdOrCtrl+Shift+O")),
    Line,
    System(|app| PredefinedMenuItem::close_window(app, None)),
];

const EDIT: &[Row] = &[
    System(|app| PredefinedMenuItem::undo(app, None)),
    System(|app| PredefinedMenuItem::redo(app, None)),
    Line,
    System(|app| PredefinedMenuItem::cut(app, None)),
    System(|app| PredefinedMenuItem::copy(app, None)),
    System(|app| PredefinedMenuItem::paste(app, None)),
    System(|app| PredefinedMenuItem::select_all(app, None)),
    Line,
    Command(Id::Find, "Find in Terminal…", Some("CmdOrCtrl+F")),
];

const VIEW: &[Row] = &[
    Command(Id::Sidebar, "Hide Sidebar", Some("CmdOrCtrl+Ctrl+S")),
    Command(Id::Terminals, "Show Terminals", Some("CmdOrCtrl+Shift+V")),
    Line,
    System(|app| PredefinedMenuItem::fullscreen(app, None)),
];

const GO: &[Row] = &[
    Command(Id::Palette, "Command Palette…", Some("CmdOrCtrl+K")),
    Line,
    Command(Id::Board, "Board", None),
    Command(Id::Inbox, "Needs You", None),
    Command(Id::History, "History", None),
    Command(Id::Usage, "Usage", None),
    Command(Id::Agents, "Agents", None),
    Line,
    Command(
        Id::NextWorkspace,
        "Next Workspace",
        Some("CmdOrCtrl+Shift+]"),
    ),
    Command(
        Id::PreviousWorkspace,
        "Previous Workspace",
        Some("CmdOrCtrl+Shift+["),
    ),
];

const AGENT: &[Row] = &[
    Command(Id::Message, "Message the Agent", Some("CmdOrCtrl+L")),
    Command(Id::Terminal, "Type in the Terminal", Some("CmdOrCtrl+J")),
    Line,
    Command(Id::Interrupt, "Interrupt", Some("CmdOrCtrl+.")),
    Command(Id::Pause, "Pause", None),
    Command(Id::Stop, "Stop Agent", None),
    Command(Id::Resume, "Resume", None),
    Command(Id::Restart, "Restart", None),
    Line,
    Command(Id::OpenEditor, "Open in Editor", Some("CmdOrCtrl+O")),
    Command(
        Id::OpenTerminal,
        "Open in Terminal App",
        Some("CmdOrCtrl+Shift+T"),
    ),
    Line,
    Command(Id::Merge, "Merge…", Some("CmdOrCtrl+Shift+M")),
    Command(Id::Discard, "Discard…", None),
];

const WINDOW: &[Row] = &[
    System(|app| PredefinedMenuItem::minimize(app, None)),
    System(|app| PredefinedMenuItem::maximize(app, Some("Zoom"))),
];

const HELP: &[Row] = &[Command(Id::Shortcuts, "Keyboard Shortcuts", None), Line];

fn about(app: &AppHandle) -> tauri::Result<PredefinedMenuItem<Wry>> {
    let info = app.package_info();
    PredefinedMenuItem::about(
        app,
        None,
        Some(AboutMetadata {
            name: Some(info.name.clone()),
            version: Some(info.version.to_string()),
            ..AboutMetadata::default()
        }),
    )
}

/// The Detailed Logging item, so its checkmark can follow the real state.
struct DetailedItem(CheckMenuItem<Wry>);

/// The items the UI runs, with their usual labels.
pub struct Commands(Vec<(Id, &'static str, MenuItem<Wry>)>);

/// The menu's id of a command: its wire name.
fn item_id(id: Id) -> String {
    serde_json::to_value(id)
        .ok()
        .and_then(|v| v.as_str().map(str::to_owned))
        .unwrap_or_default()
}

fn command_of(item: &str) -> Option<Id> {
    serde_json::from_value(serde_json::Value::String(item.to_owned())).ok()
}

/// The whole menu bar.
pub fn build(app: &AppHandle) -> tauri::Result<Menu<Wry>> {
    let mut commands = Vec::new();
    let mut fill = |menu: Submenu<Wry>, rows: &[Row]| -> tauri::Result<Submenu<Wry>> {
        for row in rows {
            match row {
                Command(id, label, keys) => {
                    let item = MenuItem::with_id(app, item_id(*id), label, false, *keys)?;
                    menu.append(&item)?;
                    commands.push((*id, *label, item));
                }
                System(item) => menu.append(&item(app)?)?,
                Line => menu.append(&PredefinedMenuItem::separator(app)?)?,
            }
        }
        Ok(menu)
    };
    let titled = |title: &str| Submenu::new(app, title, true);
    let help = fill(Submenu::with_id(app, HELP_SUBMENU_ID, "Help", true)?, HELP)?;
    let detailed =
        CheckMenuItem::with_id(app, DETAILED, "Detailed Logging", true, false, None::<&str>)?;
    help.append(&detailed)?;
    help.append(&MenuItem::with_id(
        app,
        EXPORT,
        "Export Diagnostics…",
        true,
        None::<&str>,
    )?)?;
    let menu = Menu::with_items(
        app,
        &[
            &fill(titled(&app.package_info().name)?, APP)?,
            &fill(titled("File")?, FILE)?,
            &fill(titled("Edit")?, EDIT)?,
            &fill(titled("View")?, VIEW)?,
            &fill(titled("Go")?, GO)?,
            &fill(titled("Agent")?, AGENT)?,
            &fill(
                Submenu::with_id(app, WINDOW_SUBMENU_ID, "Window", true)?,
                WINDOW,
            )?,
            &help,
        ],
    )?;
    app.manage(DetailedItem(detailed));
    app.manage(Commands(commands));
    Ok(menu)
}

/// A command the UI can run now.
#[derive(Debug, Deserialize)]
pub struct Available {
    id: Id,
    /// What to call it now, when that isn't its usual label.
    title: Option<String>,
}

/// The UI says which commands it can run now. Everything else is disabled.
#[tauri::command]
#[allow(
    clippy::needless_pass_by_value,
    reason = "Tauri hands a command its arguments by value"
)]
pub fn menu_state(commands: State<'_, Commands>, available: Vec<Available>) {
    for (id, label, item) in &commands.0 {
        let now = available.iter().find(|a| a.id == *id);
        let title = now.and_then(|a| a.title.as_deref()).unwrap_or(label);
        if let Err(err) = item
            .set_text(title)
            .and_then(|()| item.set_enabled(now.is_some()))
        {
            tracing::warn!(err = %sy_log::chain(&err), "could not update the menu");
            return;
        }
    }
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
        item => {
            let (Some(id), Some(link)) = (command_of(item), app.try_state::<Arc<EngineLink>>())
            else {
                return;
            };
            crate::show_main_window(app);
            let line = notification_line(methods::HOST_COMMAND, &HostCommand { id });
            link.send_to_ui(line.trim_end().to_owned());
        }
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

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use super::*;

    const ALL: &[&[Row]] = &[APP, FILE, EDIT, VIEW, GO, AGENT, WINDOW, HELP];

    fn commands() -> impl Iterator<Item = (Id, &'static str, Option<&'static str>)> {
        ALL.iter()
            .flat_map(|rows| rows.iter())
            .filter_map(|row| match row {
                Command(id, label, keys) => Some((*id, *label, *keys)),
                _ => None,
            })
    }

    #[test]
    fn a_menu_item_should_stand_for_one_command() {
        let mut seen = HashSet::new();
        for (id, label, _) in commands() {
            let item = item_id(id);
            assert!(!item.is_empty(), "{label}");
            assert_eq!(command_of(&item), Some(id));
            assert!(seen.insert(item), "{label} is there twice");
        }
        assert_eq!(command_of(DETAILED), None);
        assert_eq!(command_of("open"), None);
    }

    #[test]
    fn no_two_items_should_share_their_keys() {
        // What the standard items take.
        let mut taken: HashSet<String> = ["Z", "Shift+Z", "X", "C", "V", "A", "W", "Q", "H", "M"]
            .iter()
            .map(|k| format!("CmdOrCtrl+{k}"))
            .collect();
        for (_, label, keys) in commands() {
            let Some(keys) = keys else { continue };
            let (modifiers, key) = keys.rsplit_once('+').unwrap();
            assert!(
                modifiers
                    .split('+')
                    .all(|m| matches!(m, "CmdOrCtrl" | "Shift" | "Ctrl")),
                "{label}: {keys}"
            );
            assert_eq!(key.chars().count(), 1, "{label}: {keys}");
            assert!(taken.insert(keys.to_owned()), "{label}: {keys} is taken");
        }
    }
}
