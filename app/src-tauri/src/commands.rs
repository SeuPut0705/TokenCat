//! Tauri IPC commands. Errors cross the bridge as plain strings for the UI to show.

use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, State};
use tokencat_daemon::core::{APP_VERSION, HubConfig, HubSnapshot, UpdateInfo};
use tokencat_daemon::{ConfigSource, default_config_path};

use crate::app::{self, AppState};
use crate::metrics::{Latest, SystemMetrics};
use crate::{tray, update, window};

/// Frontend event with the result of an update check started from the tray menu.
pub const EVENT_UPDATE_CHECK: &str = "tokencat://update-check";

const HUB_NOT_RUNNING: &str = "the TokenCat hub is not running";

/// What the UI needs to know about the hub besides its snapshots.
#[derive(Debug, Clone, Serialize)]
pub struct HubStatus {
    pub running: bool,
    /// The address the ingest server actually bound.
    pub ingest_addr: Option<String>,
    pub config_path: Option<String>,
    /// Why the hub is not running.
    pub error: Option<String>,
    pub app_version: &'static str,
    /// The window is in dashboard mode.
    pub expanded: bool,
}

pub fn hub_status(app: &AppHandle) -> HubStatus {
    app.state::<AppState>().with(|shared| HubStatus {
        running: shared.hub_error.is_none() && shared.ingest_addr.is_some(),
        ingest_addr: shared.ingest_addr.map(|addr| addr.to_string()),
        config_path: shared
            .config_path
            .as_ref()
            .map(|path| path.display().to_string()),
        error: shared.hub_error.clone(),
        app_version: APP_VERSION,
        expanded: shared.expanded,
    })
}

#[tauri::command]
pub async fn get_snapshot(state: State<'_, AppState>) -> Result<HubSnapshot, String> {
    let runtime = state.runtime.lock().await;
    match runtime.as_ref() {
        Some(handle) => Ok(handle.snapshot()),
        None => Err(state
            .with(|shared| shared.hub_error.clone())
            .unwrap_or_else(|| HUB_NOT_RUNNING.to_owned())),
    }
}

#[tauri::command]
pub fn get_config(state: State<'_, AppState>) -> HubConfig {
    state.with(|shared| shared.config.clone())
}

#[tauri::command]
pub fn get_hub_status(app: AppHandle) -> HubStatus {
    hub_status(&app)
}

/// Validates and saves `config`. A language change applies at once; anything else restarts the embedded hub
/// on the new config. When the hub cannot start on it (for example the new port is taken), the previous
/// config is restored and the error returned.
#[tauri::command]
pub async fn save_config(
    app: AppHandle,
    state: State<'_, AppState>,
    config: HubConfig,
) -> Result<(), String> {
    config.validate().map_err(|e| e.to_string())?;
    // Taken first: serializes saves and keeps other commands off the hub while it restarts.
    let mut runtime = state.runtime.lock().await;
    let (previous, known_path) =
        state.with(|shared| (shared.config.clone(), shared.config_path.clone()));
    if runtime.is_some() && config == previous {
        return Ok(());
    }
    let path = known_path
        .or_else(default_config_path)
        .ok_or("cannot determine the TokenCat config directory")?;
    tokencat_daemon::save_config(&path, &config).map_err(|e| e.to_string())?;

    let language_only = HubConfig {
        language: previous.language,
        ..config.clone()
    } == previous;
    let mut outcome = Ok(());
    if runtime.is_none() || !language_only {
        if let Some(handle) = runtime.take() {
            handle.shutdown().await;
        }
        if let Err(err) = app::start_hub(&app, &mut runtime, ConfigSource::File(path.clone())).await
        {
            outcome = Err(err.to_string());
            // Back to the config that worked.
            if tokencat_daemon::save_config(&path, &previous).is_ok() {
                let _ = app::start_hub(&app, &mut runtime, ConfigSource::File(path)).await;
            }
        }
    }
    if outcome.is_ok() {
        state.with(|shared| shared.config = config.clone());
        if config.language != previous.language {
            tray::set_language(&app, config.language);
        }
    }
    app::emit_status(&app);
    outcome
}

#[tauri::command]
pub async fn check_update_now(state: State<'_, AppState>) -> Result<UpdateInfo, String> {
    update::check_update(&state, false).await
}

/// Downloads the published update, stages it, starts the swap and exits so the swap can replace this app.
#[tauri::command]
pub async fn apply_update_now(app: AppHandle, state: State<'_, AppState>) -> Result<(), String> {
    if state.with(|shared| std::mem::replace(&mut shared.updating, true)) {
        return Err("an update is already in progress".to_owned());
    }
    let result = update::download_and_apply(&app).await;
    match result {
        Ok(()) => {
            // Reply first, then leave: the swap waits for this process to exit.
            tauri::async_runtime::spawn(async move {
                tokio::time::sleep(std::time::Duration::from_millis(400)).await;
                app::shutdown_hub(&app).await;
                app.exit(0);
            });
            Ok(())
        }
        Err(err) => {
            state.with(|shared| shared.updating = false);
            Err(err)
        }
    }
}

#[tauri::command]
pub fn set_window_mode(app: AppHandle, expanded: bool) -> Result<(), String> {
    window::set_mode(&app, expanded).map_err(|e| e.to_string())?;
    app::emit_status(&app);
    Ok(())
}

/// The mini widget was clicked: open the flyout, or hide it when it is open.
#[tauri::command]
pub fn toggle_main_window(app: AppHandle) {
    window::toggle(&app);
}

/// The latest system load sample (all zero until the first one, a moment after startup).
#[tauri::command]
pub fn get_system_metrics(metrics: State<'_, Latest>) -> SystemMetrics {
    metrics.get()
}

#[derive(Debug, Clone, Serialize)]
struct UpdateCheckResult {
    info: Option<UpdateInfo>,
    error: Option<String>,
}

/// The tray's "check for updates": opens the window and reports the result there.
pub fn check_update_from_tray(app: AppHandle) {
    window::show(&app);
    tauri::async_runtime::spawn(async move {
        let state = app.state::<AppState>();
        let result = check_update_now(state).await;
        let payload = match result {
            Ok(info) => UpdateCheckResult {
                info: Some(info),
                error: None,
            },
            Err(error) => UpdateCheckResult {
                info: None,
                error: Some(error),
            },
        };
        let _ = app.emit(EVENT_UPDATE_CHECK, payload);
    });
}
