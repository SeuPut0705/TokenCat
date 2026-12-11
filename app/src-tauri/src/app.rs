//! The GUI app: owns the embedded central hub, bridges its snapshots to the frontend and the tray.

use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::Mutex;
use std::time::Instant;

use tauri::{AppHandle, Emitter, Manager, RunEvent, WindowEvent};
use tokencat_daemon::core::{CatMood, HubConfig, HubSnapshot};
use tokencat_daemon::{
    CentralRuntime, ConfigSource, DaemonError, RuntimeHandle, RuntimeOptions, default_config_path,
    load_or_init_config,
};
use tokio::sync::broadcast::error::RecvError;

use crate::{commands, tray, window};

/// Frontend event carrying every new [`HubSnapshot`].
pub const EVENT_SNAPSHOT: &str = "tokencat://snapshot";
/// Frontend event carrying the [`commands::HubStatus`] whenever the hub starts, stops or is reconfigured.
pub const EVENT_STATUS: &str = "tokencat://status";

/// State shared by commands, the tray and window handlers.
pub struct AppState {
    /// The running hub. Held across awaits while it is restarted, so commands queue behind a restart.
    pub runtime: tokio::sync::Mutex<Option<RuntimeHandle>>,
    shared: Mutex<Shared>,
}

/// The synchronous part of [`AppState`]; never held across an await.
pub struct Shared {
    /// The saved config (the file's content), which may be ahead of the running hub's in `language` only.
    pub config: HubConfig,
    pub config_path: Option<PathBuf>,
    pub ingest_addr: Option<SocketAddr>,
    /// Why the hub is not running, when it is not.
    pub hub_error: Option<String>,
    /// Dashboard (`true`) or compact tray flyout.
    pub expanded: bool,
    /// When the flyout last hid itself on losing focus (a tray click right after must not reopen it).
    pub hidden_on_blur: Option<Instant>,
    /// When the window last switched mode; restyling it can blur it for a moment, which must not dismiss it.
    pub mode_changed: Option<Instant>,
    /// Where the tray icon was last clicked, in physical screen pixels.
    pub tray_anchor: Option<(f64, f64)>,
    /// Mood, active sessions and rounded speed the tray currently shows.
    pub last_tray: Option<(CatMood, usize, Option<f64>)>,
    /// An update is being downloaded or installed.
    pub updating: bool,
}

impl AppState {
    fn new() -> Self {
        Self {
            runtime: tokio::sync::Mutex::new(None),
            shared: Mutex::new(Shared {
                config: HubConfig::default(),
                config_path: None,
                ingest_addr: None,
                hub_error: None,
                expanded: false,
                hidden_on_blur: None,
                mode_changed: None,
                tray_anchor: None,
                last_tray: None,
                updating: false,
            }),
        }
    }

    /// Runs `f` with the shared state locked.
    pub fn with<T>(&self, f: impl FnOnce(&mut Shared) -> T) -> T {
        let mut guard = self
            .shared
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        f(&mut guard)
    }
}

/// Builds and runs the app until it exits. With `start_hidden` only the tray icon appears (login start).
pub fn run(context: tauri::Context, start_hidden: bool) -> tauri::Result<()> {
    let app = tauri::Builder::default()
        // A second launch only brings the running instance forward.
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            window::show(app);
        }))
        .manage(AppState::new())
        .invoke_handler(tauri::generate_handler![
            commands::get_snapshot,
            commands::get_config,
            commands::get_hub_status,
            commands::save_config,
            commands::check_update_now,
            commands::apply_update_now,
            commands::set_window_mode,
        ])
        .on_window_event(|window, event| match event {
            // Closing keeps the cat in the tray.
            WindowEvent::CloseRequested { api, .. } => {
                api.prevent_close();
                let _ = window.hide();
            }
            WindowEvent::Focused(false) => window::on_blur(window),
            _ => {}
        })
        .setup(move |app| {
            let handle = app.handle().clone();
            // The saved language labels the tray before the hub is up.
            let language = saved_config().map(|c| c.language).unwrap_or_default();
            handle
                .state::<AppState>()
                .with(|shared| shared.config.language = language);
            tray::create(&handle, language)?;
            if !start_hidden {
                window::show(&handle);
            }
            tauri::async_runtime::spawn(async move {
                let state = handle.state::<AppState>();
                let mut runtime = state.runtime.lock().await;
                // A failure is kept in the state and shown by the UI.
                let _ = start_hub(&handle, &mut runtime, ConfigSource::Standard).await;
            });
            Ok(())
        })
        .build(context)?;
    app.run(|_app, event| {
        // The tray keeps the app alive without windows; only an explicit exit (code set) ends it.
        if let RunEvent::ExitRequested { api, code, .. } = event
            && code.is_none()
        {
            api.prevent_exit();
        }
    });
    Ok(())
}

/// The config on disk, without creating or migrating anything.
fn saved_config() -> Option<HubConfig> {
    let bytes = std::fs::read(default_config_path()?).ok()?;
    serde_json::from_slice(&bytes).ok()
}

/// Starts the hub into `slot` (which must be empty) and wires its snapshots to the frontend and tray. On
/// failure the error is kept for the UI and the slot stays empty.
pub async fn start_hub(
    app: &AppHandle,
    slot: &mut Option<RuntimeHandle>,
    config: ConfigSource,
) -> Result<(), DaemonError> {
    let state = app.state::<AppState>();
    let result = CentralRuntime::start(RuntimeOptions {
        config,
        ..RuntimeOptions::default()
    })
    .await;
    let outcome = match result {
        Ok(handle) => {
            let mut snapshots = handle.subscribe();
            let first = handle.snapshot();
            state.with(|shared| {
                shared.config = handle.config();
                shared.config_path = handle.config_path().map(PathBuf::from);
                shared.ingest_addr = handle.ingest_addr();
                shared.hub_error = None;
            });
            *slot = Some(handle);
            publish(app, &first);
            let app = app.clone();
            // Ends when the hub (and with it the sender) is dropped.
            tauri::async_runtime::spawn(async move {
                loop {
                    match snapshots.recv().await {
                        Ok(snapshot) => publish(&app, &snapshot),
                        Err(RecvError::Lagged(_)) => {}
                        Err(RecvError::Closed) => break,
                    }
                }
            });
            Ok(())
        }
        Err(err) => {
            tracing::error!(%err, "the central hub did not start");
            let fallback = default_config_path().and_then(|path| {
                let legacy = tokencat_daemon::updater::legacy_settings_paths();
                let loaded = load_or_init_config(&path, &legacy).ok()?;
                Some((loaded.config, loaded.path))
            });
            state.with(|shared| {
                if let Some((config, path)) = fallback {
                    shared.config = config;
                    shared.config_path = Some(path);
                }
                shared.ingest_addr = None;
                shared.hub_error = Some(err.to_string());
            });
            tray::reset(app);
            Err(err)
        }
    };
    emit_status(app);
    outcome
}

fn publish(app: &AppHandle, snapshot: &HubSnapshot) {
    tray::update(app, snapshot);
    let _ = app.emit(EVENT_SNAPSHOT, snapshot);
}

/// Tells the frontend the hub's status or config changed.
pub fn emit_status(app: &AppHandle) {
    let _ = app.emit(EVENT_STATUS, commands::hub_status(app));
}

/// Stops the hub and exits the process.
pub fn quit(app: AppHandle) {
    tauri::async_runtime::spawn(async move {
        shutdown_hub(&app).await;
        app.exit(0);
    });
}

/// Stops the hub (if running), waiting for its collectors.
pub async fn shutdown_hub(app: &AppHandle) {
    let state = app.state::<AppState>();
    let handle = state.runtime.lock().await.take();
    if let Some(handle) = handle {
        let report = handle.shutdown().await;
        if !report.is_clean() {
            tracing::warn!(?report, "unclean hub shutdown");
        }
    }
}
