//! Where the main window is (spec 0033): the place and size it had last time,
//! kept in `window.json` in the data dir, as long as a screen still shows it
//! there. It stays hidden until the page is drawn, so it never opens blank.

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, PoisonError};
use std::time::Duration;

use serde::{Deserialize, Serialize};
use sy_client::EnginePaths;
use tauri::{AppHandle, LogicalPosition, LogicalSize, Manager, WebviewWindow};

use crate::MAIN_WINDOW;

/// The window opens after this long, whatever the page does.
const PAGE_TIMEOUT: Duration = Duration::from_secs(3);
/// The smallest size it can have, as in `tauri.conf.json`.
const LEAST: (f64, f64) = (760.0, 480.0);
/// The part of the title bar a screen has to show, so you can take hold of it.
const GRIP: (f64, f64) = (120.0, 20.0);
const TITLE_BAR: f64 = 52.0;

/// A place on the desktop, in points.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
struct Place {
    x: f64,
    y: f64,
    width: f64,
    height: f64,
}

impl Place {
    /// The width and height of what it has in common with `other`.
    fn shared(&self, other: &Place) -> (f64, f64) {
        let along = |a: f64, a_size: f64, b: f64, b_size: f64| {
            ((a + a_size).min(b + b_size) - a.max(b)).max(0.0)
        };
        (
            along(self.x, self.width, other.x, other.width),
            along(self.y, self.height, other.y, other.height),
        )
    }

    /// The same place, no larger than its screen. `None` when no screen shows
    /// its title bar any more.
    fn on(self, screens: &[Place]) -> Option<Place> {
        let bar = Place {
            height: TITLE_BAR,
            ..self
        };
        let screen = screens.iter().find(|screen| {
            let (width, height) = bar.shared(screen);
            width >= GRIP.0 && height >= GRIP.1
        })?;
        Some(Place {
            width: self.width.min(screen.width).max(LEAST.0),
            height: self.height.min(screen.height).max(LEAST.1),
            ..self
        })
    }
}

/// Remembers the main window's place.
pub struct Memory {
    file: PathBuf,
    last: Mutex<Option<Place>>,
    shown: AtomicBool,
}

impl Memory {
    /// What is remembered in this data dir.
    pub fn new(paths: &EnginePaths) -> Self {
        let file = paths.data_dir.join("window.json");
        let last = std::fs::read(&file)
            .ok()
            .and_then(|text| serde_json::from_slice(&text).ok());
        Self {
            file,
            last: Mutex::new(last),
            shown: AtomicBool::new(false),
        }
    }

    fn last(&self) -> Option<Place> {
        *self.last.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn set(&self, place: Place) {
        let mut last = self.last.lock().unwrap_or_else(PoisonError::into_inner);
        if *last == Some(place) {
            return;
        }
        *last = Some(place);
        let saved = serde_json::to_vec(&place)
            .map_err(std::io::Error::other)
            .and_then(|text| std::fs::write(&self.file, text));
        if let Err(err) = saved {
            tracing::warn!(err = %sy_log::chain(&err), "could not save the window's place");
        }
    }
}

fn main_window(app: &AppHandle) -> Option<(WebviewWindow, tauri::State<'_, Memory>)> {
    Some((
        app.get_webview_window(MAIN_WINDOW)?,
        app.try_state::<Memory>()?,
    ))
}

fn screens(window: &WebviewWindow) -> Vec<Place> {
    window
        .available_monitors()
        .unwrap_or_default()
        .iter()
        .map(|screen| {
            let scale = screen.scale_factor();
            let at = screen.position().to_logical::<f64>(scale);
            let size = screen.size().to_logical::<f64>(scale);
            Place {
                x: at.x,
                y: at.y,
                width: size.width,
                height: size.height,
            }
        })
        .collect()
}

/// Put the window where it was last time, and show it once the page is there.
pub fn restore(app: &AppHandle) {
    let Some((window, memory)) = main_window(app) else {
        return;
    };
    if let Some(place) = memory.last().and_then(|last| last.on(&screens(&window))) {
        let _ = window.set_size(LogicalSize::new(place.width, place.height));
        let _ = window.set_position(LogicalPosition::new(place.x, place.y));
    }
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(PAGE_TIMEOUT).await;
        reveal(&app);
    });
}

/// Show the window for the first time. Later calls do nothing: you may have
/// closed it since.
pub fn reveal(app: &AppHandle) {
    if let Some((_, memory)) = main_window(app)
        && !memory.shown.swap(true, Ordering::AcqRel)
    {
        crate::show_main_window(app);
    }
}

/// Keep the window's place for next time. Full screen and the Dock aren't
/// places to come back to.
pub fn remember(app: &AppHandle) {
    let Some((window, memory)) = main_window(app) else {
        return;
    };
    if window.is_fullscreen().unwrap_or(true) || window.is_minimized().unwrap_or(true) {
        return;
    }
    if let (Ok(scale), Ok(at), Ok(size)) = (
        window.scale_factor(),
        window.outer_position(),
        window.inner_size(),
    ) {
        let (at, size) = (at.to_logical::<f64>(scale), size.to_logical::<f64>(scale));
        memory.set(Place {
            x: at.x,
            y: at.y,
            width: size.width,
            height: size.height,
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LAPTOP: Place = Place {
        x: 0.0,
        y: 0.0,
        width: 1512.0,
        height: 982.0,
    };
    const DESK: Place = Place {
        x: 1512.0,
        y: -400.0,
        width: 2560.0,
        height: 1440.0,
    };

    fn at(x: f64, y: f64, width: f64, height: f64) -> Place {
        Place {
            x,
            y,
            width,
            height,
        }
    }

    #[test]
    fn the_window_should_come_back_to_its_place() {
        let place = at(1700.0, -300.0, 1400.0, 900.0);
        assert_eq!(place.on(&[LAPTOP, DESK]), Some(place));
        // Partly off the side is where you put it.
        let aside = at(-600.0, 100.0, 1180.0, 760.0);
        assert_eq!(aside.on(&[LAPTOP]), Some(aside));
    }

    #[test]
    fn the_window_should_open_anew_when_its_screen_is_gone() {
        assert_eq!(at(1700.0, -300.0, 1400.0, 900.0).on(&[LAPTOP]), None);
        // Its title bar is out of reach below the screen.
        assert_eq!(at(100.0, 975.0, 1180.0, 760.0).on(&[LAPTOP]), None);
        assert_eq!(at(0.0, 0.0, 1180.0, 760.0).on(&[]), None);
    }

    #[test]
    fn the_window_should_fit_its_screen() {
        assert_eq!(
            at(0.0, 0.0, 2560.0, 1440.0).on(&[LAPTOP]),
            Some(at(0.0, 0.0, 1512.0, 982.0))
        );
        assert_eq!(
            at(0.0, 0.0, 200.0, 100.0).on(&[LAPTOP]),
            Some(at(0.0, 0.0, LEAST.0, LEAST.1))
        );
    }

    #[test]
    fn a_place_should_survive_a_restart() {
        let dir = tempfile::tempdir().unwrap();
        let paths = EnginePaths::for_data_dir(dir.path().to_path_buf());
        let memory = Memory::new(&paths);
        assert_eq!(memory.last(), None);
        memory.set(LAPTOP);
        assert_eq!(Memory::new(&paths).last(), Some(LAPTOP));
        std::fs::write(dir.path().join("window.json"), "{").unwrap();
        assert_eq!(Memory::new(&paths).last(), None);
    }
}
