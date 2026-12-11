//! Plug-in contracts between the daemon and the collector, parser and updater crates.
//!
//! - `tokencat-ingest` (OTLP, `/v1/events`), `tokencat-detectors` (OS network) and the log-watching side of
//!   `tokencat-parsers` implement [`Collector`]: they run until the shutdown token fires and push
//!   [`IngestEvent`]s into the daemon's channel.
//! - `tokencat-parsers` implements [`AgentParser`] once per agent; a log-watching collector opens one
//!   [`FileParser`] per log file and feeds it lines.
//! - `tokencat-updater` implements [`UpdateClient`].

use std::path::{Path, PathBuf};
use std::sync::Arc;

use async_trait::async_trait;
use chrono::{DateTime, Utc};
use thiserror::Error;
use tokio::sync::mpsc;
use tokio_util::sync::CancellationToken;

use crate::model::{HostEnvironment, HubConfig, IngestEvent, ProviderKind, SourceKind, UpdateInfo};

// ---------------------------------------------------------------------------------------------------------
// Collector
// ---------------------------------------------------------------------------------------------------------

/// What the daemon hands every collector.
#[derive(Debug, Clone)]
pub struct CollectorContext {
    /// Where to push events; the daemon forwards them to [`crate::CentralHub::ingest`].
    pub events: mpsc::Sender<IngestEvent>,
    /// Fires when the daemon shuts down or the collector is disabled. Collectors must return promptly.
    pub shutdown: CancellationToken,
    pub config: Arc<HubConfig>,
}

impl CollectorContext {
    /// Sends an event, returning `Err(CollectorError::ChannelClosed)` once the daemon stopped listening.
    pub async fn emit(&self, event: IngestEvent) -> Result<(), CollectorError> {
        self.events
            .send(event)
            .await
            .map_err(|_| CollectorError::ChannelClosed)
    }
}

/// Errors a collector run can end with.
#[derive(Debug, Error)]
pub enum CollectorError {
    #[error("event channel closed")]
    ChannelClosed,
    #[error("collector is disabled by config")]
    Disabled,
    #[error("i/o error: {0}")]
    Io(#[from] std::io::Error),
    #[error("{0}")]
    Other(String),
}

/// A long-running event source.
#[async_trait]
pub trait Collector: Send + Sync {
    /// Stable name shown in [`crate::CollectorHealth::name`].
    fn name(&self) -> &str;

    /// The source kind of the events this collector emits.
    fn source_kind(&self) -> SourceKind;

    /// Whether the collector should run under `config`.
    fn enabled(&self, config: &HubConfig) -> bool {
        let _ = config;
        true
    }

    /// Runs until `ctx.shutdown` is cancelled. Returning `Ok(())` means a clean stop; the daemon decides
    /// whether to restart on error. Should emit periodic [`IngestEvent::CollectorHeartbeat`]s.
    async fn run(&self, ctx: CollectorContext) -> Result<(), CollectorError>;
}

// ---------------------------------------------------------------------------------------------------------
// Agent log parsers
// ---------------------------------------------------------------------------------------------------------

/// Environment the parsers resolve their log roots from.
#[derive(Debug, Clone, Default)]
pub struct ParserEnv {
    pub home_dir: Option<PathBuf>,
    pub host_env: HostEnvironment,
    /// Process environment merged with [`HubConfig::env_overrides`] (overrides win).
    pub vars: std::collections::BTreeMap<String, String>,
}

impl ParserEnv {
    pub fn var(&self, key: &str) -> Option<&str> {
        self.vars.get(key).map(String::as_str)
    }
}

/// Errors from parsing one record.
#[derive(Debug, Error)]
pub enum ParseError {
    #[error("malformed record: {0}")]
    Malformed(String),
    #[error("unsupported format: {0}")]
    Unsupported(String),
}

/// Knows one agent's log layout.
pub trait AgentParser: Send + Sync {
    /// Stable parser name, for example `"claude-code"`.
    fn name(&self) -> &'static str;

    fn provider(&self) -> ProviderKind;

    /// Directories to watch for this agent's logs, honoring env overrides (for example `CLAUDE_CONFIG_DIR`).
    fn log_roots(&self, env: &ParserEnv) -> Vec<PathBuf>;

    /// True when `path` (under one of [`AgentParser::log_roots`]) is a log this parser reads.
    fn matches_path(&self, path: &Path) -> bool;

    /// Starts parsing one log file. The returned state keeps per-file cumulative counts.
    fn open(&self, path: &Path, env: &ParserEnv) -> Box<dyn FileParser>;
}

/// Incremental parser state for one log file.
///
/// Implementations must emit counts and states only, never prompt, response or tool content, and must not
/// produce a [`crate::SpeedMeasurement`] from log write timestamps.
pub trait FileParser: Send {
    /// Parses one complete line (without the newline). `observed_at` is when TokenCat read it; events should
    /// carry the record's own timestamp instead whenever the record has one, so replayed history is not
    /// counted as today's usage or as current activity.
    fn feed_line(
        &mut self,
        line: &str,
        observed_at: DateTime<Utc>,
    ) -> Result<Vec<IngestEvent>, ParseError>;

    /// Called when the file was deleted or rotated away.
    fn finish(&mut self, observed_at: DateTime<Utc>) -> Vec<IngestEvent> {
        let _ = observed_at;
        Vec::new()
    }
}

// ---------------------------------------------------------------------------------------------------------
// Updater
// ---------------------------------------------------------------------------------------------------------

/// Errors from update checks and downloads.
#[derive(Debug, Error)]
pub enum UpdateError {
    #[error("network error: {0}")]
    Network(String),
    #[error("unexpected release data: {0}")]
    InvalidRelease(String),
    #[error("checksum mismatch: expected {expected}, got {actual}")]
    ChecksumMismatch { expected: String, actual: String },
    #[error("no asset for this platform")]
    NoAsset,
    #[error("i/o error: {0}")]
    Io(#[from] std::io::Error),
}

/// Checks for and downloads new releases. Talks only to the project's release host and sends no user data.
#[async_trait]
pub trait UpdateClient: Send + Sync {
    /// Looks up the latest release for this platform.
    async fn check(&self, current_version: &str) -> Result<UpdateInfo, UpdateError>;

    /// Downloads the asset `info` describes into `dest_dir`, verifying [`UpdateInfo::sha256`] when present,
    /// and returns the downloaded file's path.
    async fn download(&self, info: &UpdateInfo, dest_dir: &Path) -> Result<PathBuf, UpdateError>;
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{CollectorHealth, SessionUpsert};

    struct Ticker;

    #[async_trait]
    impl Collector for Ticker {
        fn name(&self) -> &str {
            "ticker"
        }

        fn source_kind(&self) -> SourceKind {
            SourceKind::LocalEventPush
        }

        async fn run(&self, ctx: CollectorContext) -> Result<(), CollectorError> {
            let now = Utc::now();
            ctx.emit(IngestEvent::SessionUpsert(SessionUpsert::new(
                self.source_kind(),
                "t1",
                ProviderKind::Codex,
                now,
            )))
            .await?;
            ctx.emit(IngestEvent::CollectorHeartbeat(CollectorHealth {
                name: self.name().to_owned(),
                enabled: true,
                healthy: true,
                last_heartbeat: Some(now),
                detail: None,
                events_ingested: 1,
            }))
            .await?;
            ctx.shutdown.cancelled().await;
            Ok(())
        }
    }

    #[tokio::test]
    async fn collector_runs_through_dyn_trait_until_shutdown() {
        let (tx, mut rx) = mpsc::channel(8);
        let shutdown = CancellationToken::new();
        let ctx = CollectorContext {
            events: tx,
            shutdown: shutdown.clone(),
            config: Arc::new(HubConfig::default()),
        };
        let collector: Arc<dyn Collector> = Arc::new(Ticker);
        let task = tokio::spawn({
            let collector = collector.clone();
            async move { collector.run(ctx).await }
        });
        assert!(matches!(
            rx.recv().await,
            Some(IngestEvent::SessionUpsert(_))
        ));
        assert!(matches!(
            rx.recv().await,
            Some(IngestEvent::CollectorHeartbeat(_))
        ));
        shutdown.cancel();
        task.await.unwrap().unwrap();
    }
}
