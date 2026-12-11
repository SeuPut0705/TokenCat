//! The central runtime: one [`CentralHub`] fed by every enabled collector.
//!
//! [`CentralRuntime::start`] creates the hub, the event channel and a shutdown token, then spawns
//!
//! - the **consumer** forwarding every [`IngestEvent`] from the channel into [`CentralHub::ingest`],
//! - the **ticker** calling [`CentralHub::tick`] every [`RuntimeOptions::tick_interval`],
//! - one **supervisor** per enabled collector, restarting it with backoff when it fails or panics.
//!
//! The returned [`RuntimeHandle`] is the API the Tauri app uses.

use std::fmt;
use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

use chrono::Utc;
use tokencat_core::{
    APP_VERSION, CentralHub, Collector, CollectorContext, CollectorError, CollectorHealth,
    HubConfig, HubSnapshot, IngestEvent, UpdateClient, UpdateInfo,
};
use tokencat_detectors::{EnvironmentResolver, OsLlmDetector, OsLlmDetectorConfig, SystemWslProbe};
use tokencat_ingest::{IngestOptions, IngestServer};
use tokencat_parsers::{FileWatcherCollector, MomoCollector, default_parsers};
use tokencat_updater::{GithubUpdateClient, UpdateCollector};
use tokio::sync::{broadcast, mpsc};
use tokio::task::JoinHandle;
use tokio_util::sync::CancellationToken;

use crate::DaemonError;
use crate::config_store::{ConfigOrigin, default_config_path, load_or_init_config};
use crate::wsl::{with_wsl_roots, wsl_parser_envs};

/// Name of the agent log collector in [`CollectorHealth::name`] (as reported by `tokencat-parsers`).
pub const FILE_WATCHER_NAME: &str = "file-watcher";

/// Where the runtime's [`HubConfig`] comes from.
#[derive(Debug, Clone, Default)]
pub enum ConfigSource {
    /// The standard OS path ([`default_config_path`]), created (migrating v0.x settings) on first run.
    #[default]
    Standard,
    /// A specific file, created (migrating v0.x settings) when missing.
    File(PathBuf),
    /// Use this config as is; nothing is read or written.
    InMemory(HubConfig),
}

/// Where update checks go.
#[derive(Clone, Default)]
pub enum UpdateSource {
    /// GitHub Releases for the running platform ([`GithubUpdateClient::for_current_platform`]); none where
    /// TokenCat ships no asset.
    #[default]
    Github,
    /// An injected client (tests, mirrors).
    Custom(Arc<dyn UpdateClient>),
    /// No update checks at all.
    Disabled,
}

impl fmt::Debug for UpdateSource {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            UpdateSource::Github => "Github",
            UpdateSource::Custom(_) => "Custom(..)",
            UpdateSource::Disabled => "Disabled",
        })
    }
}

/// Which collectors the host allows. A collector runs only when allowed here **and** enabled by the
/// [`HubConfig`] (`enable_os_detector`, `enable_momo`, `auto_check_updates`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CollectorSet {
    /// The loopback ingest server (OTLP, `/v1/events`, hub API + SSE).
    pub ingest: bool,
    pub os_detector: bool,
    /// Agent log files (native and WSL homes).
    pub file_watcher: bool,
    pub momo: bool,
    pub updater: bool,
}

impl CollectorSet {
    pub const ALL: CollectorSet = CollectorSet {
        ingest: true,
        os_detector: true,
        file_watcher: true,
        momo: true,
        updater: true,
    };

    pub const NONE: CollectorSet = CollectorSet {
        ingest: false,
        os_detector: false,
        file_watcher: false,
        momo: false,
        updater: false,
    };
}

impl Default for CollectorSet {
    fn default() -> Self {
        Self::ALL
    }
}

/// Options for [`CentralRuntime::start`].
#[derive(Clone)]
pub struct RuntimeOptions {
    pub config: ConfigSource,
    /// v0.x settings files to migrate on first run; `None` = [`tokencat_updater::legacy_settings_paths`].
    pub legacy_settings_paths: Option<Vec<PathBuf>>,
    pub collectors: CollectorSet,
    pub update_source: UpdateSource,
    /// Also watch agent logs in the homes of running WSL distros (Windows only).
    pub probe_wsl: bool,
    /// Additional collectors, supervised like the built-in ones.
    pub extra_collectors: Vec<Arc<dyn Collector>>,
    /// How often [`CentralHub::tick`] runs.
    pub tick_interval: Duration,
    /// How long [`RuntimeHandle::shutdown`] waits for collectors before aborting them.
    pub shutdown_timeout: Duration,
    /// Capacity of the collector → hub event channel.
    pub event_capacity: usize,
}

impl Default for RuntimeOptions {
    fn default() -> Self {
        Self {
            config: ConfigSource::Standard,
            legacy_settings_paths: None,
            collectors: CollectorSet::ALL,
            update_source: UpdateSource::Github,
            probe_wsl: true,
            extra_collectors: Vec::new(),
            tick_interval: Duration::from_secs(5),
            shutdown_timeout: Duration::from_secs(5),
            event_capacity: 1024,
        }
    }
}

impl fmt::Debug for RuntimeOptions {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let extra: Vec<&str> = self.extra_collectors.iter().map(|c| c.name()).collect();
        f.debug_struct("RuntimeOptions")
            .field("config", &self.config)
            .field("legacy_settings_paths", &self.legacy_settings_paths)
            .field("collectors", &self.collectors)
            .field("update_source", &self.update_source)
            .field("probe_wsl", &self.probe_wsl)
            .field("extra_collectors", &extra)
            .field("tick_interval", &self.tick_interval)
            .field("shutdown_timeout", &self.shutdown_timeout)
            .field("event_capacity", &self.event_capacity)
            .finish()
    }
}

/// Starts the central runtime.
#[derive(Debug)]
pub struct CentralRuntime;

impl CentralRuntime {
    /// Loads (or creates) the config, binds the ingest server and spawns every enabled collector.
    ///
    /// Must be called inside a Tokio runtime with the time and I/O drivers enabled. Fails when the config is
    /// unreadable or invalid, or when the ingest port is taken (usually another TokenCat hub).
    pub async fn start(options: RuntimeOptions) -> Result<RuntimeHandle, DaemonError> {
        let (config, config_path, config_origin) = resolve_config(&options)?;
        let config = Arc::new(config);
        let hub = Arc::new(CentralHub::new((*config).clone()));
        let shutdown = CancellationToken::new();
        let (tx, rx) = mpsc::channel::<IngestEvent>(options.event_capacity.max(1));

        let ingest = if options.collectors.ingest {
            let server =
                IngestServer::bind(hub.clone(), IngestOptions::from_config(&config)?).await?;
            Some(Arc::new(server))
        } else {
            None
        };
        let ingest_addr = ingest.as_ref().map(|s| s.local_addr());

        let update_client: Option<Arc<dyn UpdateClient>> = match &options.update_source {
            UpdateSource::Github => GithubUpdateClient::for_current_platform(APP_VERSION)
                .map(|c| Arc::new(c) as Arc<dyn UpdateClient>),
            UpdateSource::Custom(client) => Some(client.clone()),
            UpdateSource::Disabled => None,
        };

        let consumer = tokio::spawn(consume(hub.clone(), rx));
        let ticker = tokio::spawn(tick_loop(
            hub.clone(),
            options.tick_interval,
            shutdown.clone(),
        ));

        let ctx = CollectorContext {
            events: tx,
            shutdown: shutdown.clone(),
            config: config.clone(),
        };
        let mut collectors: Vec<Arc<dyn Collector>> = Vec::new();
        if let Some(server) = ingest {
            collectors.push(server);
        }
        if options.collectors.os_detector {
            let detector_config = OsLlmDetectorConfig::default().ignore_processes(["tokencatd"]);
            collectors.push(Arc::new(OsLlmDetector::new(detector_config)));
        }
        if options.collectors.momo {
            collectors.push(Arc::new(MomoCollector::default()));
        }
        if options.collectors.updater
            && let Some(client) = &update_client
        {
            collectors.push(Arc::new(UpdateCollector::new(client.clone(), APP_VERSION)));
        }
        collectors.extend(options.extra_collectors.iter().cloned());

        let mut tasks = Vec::new();
        for collector in collectors {
            if !collector.enabled(&config) {
                report_disabled(&hub, collector.name());
                continue;
            }
            let name = collector.name().to_owned();
            tasks.push((name, tokio::spawn(supervise(collector, ctx.clone()))));
        }
        if options.collectors.file_watcher {
            let ctx = ctx.clone();
            let probe_wsl = options.probe_wsl;
            let task = tokio::spawn(async move {
                // `wsl.exe` can take seconds: resolve the roots off the startup path.
                let config = ctx.config.clone();
                let resolve = tokio::task::spawn_blocking(move || file_watcher(&config, probe_wsl));
                let collector = tokio::select! {
                    () = ctx.shutdown.cancelled() => return,
                    built = resolve => match built {
                        Ok(collector) => collector,
                        Err(err) => {
                            tracing::warn!(%err, "file watcher setup failed");
                            return;
                        }
                    },
                };
                supervise(collector, ctx).await;
            });
            tasks.push((FILE_WATCHER_NAME.to_owned(), task));
        }
        drop(ctx);

        tracing::info!(
            version = APP_VERSION,
            ingest = ?ingest_addr,
            collectors = ?tasks.iter().map(|(n, _)| n.as_str()).collect::<Vec<_>>(),
            "central runtime started"
        );
        Ok(RuntimeHandle {
            hub,
            config,
            config_path,
            config_origin,
            ingest_addr,
            update_client,
            shutdown,
            shutdown_timeout: options.shutdown_timeout,
            tasks: Some(Tasks {
                collectors: tasks,
                consumer,
                ticker,
            }),
        })
    }
}

fn resolve_config(
    options: &RuntimeOptions,
) -> Result<(HubConfig, Option<PathBuf>, Option<ConfigOrigin>), DaemonError> {
    let path = match &options.config {
        ConfigSource::InMemory(config) => {
            config.validate()?;
            return Ok((config.clone(), None, None));
        }
        ConfigSource::Standard => default_config_path().ok_or(DaemonError::NoConfigDir)?,
        ConfigSource::File(path) => path.clone(),
    };
    let legacy = options
        .legacy_settings_paths
        .clone()
        .unwrap_or_else(tokencat_updater::legacy_settings_paths);
    let loaded = load_or_init_config(&path, &legacy)?;
    if let ConfigOrigin::Migrated { from, applied } = &loaded.origin {
        tracing::info!(from = %from.display(), ?applied, "migrated v0.x settings");
    }
    Ok((loaded.config, Some(loaded.path), Some(loaded.origin)))
}

/// The agent log collector over the native environment (process env + `env_overrides`) and WSL homes.
fn file_watcher(config: &HubConfig, probe_wsl: bool) -> Arc<dyn Collector> {
    let resolver = EnvironmentResolver::from_process(&config.env_overrides);
    let wsl_homes = if probe_wsl {
        resolver.wsl_homes(&SystemWslProbe::default())
    } else {
        Vec::new()
    };
    if !wsl_homes.is_empty() {
        tracing::info!(count = wsl_homes.len(), "watching agent logs in WSL homes");
    }
    let parsers = with_wsl_roots(default_parsers(), wsl_parser_envs(&wsl_homes));
    Arc::new(FileWatcherCollector::new(resolver.parser_env(), parsers))
}

fn report_disabled(hub: &CentralHub, name: &str) {
    hub.ingest(IngestEvent::CollectorHeartbeat(CollectorHealth {
        name: name.to_owned(),
        enabled: false,
        healthy: true,
        last_heartbeat: Some(Utc::now()),
        detail: Some("disabled in settings".to_owned()),
        events_ingested: 0,
    }));
}

async fn consume(hub: Arc<CentralHub>, mut rx: mpsc::Receiver<IngestEvent>) {
    // Ends once every collector (and so every sender) is gone, after draining what they sent.
    while let Some(event) = rx.recv().await {
        hub.ingest(event);
    }
}

async fn tick_loop(hub: Arc<CentralHub>, every: Duration, shutdown: CancellationToken) {
    let mut interval = tokio::time::interval(every.max(Duration::from_millis(10)));
    interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    loop {
        tokio::select! {
            () = shutdown.cancelled() => return,
            _ = interval.tick() => {
                hub.tick(Utc::now());
            }
        }
    }
}

/// First restart delay after a failure; doubles per failure in a row up to [`MAX_RESTART_DELAY`].
const FIRST_RESTART_DELAY: Duration = Duration::from_secs(1);
const MAX_RESTART_DELAY: Duration = Duration::from_secs(60);
/// A run lasting this long resets the failure streak.
const HEALTHY_RUN: Duration = Duration::from_secs(120);

/// Aborts the task when dropped, so aborting a supervisor also stops the collector it runs.
struct AbortOnDrop<T>(JoinHandle<T>);

impl<T> Drop for AbortOnDrop<T> {
    fn drop(&mut self) {
        self.0.abort();
    }
}

/// Runs `collector` until shutdown, restarting it with exponential backoff when it fails or panics.
async fn supervise(collector: Arc<dyn Collector>, ctx: CollectorContext) {
    let name = collector.name().to_owned();
    let mut failures = 0u32;
    loop {
        let started = Instant::now();
        let mut run = {
            let collector = collector.clone();
            let ctx = ctx.clone();
            AbortOnDrop(tokio::spawn(async move { collector.run(ctx).await }))
        };
        let error = match (&mut run.0).await {
            Ok(Ok(())) => return,
            Ok(Err(CollectorError::ChannelClosed)) => return,
            Ok(Err(CollectorError::Disabled)) => {
                tracing::info!(collector = %name, "collector disabled");
                return;
            }
            Ok(Err(err)) => err.to_string(),
            Err(join) if join.is_panic() => "collector panicked".to_owned(),
            Err(join) => join.to_string(),
        };
        if ctx.shutdown.is_cancelled() {
            return;
        }
        if started.elapsed() >= HEALTHY_RUN {
            failures = 0;
        }
        failures = failures.saturating_add(1);
        let delay = FIRST_RESTART_DELAY
            .saturating_mul(1 << (failures - 1).min(6))
            .min(MAX_RESTART_DELAY);
        tracing::warn!(collector = %name, %error, ?delay, "collector failed; restarting");
        let health = IngestEvent::CollectorHeartbeat(CollectorHealth {
            name: name.clone(),
            enabled: true,
            healthy: false,
            last_heartbeat: Some(Utc::now()),
            detail: Some(format!("restarting in {}s: {error}", delay.as_secs())),
            events_ingested: 0,
        });
        tokio::select! {
            () = ctx.shutdown.cancelled() => return,
            sent = ctx.emit(health) => if sent.is_err() { return },
        }
        tokio::select! {
            () = ctx.shutdown.cancelled() => return,
            () = tokio::time::sleep(delay) => {}
        }
    }
}

struct Tasks {
    collectors: Vec<(String, JoinHandle<()>)>,
    consumer: JoinHandle<()>,
    ticker: JoinHandle<()>,
}

/// Outcome of [`RuntimeHandle::shutdown`].
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ShutdownReport {
    /// Collectors that stopped on their own after the shutdown signal.
    pub stopped: Vec<String>,
    /// Collectors that did not stop within the timeout and were aborted.
    pub aborted: Vec<String>,
    /// Whether the event channel was fully drained into the hub.
    pub drained: bool,
}

impl ShutdownReport {
    /// Everything stopped on its own and every event reached the hub.
    pub fn is_clean(&self) -> bool {
        self.aborted.is_empty() && self.drained
    }
}

/// A running central runtime. The Tauri app keeps one for its lifetime.
///
/// Dropping the handle without [`RuntimeHandle::shutdown`] still signals every task to stop, but does not
/// wait for them.
pub struct RuntimeHandle {
    hub: Arc<CentralHub>,
    config: Arc<HubConfig>,
    config_path: Option<PathBuf>,
    config_origin: Option<ConfigOrigin>,
    ingest_addr: Option<SocketAddr>,
    update_client: Option<Arc<dyn UpdateClient>>,
    shutdown: CancellationToken,
    shutdown_timeout: Duration,
    tasks: Option<Tasks>,
}

impl fmt::Debug for RuntimeHandle {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("RuntimeHandle")
            .field("ingest_addr", &self.ingest_addr)
            .field("config_path", &self.config_path)
            .field("collectors", &self.collector_names())
            .finish_non_exhaustive()
    }
}

impl RuntimeHandle {
    /// The shared hub (for direct reads; collectors already feed it).
    pub fn hub(&self) -> Arc<CentralHub> {
        self.hub.clone()
    }

    /// The current state.
    pub fn snapshot(&self) -> HubSnapshot {
        self.hub.snapshot()
    }

    /// Receives a new snapshot after every hub change. Slow receivers get `Lagged` and skip ahead.
    pub fn subscribe(&self) -> broadcast::Receiver<HubSnapshot> {
        self.hub.subscribe()
    }

    /// The bound ingest address (real port when configured with port `0`); `None` without the ingest server.
    pub fn ingest_addr(&self) -> Option<SocketAddr> {
        self.ingest_addr
    }

    /// The config the runtime was started with.
    pub fn config(&self) -> HubConfig {
        (*self.config).clone()
    }

    /// The config file in use; `None` for [`ConfigSource::InMemory`].
    pub fn config_path(&self) -> Option<&std::path::Path> {
        self.config_path.as_deref()
    }

    /// How the config file was obtained this start (loaded, migrated from v0.x, created with defaults).
    pub fn config_origin(&self) -> Option<&ConfigOrigin> {
        self.config_origin.as_ref()
    }

    /// Names of the supervised collectors.
    pub fn collector_names(&self) -> Vec<String> {
        self.tasks
            .as_ref()
            .map(|t| t.collectors.iter().map(|(n, _)| n.clone()).collect())
            .unwrap_or_default()
    }

    /// Checks for an update right away (regardless of `auto_check_updates`) and publishes the result in the
    /// hub ([`HubSnapshot::update`]).
    /// The future owns its handles so callers can release the runtime lock before awaiting HTTP.
    pub fn check_update_now(
        &self,
    ) -> impl Future<Output = Result<UpdateInfo, DaemonError>> + Send + use<> {
        let client = self.update_client.clone();
        let shutdown = self.shutdown.clone();
        let hub = self.hub.clone();
        async move {
            let client = client.ok_or(DaemonError::UpdatesUnavailable)?;
            let info = tokio::select! {
                biased;
                () = shutdown.cancelled() => return Err(DaemonError::ShutDown),
                checked = client.check(APP_VERSION) => checked?,
            };
            hub.ingest(IngestEvent::UpdateStatusChanged(info.clone()));
            Ok(info)
        }
    }

    /// Stops every collector and waits (up to the shutdown timeout) for them and for the event channel to
    /// drain into the hub. Collectors still running at the deadline are aborted.
    pub async fn shutdown(mut self) -> ShutdownReport {
        self.shutdown.cancel();
        let Some(tasks) = self.tasks.take() else {
            return ShutdownReport::default();
        };
        let deadline = tokio::time::Instant::now() + self.shutdown_timeout;
        let mut report = ShutdownReport::default();
        for (name, mut task) in tasks.collectors {
            match tokio::time::timeout_at(deadline, &mut task).await {
                Ok(_) => report.stopped.push(name),
                Err(_) => {
                    task.abort();
                    let _ = task.await;
                    tracing::warn!(collector = %name, "collector did not stop in time; aborted");
                    report.aborted.push(name);
                }
            }
        }
        let mut consumer = tasks.consumer;
        // Every sender is gone now, so the consumer finishes once the channel is empty.
        report.drained = matches!(
            tokio::time::timeout_at(
                deadline.max(tokio::time::Instant::now() + Duration::from_secs(1)),
                &mut consumer,
            )
            .await,
            Ok(Ok(()))
        );
        if !report.drained {
            consumer.abort();
        }
        let _ = tasks.ticker.await;
        tracing::info!(?report, "central runtime stopped");
        report
    }
}

impl Drop for RuntimeHandle {
    fn drop(&mut self) {
        self.shutdown.cancel();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use async_trait::async_trait;
    use std::sync::atomic::{AtomicU32, Ordering};
    use tokencat_core::{ProviderKind, SessionUpsert, SourceKind, UpdateError};

    fn options() -> RuntimeOptions {
        RuntimeOptions {
            config: ConfigSource::InMemory(HubConfig {
                bind_addr: "127.0.0.1:0".into(),
                ..HubConfig::default()
            }),
            collectors: CollectorSet::NONE,
            update_source: UpdateSource::Disabled,
            probe_wsl: false,
            tick_interval: Duration::from_millis(20),
            ..RuntimeOptions::default()
        }
    }

    /// Fails on its first two runs, panics on the third, then emits a session and waits for shutdown.
    struct Flaky(AtomicU32);

    #[async_trait]
    impl Collector for Flaky {
        fn name(&self) -> &str {
            "flaky"
        }
        fn source_kind(&self) -> SourceKind {
            SourceKind::LocalEventPush
        }
        async fn run(&self, ctx: CollectorContext) -> Result<(), CollectorError> {
            match self.0.fetch_add(1, Ordering::SeqCst) {
                0 | 1 => Err(CollectorError::Other("boom".into())),
                2 => panic!("flaky collector panic (expected in test)"),
                _ => {
                    let mut up = SessionUpsert::new(
                        SourceKind::LocalEventPush,
                        "flaky-1",
                        ProviderKind::Codex,
                        Utc::now(),
                    );
                    up.label = Some("flaky".into());
                    ctx.emit(IngestEvent::SessionUpsert(up)).await?;
                    ctx.shutdown.cancelled().await;
                    Ok(())
                }
            }
        }
    }

    #[tokio::test(start_paused = true)]
    async fn supervisor_restarts_failed_and_panicked_collectors() {
        let flaky = Arc::new(Flaky(AtomicU32::new(0)));
        let handle = CentralRuntime::start(RuntimeOptions {
            extra_collectors: vec![flaky.clone()],
            ..options()
        })
        .await
        .unwrap();
        assert_eq!(handle.collector_names(), ["flaky"]);
        let mut rx = handle.subscribe();
        loop {
            let snap = rx.recv().await.unwrap();
            if snap.sessions.iter().any(|s| s.id == "flaky-1") {
                break;
            }
        }
        assert_eq!(flaky.0.load(Ordering::SeqCst), 4);
        let report = handle.shutdown().await;
        assert!(report.is_clean(), "{report:?}");
        assert_eq!(report.stopped, ["flaky"]);
    }

    struct Never;

    #[async_trait]
    impl Collector for Never {
        fn name(&self) -> &str {
            "never-stops"
        }
        fn source_kind(&self) -> SourceKind {
            SourceKind::LocalEventPush
        }
        async fn run(&self, _ctx: CollectorContext) -> Result<(), CollectorError> {
            std::future::pending().await
        }
    }

    #[tokio::test(start_paused = true)]
    async fn shutdown_aborts_collectors_that_ignore_the_token() {
        let handle = CentralRuntime::start(RuntimeOptions {
            extra_collectors: vec![Arc::new(Never)],
            shutdown_timeout: Duration::from_millis(200),
            ..options()
        })
        .await
        .unwrap();
        let report = handle.shutdown().await;
        assert_eq!(report.aborted, ["never-stops"]);
        assert!(report.drained);
    }

    #[tokio::test]
    async fn consumer_panic_is_reported_as_an_unclean_shutdown() {
        let mut handle = CentralRuntime::start(options()).await.unwrap();
        let tasks = handle.tasks.as_mut().unwrap();
        let finished = std::mem::replace(
            &mut tasks.consumer,
            tokio::spawn(async { panic!("consumer failed") }),
        );
        finished.await.unwrap();
        let report = handle.shutdown().await;
        assert!(!report.drained);
        assert!(!report.is_clean());
    }

    #[tokio::test]
    async fn config_disabled_collectors_are_reported_not_run() {
        struct Fixed;
        #[async_trait]
        impl UpdateClient for Fixed {
            async fn check(&self, current: &str) -> Result<UpdateInfo, UpdateError> {
                Ok(UpdateInfo {
                    current_version: current.into(),
                    latest_version: Some("9.9.9".into()),
                    update_available: true,
                    release_url: None,
                    asset_name: None,
                    download_url: None,
                    sha256: None,
                    release_notes: None,
                    checked_at: Utc::now(),
                })
            }
            async fn download(
                &self,
                _: &UpdateInfo,
                _: &std::path::Path,
            ) -> Result<PathBuf, UpdateError> {
                Err(UpdateError::NoAsset)
            }
        }
        let handle = CentralRuntime::start(RuntimeOptions {
            config: ConfigSource::InMemory(HubConfig {
                bind_addr: "127.0.0.1:0".into(),
                auto_check_updates: false,
                enable_momo: false,
                ..HubConfig::default()
            }),
            collectors: CollectorSet {
                updater: true,
                momo: true,
                ..CollectorSet::NONE
            },
            update_source: UpdateSource::Custom(Arc::new(Fixed)),
            ..options()
        })
        .await
        .unwrap();
        assert!(handle.collector_names().is_empty());
        let snap = handle.snapshot();
        for name in ["updater", "momo"] {
            let health = snap.collectors.iter().find(|c| c.name == name).unwrap();
            assert!(!health.enabled, "{name}");
        }
        assert!(snap.update.is_none());
        // A manual check still works and is published.
        let info = handle.check_update_now().await.unwrap();
        assert_eq!(info.latest_version.as_deref(), Some("9.9.9"));
        assert_eq!(handle.snapshot().update, Some(info));
        assert!(handle.ingest_addr().is_none());
        // A queued check does not borrow the runtime or prevent shutdown. Its result belongs to this hub.
        let next_check = handle.check_update_now();
        assert!(handle.shutdown().await.is_clean());
        assert!(matches!(next_check.await, Err(DaemonError::ShutDown)));
    }

    #[tokio::test]
    async fn ingest_bind_conflict_fails_start() {
        let first = CentralRuntime::start(RuntimeOptions {
            collectors: CollectorSet {
                ingest: true,
                ..CollectorSet::NONE
            },
            ..options()
        })
        .await
        .unwrap();
        let addr = first.ingest_addr().unwrap();
        assert_ne!(addr.port(), 0);
        let second = CentralRuntime::start(RuntimeOptions {
            config: ConfigSource::InMemory(HubConfig {
                bind_addr: addr.to_string(),
                ..HubConfig::default()
            }),
            collectors: CollectorSet {
                ingest: true,
                ..CollectorSet::NONE
            },
            ..options()
        })
        .await;
        assert!(matches!(second, Err(DaemonError::Ingest(_))));
        assert!(matches!(
            first.check_update_now().await,
            Err(DaemonError::UpdatesUnavailable)
        ));
        assert!(first.shutdown().await.is_clean());
    }
}
