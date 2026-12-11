//! TokenCat v2 central hub runtime.
//!
//! Wires every collector crate into one [`CentralHub`]:
//!
//! | Collector | Crate | Source |
//! |---|---|---|
//! | [`IngestServer`](tokencat_ingest::IngestServer) | `tokencat-ingest` | OTLP/HTTP JSON, `POST /v1/events`, hub API + SSE |
//! | [`OsLlmDetector`](tokencat_detectors::OsLlmDetector) | `tokencat-detectors` | OS sockets to LLM endpoints |
//! | [`FileWatcherCollector`](tokencat_parsers::FileWatcherCollector) | `tokencat-parsers` | agent logs (native + WSL homes) |
//! | [`MomoCollector`](tokencat_parsers::MomoCollector) | `tokencat-parsers` | Momo CLI session list |
//! | [`UpdateCollector`](tokencat_updater::UpdateCollector) | `tokencat-updater` | GitHub release checks |
//!
//! Embed it (the Tauri app does) with [`CentralRuntime::start`] and drive the UI from the returned
//! [`RuntimeHandle`], or run the `tokencatd` binary (`--daemon`, `--snapshot`, `--self-test`).
//!
//! ```no_run
//! # async fn demo() -> Result<(), tokencat_daemon::DaemonError> {
//! use tokencat_daemon::{CentralRuntime, RuntimeOptions};
//!
//! let handle = CentralRuntime::start(RuntimeOptions::default()).await?;
//! let mut updates = handle.subscribe();
//! println!("cat is {:?}", handle.snapshot().cat_mood);
//! if let Ok(snapshot) = updates.recv().await {
//!     println!("{} sessions", snapshot.sessions.len());
//! }
//! handle.shutdown().await;
//! # Ok(())
//! # }
//! ```

pub mod config_store;
mod error;
mod http;
pub mod runtime;
pub mod self_test;
mod wsl;

pub use config_store::{
    ConfigOrigin, LoadedConfig, default_config_path, load_or_init_config, save_config,
};
pub use error::DaemonError;
pub use runtime::{
    CentralRuntime, CollectorSet, ConfigSource, RuntimeHandle, RuntimeOptions, ShutdownReport,
    UpdateSource,
};
pub use self_test::{SelfTestReport, run_self_test};

pub use tokencat_core::{CatMood, CentralHub, HubConfig, HubSnapshot, UpdateInfo};
pub use {
    tokencat_core as core, tokencat_detectors as detectors, tokencat_ingest as ingest,
    tokencat_parsers as parsers, tokencat_updater as updater,
};

/// The snapshot of a hub already serving on `config.bind_addr`, as pretty JSON; `None` when nothing (or
/// something that is not a TokenCat hub) answers there.
pub async fn fetch_live_snapshot(config: &HubConfig) -> Option<String> {
    let addr: std::net::SocketAddr = config.bind_addr.trim().parse().ok()?;
    let response = http::get(addr, "/v1/snapshot", std::time::Duration::from_secs(2))
        .await
        .ok()?;
    if response.status != 200 {
        return None;
    }
    let snapshot: HubSnapshot = serde_json::from_slice(&response.body).ok()?;
    serde_json::to_string_pretty(&snapshot).ok()
}
