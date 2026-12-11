//! One-click update: download and verify the release, stage it, start the swap. Plus the cleanup a freshly
//! updated app runs for the copy it replaced.

use std::path::PathBuf;

use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager};
use tokencat_daemon::core::{APP_VERSION, UpdateClient, UpdateInfo};
use tokencat_daemon::updater::apply::{WAIT_FOR_EXIT, check_installable, default_staging_dir};
use tokencat_daemon::updater::{
    ApplyMode, ApplyRequest, GithubUpdateClient, Platform, UpdateLaunch, apply_update,
    cleanup_after_update,
};

use crate::app::AppState;

/// Frontend event with the stage an update reached.
pub const EVENT_UPDATE_PROGRESS: &str = "tokencat://update-progress";

#[derive(Debug, Clone, Copy, Serialize)]
#[serde(rename_all = "snake_case")]
enum Stage {
    Downloading,
    Installing,
    Restarting,
}

/// The installed item the updater replaces: the `.app` bundle on macOS, the executable on Windows.
fn install_target(platform: Platform) -> Result<PathBuf, String> {
    let exe = std::env::current_exe().map_err(|e| format!("cannot locate TokenCat: {e}"))?;
    Ok(match platform {
        Platform::MacOs => exe
            .ancestors()
            .find(|p| p.extension().is_some_and(|e| e == "app"))
            .map(PathBuf::from)
            .unwrap_or(exe),
        Platform::Windows => exe,
    })
}

/// The update the hub last published, or a fresh check when it has none.
pub async fn check_update(state: &AppState, use_cached: bool) -> Result<UpdateInfo, String> {
    let check = {
        let runtime = state.runtime.lock().await;
        let handle = runtime.as_ref().ok_or("the TokenCat hub is not running")?;
        if use_cached && let Some(info) = handle.snapshot().update.filter(|u| u.update_available) {
            return Ok(info);
        }
        handle.check_update_now()
    };
    check.await.map_err(|e| e.to_string())
}

/// Downloads (SHA-256 verified) and applies the available update with [`ApplyMode::Execute`]. On success the
/// caller must exit promptly: on Windows the swap script waits for this process to end.
pub async fn download_and_apply(app: &AppHandle) -> Result<(), String> {
    let platform = Platform::current().ok_or("TokenCat ships no update for this platform")?;
    let target = install_target(platform)?;
    // Refuse before downloading anything when this copy cannot replace itself.
    check_installable(&target, platform).map_err(|e| e.to_string())?;
    let info = check_update(&app.state::<AppState>(), true).await?;
    if !info.update_available {
        return Err("TokenCat is already up to date".to_owned());
    }
    let new_version = info
        .latest_version
        .clone()
        .ok_or("the release has no version")?;

    let _ = app.emit(EVENT_UPDATE_PROGRESS, Stage::Downloading);
    let client = GithubUpdateClient::for_current_platform(APP_VERSION)
        .ok_or("TokenCat ships no update for this platform")?;
    let staging = default_staging_dir(&target, platform);
    let archive = client
        .download(&info, &staging)
        .await
        .map_err(|e| e.to_string())?;

    let _ = app.emit(EVENT_UPDATE_PROGRESS, Stage::Installing);
    let request = ApplyRequest {
        platform,
        archive,
        target,
        current_version: APP_VERSION.to_owned(),
        new_version,
        pid: std::process::id(),
        staging_dir: Some(staging),
    };
    tokio::task::spawn_blocking(move || apply_update(&request, ApplyMode::Execute))
        .await
        .map_err(|e| format!("the update task failed: {e}"))?
        .map_err(|e| e.to_string())?;
    let _ = app.emit(EVENT_UPDATE_PROGRESS, Stage::Restarting);
    Ok(())
}

/// Waits for a legacy updater to release the hub port, then starts removing its leftovers.
pub fn prepare_relaunch(launch: UpdateLaunch) -> std::io::Result<()> {
    tracing::info!(?launch, "started by an updater");
    launch.wait_for_previous_process()?;
    let Some(platform) = Platform::current() else {
        return Ok(());
    };
    let Ok(target) = install_target(platform) else {
        return Ok(());
    };
    let _ = std::thread::Builder::new()
        .name("update-cleanup".into())
        .spawn(move || {
            let report = cleanup_after_update(&target, platform, WAIT_FOR_EXIT);
            tracing::info!(removed = ?report.removed, remaining = ?report.remaining, "update cleanup");
        });
    Ok(())
}
