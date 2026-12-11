//! The single app window in its two modes: a compact flyout anchored to the tray icon, and the dashboard.

use std::time::{Duration, Instant};

use tauri::{
    AppHandle, LogicalSize, Manager, Monitor, PhysicalPosition, PhysicalSize, WebviewWindow, Window,
};

use crate::app::AppState;

pub const MAIN_WINDOW: &str = "main";

/// Logical size of the compact flyout (must match `tauri.conf.json`).
const FLYOUT: (f64, f64) = (400.0, 580.0);
/// Preferred and minimum logical size of the dashboard.
const DASHBOARD: (f64, f64) = (1200.0, 800.0);
const DASHBOARD_MIN: (f64, f64) = (940.0, 620.0);
/// Gap between the flyout and the screen edge / taskbar, in logical pixels.
const MARGIN: f64 = 12.0;
/// A tray click this soon after the flyout hid on blur was the click that blurred it.
const BLUR_GUARD: Duration = Duration::from_millis(300);
/// Focus changes this soon after a mode switch come from restyling the window, not from the user.
const MODE_GUARD: Duration = Duration::from_millis(600);

fn main_window(app: &AppHandle) -> Option<WebviewWindow> {
    app.get_webview_window(MAIN_WINDOW)
}

/// Shows and focuses the window (placing the flyout next to the tray first).
pub fn show(app: &AppHandle) {
    let Some(window) = main_window(app) else {
        return;
    };
    let expanded = app.state::<AppState>().with(|shared| shared.expanded);
    if !expanded {
        place_flyout(app, &window);
    }
    let _ = window.unminimize();
    let _ = window.show();
    let _ = window.set_focus();
}

/// Tray click / menu: hide when visible, show otherwise.
pub fn toggle(app: &AppHandle) {
    let Some(window) = main_window(app) else {
        return;
    };
    let just_hidden = app.state::<AppState>().with(|shared| {
        shared
            .hidden_on_blur
            .take()
            .is_some_and(|at| at.elapsed() < BLUR_GUARD)
    });
    if just_hidden {
        return;
    }
    let visible = window.is_visible().unwrap_or(false) && !window.is_minimized().unwrap_or(false);
    if visible {
        let _ = window.hide();
    } else {
        show(app);
    }
}

/// The compact flyout dismisses itself when it loses focus; the dashboard stays.
pub fn on_blur(window: &Window) {
    let state = window.state::<AppState>();
    let hide = state.with(|shared| {
        let restyling = shared
            .mode_changed
            .is_some_and(|at| at.elapsed() < MODE_GUARD);
        !shared.expanded && !shared.updating && !restyling
    });
    if hide && window.is_visible().unwrap_or(false) {
        let _ = window.hide();
        state.with(|shared| shared.hidden_on_blur = Some(Instant::now()));
    }
}

/// Switches between the flyout and the dashboard.
pub fn set_mode(app: &AppHandle, expanded: bool) -> tauri::Result<()> {
    let Some(window) = main_window(app) else {
        return Ok(());
    };
    app.state::<AppState>().with(|shared| {
        shared.expanded = expanded;
        shared.mode_changed = Some(Instant::now());
    });
    if expanded {
        window.set_always_on_top(false)?;
        window.set_skip_taskbar(false)?;
        window.set_resizable(true)?;
        window.set_min_size(Some(LogicalSize::new(DASHBOARD_MIN.0, DASHBOARD_MIN.1)))?;
        let (width, height) = match target_monitor(app, &window) {
            Some(monitor) => {
                let scale = monitor.scale_factor();
                let area = monitor.work_area().size;
                (
                    DASHBOARD
                        .0
                        .min(f64::from(area.width) / scale - 2.0 * MARGIN),
                    DASHBOARD
                        .1
                        .min(f64::from(area.height) / scale - 2.0 * MARGIN),
                )
            }
            None => DASHBOARD,
        };
        window.set_size(LogicalSize::new(
            width.max(DASHBOARD_MIN.0),
            height.max(DASHBOARD_MIN.1),
        ))?;
        window.center()?;
    } else {
        window.set_min_size(None::<LogicalSize<f64>>)?;
        window.set_resizable(false)?;
        window.set_size(LogicalSize::new(FLYOUT.0, FLYOUT.1))?;
        window.set_skip_taskbar(true)?;
        window.set_always_on_top(true)?;
        place_flyout(app, &window);
    }
    window.show()?;
    window.set_focus()?;
    Ok(())
}

/// The monitor holding the tray icon, else the window's, else the primary one.
fn target_monitor(app: &AppHandle, window: &WebviewWindow) -> Option<Monitor> {
    let anchor = app.state::<AppState>().with(|shared| shared.tray_anchor);
    anchor
        .and_then(|(x, y)| app.monitor_from_point(x, y).ok().flatten())
        .or_else(|| window.current_monitor().ok().flatten())
        .or_else(|| window.primary_monitor().ok().flatten())
}

/// Puts the flyout beside the tray icon: horizontally centred on it and against whichever horizontal edge of
/// the work area the icon is nearer to (bottom taskbar on Windows, top menu bar on macOS). Without a known
/// icon position it goes to the tray's usual corner.
fn place_flyout(app: &AppHandle, window: &WebviewWindow) {
    let Some(monitor) = target_monitor(app, window) else {
        return;
    };
    let anchor = app.state::<AppState>().with(|shared| shared.tray_anchor);
    let scale = monitor.scale_factor();
    let size = PhysicalSize::new(FLYOUT.0 * scale, FLYOUT.1 * scale);
    let margin = MARGIN * scale;
    let area = monitor.work_area();
    let (left, top) = (f64::from(area.position.x), f64::from(area.position.y));
    let (right, bottom) = (
        left + f64::from(area.size.width),
        top + f64::from(area.size.height),
    );
    let top_tray = match anchor {
        Some((_, y)) => y < (top + bottom) / 2.0,
        None => cfg!(target_os = "macos"),
    };
    let x = match anchor {
        Some((x, _)) => x - size.width / 2.0,
        None => right,
    };
    let x = x
        .min(right - size.width - margin)
        .max(left + margin)
        .round();
    let y = if top_tray {
        top + margin
    } else {
        (bottom - size.height - margin).max(top)
    }
    .round();
    let _ = window.set_position(PhysicalPosition::new(x as i32, y as i32));
}
