//! The GUI app: owns the embedded central hub, bridges its snapshots to the frontend and the tray.

use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, Weak};
use std::time::Instant;

use tauri::{AppHandle, Emitter, Manager, RunEvent, WindowEvent};
use tokencat_daemon::core::{CatMood, HubConfig, HubSnapshot};
use tokencat_daemon::{
    CentralHub, CentralRuntime, ConfigSource, DaemonError, RuntimeHandle, RuntimeOptions,
    default_config_path, load_or_init_config,
};
use tokio::sync::broadcast::{Receiver, error::RecvError};

use crate::{commands, metrics, tray, widget, window};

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
    /// Where the flyout hangs from: the tray icon as last clicked, in physical screen pixels.
    pub tray_anchor: Option<(f64, f64)>,
    /// Mood, active sessions and rounded speed the tray currently shows.
    pub last_tray: Option<(CatMood, usize, Option<f64>)>,
    /// An update is being downloaded or installed.
    pub updating: bool,
    /// Whether the mini widget is shown, and where.
    pub widget: widget::Prefs,
    /// Counts the widget's moves, so only the last one of a drag is saved.
    pub widget_moves: u64,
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
                widget: widget::Prefs::default(),
                widget_moves: 0,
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
        .manage(metrics::Latest::default())
        .invoke_handler(tauri::generate_handler![
            commands::get_snapshot,
            commands::get_config,
            commands::get_hub_status,
            commands::save_config,
            commands::check_update_now,
            commands::apply_update_now,
            commands::set_window_mode,
            commands::toggle_main_window,
            commands::get_system_metrics,
        ])
        .on_window_event(|window, event| {
            let widget = window.label() == widget::WIDGET_WINDOW;
            match event {
                // Closing keeps the cat in the tray; closing the widget is the same as switching it off.
                WindowEvent::CloseRequested { api, .. } => {
                    api.prevent_close();
                    if widget {
                        widget::set_visible(window.app_handle(), false);
                    } else {
                        let _ = window.hide();
                    }
                }
                WindowEvent::Focused(false) if !widget => window::on_blur(window),
                WindowEvent::Moved(position) if widget => {
                    widget::on_moved(window.app_handle(), *position);
                }
                _ => {}
            }
        })
        .setup(move |app| {
            // A menu bar app: no Dock icon (`Info.plist` sets `LSUIElement` for the bundle as well).
            #[cfg(target_os = "macos")]
            app.set_activation_policy(tauri::ActivationPolicy::Accessory);
            let handle = app.handle().clone();
            // The saved language labels the tray before the hub is up.
            let language = saved_config().map(|c| c.language).unwrap_or_default();
            let widget = widget::load_prefs();
            handle.state::<AppState>().with(|shared| {
                shared.config.language = language;
                shared.widget = widget;
            });
            tray::create(&handle)?;
            widget::restore(&handle);
            metrics::spawn(handle.clone());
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
            let hub = Arc::downgrade(&handle.hub());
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
                while let Some(snapshot) = next_snapshot(&mut snapshots, &hub).await {
                    publish(&app, &snapshot);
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

async fn next_snapshot(
    snapshots: &mut Receiver<HubSnapshot>,
    hub: &Weak<CentralHub>,
) -> Option<HubSnapshot> {
    match snapshots.recv().await {
        Ok(snapshot) => Some(snapshot),
        Err(RecvError::Lagged(_)) => {
            // Subscribe before reading current state, dropping stale queued snapshots without missing new ones.
            *snapshots = snapshots.resubscribe();
            Some(hub.upgrade()?.snapshot())
        }
        Err(RecvError::Closed) => None,
    }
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

#[cfg(test)]
mod tests {
    use super::*;
    use tokencat_daemon::core::{IngestEvent, ProviderKind, SessionUpsert, SourceKind};
    use tokio::sync::broadcast;

    #[tokio::test]
    async fn pending_update_lookup_releases_the_runtime_lock() {
        use tokencat_daemon::updater::{ClientConfig, GithubUpdateClient, Platform};
        use tokencat_daemon::{CollectorSet, UpdateSource};
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        use tokio::net::TcpListener;

        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let mut config = ClientConfig::new(Platform::Windows);
        config.api_base = format!("http://{}", listener.local_addr().unwrap());
        let client = GithubUpdateClient::new(config, "1.0.0");
        let handle = CentralRuntime::start(RuntimeOptions {
            config: ConfigSource::InMemory(HubConfig::default()),
            collectors: CollectorSet::NONE,
            update_source: UpdateSource::Custom(Arc::new(client)),
            ..RuntimeOptions::default()
        })
        .await
        .unwrap();
        let state = AppState::new();
        *state.runtime.lock().await = Some(handle);
        for use_cached in [false, true] {
            let check = crate::update::check_update(&state, use_cached);
            tokio::pin!(check);
            let (mut socket, _) = tokio::select! {
                connection = listener.accept() => connection.unwrap(),
                result = &mut check => panic!("update check ended before HTTP request: {result:?}"),
            };
            let mut buf = [0; 1024];
            assert!(socket.read(&mut buf).await.unwrap() > 0);
            assert!(state.runtime.try_lock().is_ok());
            socket
                .write_all(
                    b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
                )
                .await
                .unwrap();
            assert!(!check.await.unwrap().update_available);
        }
        state.runtime.into_inner().unwrap().shutdown().await;
    }

    #[tokio::test]
    async fn lagged_snapshot_receiver_recovers_current_hub_state_and_skips_backlog() {
        let hub = Arc::new(CentralHub::new(HubConfig::default()));
        let weak = Arc::downgrade(&hub);
        let (tx, mut rx) = broadcast::channel(1);
        let old = hub.snapshot();
        tx.send(old.clone()).unwrap();
        tx.send(old.clone()).unwrap();
        let session = SessionUpsert::new(
            SourceKind::Otlp,
            "current",
            ProviderKind::Codex,
            old.generated_at,
        );
        hub.ingest(IngestEvent::SessionUpsert(session));
        let recovered = next_snapshot(&mut rx, &weak).await.unwrap();
        assert_eq!(recovered.sessions[0].id, "current");
        assert!(matches!(
            rx.try_recv(),
            Err(broadcast::error::TryRecvError::Empty)
        ));
        drop(tx);
        assert!(next_snapshot(&mut rx, &weak).await.is_none());
    }
}
