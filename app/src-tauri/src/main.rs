//! TokenCat v2 desktop app: a native tray icon (a menu bar item on macOS), a flyout / dashboard window and a
//! floating mini widget over the embedded central hub (`tokencat-daemon`).
//!
//! Command line (the release and updater contract):
//!
//! - `--self-test`: run the hub's isolated end-to-end self-test and check the app's own config and resources,
//!   print a `PASS` summary and exit `0`. No window, tray icon or GUI runtime is created.
//! - `--version`: print the version.
//! - `--hidden`: start in the tray without opening the flyout (for starting at login).
//! - `--after-update <pid>` / `--updated-from <version>`: written by updaters on relaunch; the leftovers of that
//!   update are removed in the background.

// No console window for the release app on Windows. Output still reaches a redirected stdout (CI).
#![cfg_attr(all(not(debug_assertions), windows), windows_subsystem = "windows")]

mod app;
mod commands;
mod metrics;
mod self_test;
mod tray;
mod update;
mod widget;
mod window;

use std::process::ExitCode;

use tokencat_daemon::core::APP_VERSION;
use tokencat_daemon::updater::UpdateLaunch;

/// The compiled-in app config and assets. Expanded once: both the GUI and the self-test read it from here.
fn context() -> tauri::Context {
    tauri::generate_context!()
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().collect();
    let has = |flag: &str| args.iter().skip(1).any(|a| a == flag);
    if has("--self-test") {
        return self_test::run();
    }
    if has("--version") || has("-V") {
        println!("TokenCat {APP_VERSION}");
        return ExitCode::SUCCESS;
    }
    init_logging();
    if let Some(launch) = UpdateLaunch::parse(&args)
        && let Err(err) = update::prepare_relaunch(launch)
    {
        eprintln!("TokenCat: update relaunch failed: {err}");
        return ExitCode::FAILURE;
    }
    match app::run(context(), has("--hidden")) {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            eprintln!("TokenCat: {err}");
            ExitCode::FAILURE
        }
    }
}

/// Logs to stderr at `TOKENCAT_LOG` (`error|warn|info|debug|trace`, default `warn`).
fn init_logging() {
    let level = std::env::var("TOKENCAT_LOG")
        .ok()
        .and_then(|v| v.trim().parse::<tracing::Level>().ok())
        .unwrap_or(tracing::Level::WARN);
    let _ = tracing_subscriber::fmt()
        .with_max_level(level)
        .with_writer(std::io::stderr)
        .with_ansi(std::io::IsTerminal::is_terminal(&std::io::stderr()))
        .with_target(false)
        .try_init();
}
