//! The native tray icon: a pixel cat head drawn in code per [`CatMood`], a live tooltip, the context menu and —
//! in the macOS menu bar — a live status text beside the icon.

use tauri::image::Image;
use tauri::menu::{CheckMenuItemBuilder, Menu, MenuBuilder, MenuItemBuilder};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Manager, Position, Rect, Size, Wry};
use tokencat_daemon::core::{CatMood, HubSnapshot, Language};

use crate::app::AppState;
use crate::{commands, widget, window};

pub const TRAY_ID: &str = "tokencat";
const MENU_TOGGLE: &str = "toggle";
const MENU_WIDGET: &str = "widget";
const MENU_CHECK_UPDATE: &str = "check-update";
const MENU_QUIT: &str = "quit";

/// Every mood, in declaration order.
pub const MOODS: [CatMood; 6] = [
    CatMood::Sleeping,
    CatMood::Idle,
    CatMood::Working,
    CatMood::Hyper,
    CatMood::Waiting,
    CatMood::Alert,
];

// ---------------------------------------------------------------------------------------------------------
// Icon
// ---------------------------------------------------------------------------------------------------------

/// Art grid edge; every art pixel becomes `SCALE × SCALE` icon pixels (nearest neighbour, so it stays crisp).
const GRID: usize = 16;
const SCALE: usize = 2;

/// The cat head without eyes: `#` outline, `w` fur, `g` inner ear, `c` collar, `o` collar tag.
const HEAD: [&str; GRID] = [
    "................",
    "..##.......##...",
    ".#ww#.....#ww#..",
    ".#wgw#####wgw#..",
    ".#wwwwwwwwwww#..",
    "#wwwwwwwwwwwww#.",
    "#wwwwwwwwwwwww#.",
    "#wwwwwwwwwwwww#.",
    "#wwwwwwwwwwwww#.",
    "#wwwwww#wwwwww#.",
    "#wwwww#w#wwwww#.",
    ".#wwwwwwwwwww#..",
    "..###########...",
    "...cccccocccc...",
    "................",
    "................",
];

const INK: [u8; 4] = [0x1b, 0x1e, 0x33, 0xff];
const FUR: [u8; 4] = [0xfb, 0xfb, 0xfd, 0xff];
const EAR: [u8; 4] = [0xc9, 0xcc, 0xdc, 0xff];
const COLLAR: [u8; 4] = [0x4f, 0x5b, 0xe0, 0xff];
const TAG: [u8; 4] = [0xa9, 0xb4, 0xff, 0xff];
const CLEAR: [u8; 4] = [0, 0, 0, 0];

/// Eye pixels `(column, row)` for a mood; the left eye sits around column 3, the right around column 11.
fn eyes(mood: CatMood) -> &'static [(usize, usize)] {
    match mood {
        // Closed: two flat lines.
        CatMood::Sleeping => &[(2, 8), (3, 8), (4, 8), (10, 8), (11, 8), (12, 8)],
        CatMood::Idle | CatMood::Working | CatMood::Waiting => &[(3, 7), (3, 8), (11, 7), (11, 8)],
        // Happy arcs.
        CatMood::Hyper => &[(3, 7), (2, 8), (4, 8), (11, 7), (10, 8), (12, 8)],
        // Wide open.
        CatMood::Alert => &[(3, 6), (3, 7), (3, 8), (11, 6), (11, 7), (11, 8)],
    }
}

/// Status badge colour in the bottom-right corner; sleeping and idle cats carry none.
fn badge(mood: CatMood) -> Option<[u8; 4]> {
    match mood {
        CatMood::Sleeping | CatMood::Idle => None,
        CatMood::Working => Some([0x3d, 0xd6, 0x8c, 0xff]),
        CatMood::Hyper => Some([0xff, 0x9f, 0x43, 0xff]),
        CatMood::Waiting => Some([0xf5, 0xc5, 0x42, 0xff]),
        CatMood::Alert => Some([0xff, 0x5d, 0x5d, 0xff]),
    }
}

/// The badge: a 6 × 6 disc with an ink rim, anchored bottom-right.
const BADGE: [&str; 6] = [".####.", "#bbbb#", "#bbbb#", "#bbbb#", "#bbbb#", ".####."];

/// Renders the tray icon for `mood` as straight-alpha RGBA; returns the pixels and the edge length.
pub fn render(mood: CatMood) -> (Vec<u8>, u32) {
    let mut grid = [[CLEAR; GRID]; GRID];
    for (y, row) in HEAD.iter().enumerate() {
        for (x, cell) in row.bytes().enumerate() {
            grid[y][x] = match cell {
                b'#' => INK,
                b'w' => FUR,
                b'g' => EAR,
                b'c' => COLLAR,
                b'o' => TAG,
                _ => CLEAR,
            };
        }
    }
    for &(x, y) in eyes(mood) {
        grid[y][x] = INK;
    }
    if mood == CatMood::Sleeping {
        // A small `z` drifting off the right ear.
        for (x, y) in [
            (13, 0),
            (14, 0),
            (15, 0),
            (14, 1),
            (13, 2),
            (14, 2),
            (15, 2),
        ] {
            grid[y][x] = TAG;
        }
    }
    if let Some(colour) = badge(mood) {
        let origin = GRID - BADGE.len();
        for (dy, row) in BADGE.iter().enumerate() {
            for (dx, cell) in row.bytes().enumerate() {
                match cell {
                    b'#' => grid[origin + dy][origin + dx] = INK,
                    b'b' => grid[origin + dy][origin + dx] = colour,
                    _ => {}
                }
            }
        }
    }

    let edge = GRID * SCALE;
    let mut rgba = Vec::with_capacity(edge * edge * 4);
    for y in 0..edge {
        for x in 0..edge {
            rgba.extend_from_slice(&grid[y / SCALE][x / SCALE]);
        }
    }
    (rgba, edge as u32)
}

fn icon(mood: CatMood) -> Image<'static> {
    let (rgba, edge) = render(mood);
    Image::new_owned(rgba, edge, edge)
}

// ---------------------------------------------------------------------------------------------------------
// Tooltip and menu
// ---------------------------------------------------------------------------------------------------------

/// `TokenCat · 3 active · 86 tok/s`; the speed is `—` unless it was genuinely measured.
pub fn tooltip(language: Language, active: usize, measured_tps: Option<f64>) -> String {
    let speed = match measured_tps {
        Some(tps) if tps >= 10.0 => format!("{tps:.0}"),
        Some(tps) => format!("{tps:.1}"),
        None => "—".to_owned(),
    };
    match language {
        Language::Ko => format!("TokenCat · 활성 {active} · {speed} tok/s"),
        Language::En => format!("TokenCat · {active} active · {speed} tok/s"),
    }
}

/// The status text beside the menu bar icon (macOS): ` 5 · 128t/s` while sessions are active and their speed is
/// measured, ` 2` when it is not, and nothing while no session is active. The speed is never invented.
pub fn title(active: usize, measured_tps: Option<f64>) -> Option<String> {
    if active == 0 {
        return None;
    }
    Some(match measured_tps {
        Some(tps) if tps >= 10.0 => format!(" {active} · {tps:.0}t/s"),
        Some(tps) => format!(" {active} · {tps:.1}t/s"),
        None => format!(" {active}"),
    })
}

/// The label of the menu's mini widget check item.
pub fn widget_label(language: Language) -> &'static str {
    match language {
        Language::Ko => "미니 위젯 표시",
        Language::En => "Show mini widget",
    }
}

/// The context menu in the saved language, with the widget item checked while the widget is shown.
fn menu(app: &AppHandle) -> tauri::Result<Menu<Wry>> {
    let (language, widget_shown) = app
        .state::<AppState>()
        .with(|shared| (shared.config.language, shared.widget.is_visible()));
    let (toggle, check, quit) = match language {
        Language::Ko => ("열기/숨기기", "업데이트 확인", "종료"),
        Language::En => ("Show / Hide", "Check for updates", "Quit TokenCat"),
    };
    let toggle = MenuItemBuilder::with_id(MENU_TOGGLE, toggle).build(app)?;
    let widget = CheckMenuItemBuilder::with_id(MENU_WIDGET, widget_label(language))
        .checked(widget_shown)
        .build(app)?;
    let check = MenuItemBuilder::with_id(MENU_CHECK_UPDATE, check).build(app)?;
    let quit = MenuItemBuilder::with_id(MENU_QUIT, quit).build(app)?;
    MenuBuilder::new(app)
        .item(&toggle)
        .item(&widget)
        .separator()
        .item(&check)
        .separator()
        .item(&quit)
        .build()
}

/// Creates the tray icon. Left click toggles the window; right click opens the menu.
pub fn create(app: &AppHandle) -> tauri::Result<()> {
    let language = app
        .state::<AppState>()
        .with(|shared| shared.config.language);
    TrayIconBuilder::with_id(TRAY_ID)
        .icon(icon(CatMood::Sleeping))
        .tooltip(tooltip(language, 0, None))
        .menu(&menu(app)?)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| match event.id().as_ref() {
            MENU_TOGGLE => window::toggle(app),
            MENU_WIDGET => widget::toggle(app),
            MENU_CHECK_UPDATE => commands::check_update_from_tray(app.clone()),
            MENU_QUIT => crate::app::quit(app.clone()),
            _ => {}
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                position,
                rect,
                ..
            } = event
            {
                let app = tray.app_handle();
                // Hang the flyout from the middle of the icon (with its status text, the macOS item is wide).
                let x = centre_x(&rect).unwrap_or(position.x);
                app.state::<AppState>()
                    .with(|shared| shared.tray_anchor = Some((x, position.y)));
                window::toggle(app);
            }
        })
        .build(app)?;
    Ok(())
}

/// The horizontal middle of the tray icon, in physical screen pixels.
fn centre_x(rect: &Rect) -> Option<f64> {
    match (&rect.position, &rect.size) {
        (Position::Physical(position), Size::Physical(size)) => {
            Some(f64::from(position.x) + f64::from(size.width) / 2.0)
        }
        _ => None,
    }
}

/// Rebuilds the menu from the saved language and the widget's visibility.
pub fn refresh_menu(app: &AppHandle) {
    let Some(tray) = app.tray_by_id(TRAY_ID) else {
        return;
    };
    match menu(app) {
        Ok(menu) => {
            let _ = tray.set_menu(Some(menu));
        }
        Err(err) => tracing::warn!(%err, "cannot rebuild the tray menu"),
    }
}

/// Re-labels the menu and tooltip after a language change.
pub fn set_language(app: &AppHandle, language: Language) {
    refresh_menu(app);
    let Some(tray) = app.tray_by_id(TRAY_ID) else {
        return;
    };
    let (active, tps) = app
        .state::<AppState>()
        .with(|shared| shared.last_tray)
        .map_or((0, None), |(_, active, tps)| (active, tps));
    let _ = tray.set_tooltip(Some(tooltip(language, active, tps)));
}

/// Reflects a snapshot in the tray: the icon follows the mood, the tooltip the session count and speed.
pub fn update(app: &AppHandle, snapshot: &HubSnapshot) {
    let Some(tray) = app.tray_by_id(TRAY_ID) else {
        return;
    };
    let next = (
        snapshot.cat_mood,
        snapshot.active_session_count,
        snapshot.aggregate_measured_tps.map(f64::round),
    );
    let state = app.state::<AppState>();
    let (previous, language) = state.with(|shared| {
        let previous = shared.last_tray.replace(next);
        (previous, shared.config.language)
    });
    if previous == Some(next) {
        return;
    }
    if previous.map(|p| p.0) != Some(next.0) {
        let _ = tray.set_icon(Some(icon(next.0)));
    }
    let _ = tray.set_tooltip(Some(tooltip(
        language,
        snapshot.active_session_count,
        snapshot.aggregate_measured_tps,
    )));
    #[cfg(target_os = "macos")]
    let _ = tray.set_title(title(
        snapshot.active_session_count,
        snapshot.aggregate_measured_tps,
    ));
}

/// Shows the idle state when the hub is not running.
pub fn reset(app: &AppHandle) {
    let Some(tray) = app.tray_by_id(TRAY_ID) else {
        return;
    };
    let language = app.state::<AppState>().with(|shared| {
        shared.last_tray = None;
        shared.config.language
    });
    let _ = tray.set_icon(Some(icon(CatMood::Sleeping)));
    let _ = tray.set_tooltip(Some(tooltip(language, 0, None)));
    #[cfg(target_os = "macos")]
    let _ = tray.set_title(title(0, None));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_mood_has_its_own_icon() {
        let icons: std::collections::BTreeSet<Vec<u8>> =
            MOODS.iter().map(|mood| render(*mood).0).collect();
        assert_eq!(icons.len(), MOODS.len());
        let (rgba, edge) = render(CatMood::Working);
        assert_eq!(edge, 32);
        assert_eq!(rgba.len(), 32 * 32 * 4);
    }

    #[test]
    fn tooltip_never_invents_a_speed() {
        assert_eq!(
            tooltip(Language::En, 2, None),
            "TokenCat · 2 active · — tok/s"
        );
        assert_eq!(
            tooltip(Language::Ko, 3, Some(86.4)),
            "TokenCat · 활성 3 · 86 tok/s"
        );
        assert_eq!(
            tooltip(Language::En, 1, Some(4.3)),
            "TokenCat · 1 active · 4.3 tok/s"
        );
    }

    #[test]
    fn menu_bar_title_never_invents_a_speed() {
        assert_eq!(title(0, None), None);
        assert_eq!(title(0, Some(12.0)), None);
        assert_eq!(title(2, None).as_deref(), Some(" 2"));
        assert_eq!(title(5, Some(128.4)).as_deref(), Some(" 5 · 128t/s"));
        assert_eq!(title(1, Some(4.3)).as_deref(), Some(" 1 · 4.3t/s"));
    }

    #[test]
    fn tray_icon_centre_comes_from_its_physical_rect() {
        let rect = Rect {
            position: tauri::PhysicalPosition::new(1800, 0).into(),
            size: tauri::PhysicalSize::new(96_u32, 48_u32).into(),
        };
        assert_eq!(centre_x(&rect), Some(1848.0));
        assert_eq!(centre_x(&Rect::default()), None);
    }
}
