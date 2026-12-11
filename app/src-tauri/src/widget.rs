//! The floating mini widget: a small always-on-top pill (`?view=widget`) that exists only while it is shown.
//! Whether it is shown and where it sits are remembered next to the hub's config.

use std::path::PathBuf;
use std::time::Duration;

use serde::{Deserialize, Serialize};
use tauri::{
    AppHandle, Manager, PhysicalPosition, WebviewUrl, WebviewWindow, WebviewWindowBuilder,
};
use tokencat_daemon::default_config_path;

use crate::app::AppState;
use crate::tray;

pub const WIDGET_WINDOW: &str = "widget";
/// The frontend route the window loads.
pub const WIDGET_URL: &str = "index.html?view=widget";
/// Logical size of the pill; the window is exactly as large as the pill it draws.
pub const SIZE: (f64, f64) = (348.0, 54.0);
/// Gap between a freshly placed widget and the edges of the work area, in logical pixels.
const MARGIN: f64 = 16.0;
/// A move is saved once the widget has rested this long.
const SAVE_DELAY: Duration = Duration::from_millis(600);
const PREFS_FILE: &str = "v2-widget.json";

/// What is remembered about the widget between runs.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Prefs {
    /// `None` until the user toggles it: the platform's default applies.
    #[serde(default)]
    pub visible: Option<bool>,
    /// Top-left corner in physical screen pixels, once the user has moved it.
    #[serde(default)]
    pub position: Option<(i32, i32)>,
}

impl Prefs {
    /// On by default on Windows. On macOS the menu bar already carries the live status, so it starts off.
    pub fn is_visible(&self) -> bool {
        self.visible.unwrap_or(cfg!(windows))
    }
}

fn prefs_path() -> Option<PathBuf> {
    Some(default_config_path()?.parent()?.join(PREFS_FILE))
}

/// The saved preferences; defaults when there are none or they cannot be read.
pub fn load_prefs() -> Prefs {
    prefs_path()
        .and_then(|path| std::fs::read(path).ok())
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .unwrap_or_default()
}

fn save_prefs(prefs: Prefs) {
    let Some(path) = prefs_path() else {
        return;
    };
    let result = serde_json::to_vec_pretty(&prefs)
        .map_err(std::io::Error::other)
        .and_then(|bytes| {
            if let Some(dir) = path.parent() {
                std::fs::create_dir_all(dir)?;
            }
            std::fs::write(&path, bytes)
        });
    if let Err(err) = result {
        tracing::warn!(%err, "cannot save the widget preferences");
    }
}

/// Opens the widget at startup when it is meant to be shown.
pub fn restore(app: &AppHandle) {
    if app
        .state::<AppState>()
        .with(|shared| shared.widget.is_visible())
    {
        open(app);
    }
}

/// Tray menu: shows or hides the widget and remembers the choice.
pub fn toggle(app: &AppHandle) {
    let visible = !app
        .state::<AppState>()
        .with(|shared| shared.widget.is_visible());
    set_visible(app, visible);
}

pub fn set_visible(app: &AppHandle, visible: bool) {
    let prefs = app.state::<AppState>().with(|shared| {
        shared.widget.visible = Some(visible);
        shared.widget
    });
    save_prefs(prefs);
    if visible {
        open(app);
    } else if let Some(window) = app.get_webview_window(WIDGET_WINDOW) {
        let _ = window.destroy();
    }
    tray::refresh_menu(app);
}

fn open(app: &AppHandle) {
    if let Some(window) = app.get_webview_window(WIDGET_WINDOW) {
        let _ = window.show();
        return;
    }
    match build(app) {
        Ok(window) => {
            place(app, &window);
            let _ = window.show();
        }
        Err(err) => tracing::warn!(%err, "cannot open the mini widget"),
    }
}

fn build(app: &AppHandle) -> tauri::Result<WebviewWindow> {
    WebviewWindowBuilder::new(app, WIDGET_WINDOW, WebviewUrl::App(WIDGET_URL.into()))
        .title("TokenCat")
        .inner_size(SIZE.0, SIZE.1)
        .decorations(false)
        .transparent(true)
        .shadow(false)
        .resizable(false)
        .maximizable(false)
        .minimizable(false)
        .always_on_top(true)
        .visible_on_all_workspaces(true)
        .skip_taskbar(true)
        // It must not take the keyboard from whatever the user is working in, yet react to the first click.
        .focused(false)
        .accept_first_mouse(true)
        .visible(false)
        .build()
}

/// Puts the widget where the user left it, or — the first time, or when that spot is no longer on any screen —
/// in the corner next to the tray: bottom right on Windows, top right under the menu bar on macOS.
fn place(app: &AppHandle, window: &WebviewWindow) {
    let saved = app
        .state::<AppState>()
        .with(|shared| shared.widget.position);
    let on_screen = |(x, y): (i32, i32)| {
        let scale = window.scale_factor().unwrap_or(1.0);
        let centre = (
            f64::from(x) + SIZE.0 * scale / 2.0,
            f64::from(y) + SIZE.1 * scale / 2.0,
        );
        matches!(app.monitor_from_point(centre.0, centre.1), Ok(Some(_)))
    };
    let position = saved.filter(|position| on_screen(*position)).or_else(|| {
        let monitor = app.primary_monitor().ok().flatten()?;
        let scale = monitor.scale_factor();
        let area = monitor.work_area();
        let x = f64::from(area.position.x) + f64::from(area.size.width) - (SIZE.0 + MARGIN) * scale;
        let y = if cfg!(target_os = "macos") {
            f64::from(area.position.y) + MARGIN * scale
        } else {
            f64::from(area.position.y) + f64::from(area.size.height) - (SIZE.1 + MARGIN) * scale
        };
        Some((x.round() as i32, y.round() as i32))
    });
    if let Some((x, y)) = position {
        let _ = window.set_position(PhysicalPosition::new(x, y));
    }
}

/// The widget was moved (dragged by the user, or placed): remember where, saving once it rests.
pub fn on_moved(app: &AppHandle, position: PhysicalPosition<i32>) {
    let state = app.state::<AppState>();
    let next = (position.x, position.y);
    let moves = state.with(|shared| {
        if shared.widget.position == Some(next) {
            return None;
        }
        shared.widget.position = Some(next);
        shared.widget_moves += 1;
        Some(shared.widget_moves)
    });
    let Some(moves) = moves else {
        return;
    };
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(SAVE_DELAY).await;
        let prefs = app
            .state::<AppState>()
            .with(|shared| (shared.widget_moves == moves).then_some(shared.widget));
        if let Some(prefs) = prefs {
            save_prefs(prefs);
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn visibility_defaults_per_platform_until_the_user_chooses() {
        assert_eq!(Prefs::default().is_visible(), cfg!(windows));
        for visible in [true, false] {
            let prefs = Prefs {
                visible: Some(visible),
                position: None,
            };
            assert_eq!(prefs.is_visible(), visible);
        }
    }

    #[test]
    fn prefs_round_trip_and_tolerate_missing_fields() {
        let prefs = Prefs {
            visible: Some(false),
            position: Some((-1200, 40)),
        };
        let json = serde_json::to_string(&prefs).unwrap();
        assert_eq!(serde_json::from_str::<Prefs>(&json).unwrap(), prefs);
        assert_eq!(
            serde_json::from_str::<Prefs>("{}").unwrap(),
            Prefs::default()
        );
    }
}
