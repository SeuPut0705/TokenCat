//! `TokenCat --self-test`: the hub's end-to-end self-test plus checks of the app's own compiled-in config and
//! resources. Runs before any GUI initialization and never opens a window.

use std::process::ExitCode;
use std::time::Instant;

use tauri::utils::assets::AssetKey;
use tokencat_daemon::core::{APP_VERSION, CatMood};

use crate::{metrics, tray, widget};

/// Product name and bundle identifier the updater and installers rely on.
const PRODUCT_NAME: &str = "TokenCat";
const IDENTIFIER: &str = "dev.seuput.TokenCat";

pub fn run() -> ExitCode {
    println!("TokenCat {APP_VERSION} self-test");
    let started = Instant::now();
    let mut passed = 0usize;
    let mut pass = |line: &str| {
        println!("  PASS  {line}");
        passed += 1;
    };

    let runtime = match tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .thread_name("tokencat-self-test")
        .build()
    {
        Ok(runtime) => runtime,
        Err(err) => return fail(&format!("cannot start the async runtime: {err}")),
    };
    let report = runtime.block_on(tokencat_daemon::run_self_test());
    // Do not let a stuck blocking task hold the process open.
    runtime.shutdown_timeout(std::time::Duration::from_secs(2));
    match report {
        Ok(report) => {
            for check in &report.checks {
                pass(&format!("hub: {check}"));
            }
        }
        Err(err) => return fail(&err.to_string()),
    }

    match app_checks() {
        Ok(checks) => {
            for check in &checks {
                pass(&format!("app: {check}"));
            }
        }
        Err(err) => return fail(&err),
    }

    println!(
        "PASS: {passed} checks in {:.2}s",
        started.elapsed().as_secs_f64()
    );
    ExitCode::SUCCESS
}

fn fail(reason: &str) -> ExitCode {
    println!("FAIL: {reason}");
    eprintln!("TokenCat self-test failed: {reason}");
    ExitCode::FAILURE
}

/// Checks the compiled-in Tauri config, the embedded frontend and the generated tray icons.
fn app_checks() -> Result<Vec<String>, String> {
    let mut checks = Vec::new();
    let context = crate::context();
    let config = context.config();

    let product = config.product_name.as_deref();
    if product != Some(PRODUCT_NAME) || config.identifier != IDENTIFIER {
        return Err(format!(
            "app identity is {product:?} / {:?}, expected {PRODUCT_NAME} / {IDENTIFIER}",
            config.identifier
        ));
    }
    if config.version.as_deref() != Some(APP_VERSION) {
        return Err(format!(
            "tauri.conf.json version {:?} does not match the workspace version {APP_VERSION}",
            config.version
        ));
    }
    checks.push(format!(
        "config: {PRODUCT_NAME} ({IDENTIFIER}) version {APP_VERSION}"
    ));

    let main = config
        .app
        .windows
        .iter()
        .find(|w| w.label == crate::window::MAIN_WINDOW)
        .ok_or("the main window is missing from tauri.conf.json")?;
    if main.visible || main.decorations {
        return Err("the main window must start hidden and undecorated (tray flyout)".into());
    }
    checks.push(format!(
        "window: `{}` {}×{} starts hidden as a tray flyout",
        main.label, main.width, main.height
    ));

    if context.default_window_icon().is_none() {
        return Err("no default window icon is bundled".into());
    }
    if cfg!(dev) {
        checks.push("resources: app icon bundled (dev build: frontend comes from devUrl)".into());
    } else {
        let index = context
            .assets()
            .get(&AssetKey::from("index.html"))
            .ok_or("the frontend (index.html) is not embedded")?;
        let scripts = context
            .assets()
            .iter()
            .filter(|(key, _)| key.ends_with(".js"))
            .count();
        if index.is_empty() || scripts == 0 {
            return Err("the embedded frontend is empty".into());
        }
        checks.push(format!(
            "resources: app icon bundled, frontend embedded (index.html + {scripts} script bundle(s))"
        ));
    }

    for mood in tray::MOODS {
        let (rgba, size) = tray::render(mood);
        let opaque = rgba
            .as_chunks::<4>()
            .0
            .iter()
            .filter(|px| px[3] != 0)
            .count();
        if rgba.len() != (size * size * 4) as usize || opaque == 0 {
            return Err(format!("tray icon for {mood:?} is empty"));
        }
    }
    let distinct = tray::MOODS
        .iter()
        .map(|mood| tray::render(*mood).0)
        .collect::<std::collections::BTreeSet<_>>()
        .len();
    if distinct != tray::MOODS.len() {
        return Err("two cat moods share the same tray icon".into());
    }
    let sample = tray::tooltip(tokencat_daemon::core::Language::En, 3, Some(86.4));
    if sample != "TokenCat · 3 active · 86 tok/s" {
        return Err(format!("unexpected tray tooltip `{sample}`"));
    }
    let title = tray::title(5, Some(128.4));
    if title.as_deref() != Some(" 5 · 128t/s") || tray::title(2, None).as_deref() != Some(" 2") {
        return Err(format!("unexpected menu bar title {title:?}"));
    }
    if tray::title(0, None).is_some() {
        return Err("the menu bar shows a status with no active session".into());
    }
    checks.push(format!(
        "tray: {} distinct mood icons ({:?} … {:?}), tooltip `{sample}`, menu bar title `{}`",
        tray::MOODS.len(),
        CatMood::Sleeping,
        CatMood::Alert,
        title.unwrap_or_default().trim()
    ));

    if !config.app.macos_private_api {
        return Err(
            "`app.macOSPrivateApi` is off: the widget would not be transparent on macOS".into(),
        );
    }
    checks.push(format!(
        "widget: `{}` {}×{} pill at `{}`, shown by default: {}",
        widget::WIDGET_WINDOW,
        widget::SIZE.0,
        widget::SIZE.1,
        widget::WIDGET_URL,
        widget::Prefs::default().is_visible()
    ));

    let sample = metrics::Sampler::new().sample();
    if sample.ram_percent == 0 || sample.ram_percent > 100 || sample.disk_percent > 100 {
        return Err(format!("implausible system metrics {sample:?}"));
    }
    checks.push(format!(
        "metrics: RAM {}% · DISK {}% sampled every {}s",
        sample.ram_percent,
        sample.disk_percent,
        metrics::INTERVAL.as_secs()
    ));
    Ok(checks)
}
