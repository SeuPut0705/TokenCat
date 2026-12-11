//! Errors of the central runtime.

use std::path::PathBuf;

use thiserror::Error;
use tokencat_core::{CoreError, UpdateError};
use tokencat_ingest::IngestError;

/// Errors starting or driving the central runtime.
#[derive(Debug, Error)]
pub enum DaemonError {
    /// No standard config location on this machine (no `LOCALAPPDATA` / `HOME`).
    #[error("cannot determine the TokenCat config directory (no LOCALAPPDATA / HOME)")]
    NoConfigDir,
    #[error("config file {path}: {source}")]
    ConfigIo {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },
    #[error("config file {path} is not valid TokenCat v2 JSON: {source}")]
    ConfigParse {
        path: PathBuf,
        #[source]
        source: serde_json::Error,
    },
    #[error(transparent)]
    InvalidConfig(#[from] CoreError),
    /// The ingest server could not bind (port busy: another TokenCat hub is probably running).
    #[error("ingest server: {0}")]
    Ingest(#[from] IngestError),
    /// This runtime has no update client (unsupported platform or disabled by the host).
    #[error("update checks are not available in this runtime")]
    UpdatesUnavailable,
    #[error("update check failed: {0}")]
    Update(#[from] UpdateError),
    #[error("the runtime has shut down")]
    ShutDown,
    #[error("i/o error: {0}")]
    Io(#[from] std::io::Error),
    #[error("self-test failed: {0}")]
    SelfTest(String),
}
