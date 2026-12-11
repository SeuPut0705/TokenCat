//! [`UpdateCollector`]: checks for updates in the background while `auto_check_updates` is on.
//!
//! The schedule is the v0.x one: a check at start, then every 15 minutes; after errors 1, 2, 4 and 8 minutes
//! before returning to 15 (unauthenticated GitHub allows 60 requests an hour per address). Each successful check
//! emits [`IngestEvent::UpdateStatusChanged`], and every attempt a [`IngestEvent::CollectorHeartbeat`].

use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use chrono::Utc;
use tokencat_core::{
    Collector, CollectorContext, CollectorError, CollectorHealth, HubConfig, IngestEvent,
    SourceKind, UpdateClient,
};

/// Name in [`CollectorHealth::name`].
pub const COLLECTOR_NAME: &str = "updater";

/// Timing of [`UpdateCollector`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CheckSchedule {
    /// Between successful checks.
    pub interval: Duration,
    /// First retry delay after an error; doubles per error in a row, capped at `interval`.
    pub first_retry: Duration,
}

impl Default for CheckSchedule {
    fn default() -> Self {
        Self {
            interval: Duration::from_secs(15 * 60),
            first_retry: Duration::from_secs(60),
        }
    }
}

impl CheckSchedule {
    /// Delay before the next check after `failures` errors in a row (0 = last check succeeded).
    pub fn delay(&self, failures: u32) -> Duration {
        if failures == 0 {
            return self.interval;
        }
        let factor = 1u32 << (failures.min(5) - 1);
        self.first_retry.saturating_mul(factor).min(self.interval)
    }
}

/// Periodic update checks as a [`Collector`].
pub struct UpdateCollector {
    client: Arc<dyn UpdateClient>,
    current_version: String,
    schedule: CheckSchedule,
}

impl UpdateCollector {
    pub fn new(client: Arc<dyn UpdateClient>, current_version: impl Into<String>) -> Self {
        Self {
            client,
            current_version: current_version.into(),
            schedule: CheckSchedule::default(),
        }
    }

    pub fn with_schedule(mut self, schedule: CheckSchedule) -> Self {
        self.schedule = schedule;
        self
    }
}

#[async_trait]
impl Collector for UpdateCollector {
    fn name(&self) -> &str {
        COLLECTOR_NAME
    }

    /// Update status carries no session; the updater is a local producer like `/v1/events`.
    fn source_kind(&self) -> SourceKind {
        SourceKind::LocalEventPush
    }

    fn enabled(&self, config: &HubConfig) -> bool {
        config.auto_check_updates
    }

    async fn run(&self, ctx: CollectorContext) -> Result<(), CollectorError> {
        if !self.enabled(&ctx.config) {
            return Err(CollectorError::Disabled);
        }
        let mut failures = 0u32;
        let mut events = 0u64;
        loop {
            let check = tokio::select! {
                _ = ctx.shutdown.cancelled() => return Ok(()),
                result = self.client.check(&self.current_version) => result,
            };
            let detail = match check {
                Ok(info) => {
                    failures = 0;
                    let detail = match (&info.latest_version, info.update_available) {
                        (Some(latest), true) => format!("update {latest} available"),
                        (Some(latest), false) => format!("up to date (latest {latest})"),
                        (None, _) => "no published release".to_owned(),
                    };
                    ctx.emit(IngestEvent::UpdateStatusChanged(info)).await?;
                    events += 1;
                    detail
                }
                Err(error) => {
                    failures = failures.saturating_add(1);
                    tracing::debug!(%error, failures, "update check failed");
                    format!("check failed: {error}")
                }
            };
            ctx.emit(IngestEvent::CollectorHeartbeat(CollectorHealth {
                name: COLLECTOR_NAME.to_owned(),
                enabled: true,
                healthy: failures == 0,
                last_heartbeat: Some(Utc::now()),
                detail: Some(detail),
                events_ingested: events,
            }))
            .await?;
            tokio::select! {
                _ = ctx.shutdown.cancelled() => return Ok(()),
                _ = tokio::time::sleep(self.schedule.delay(failures)) => {}
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::{Path, PathBuf};
    use std::sync::Mutex;
    use tokencat_core::{UpdateError, UpdateInfo};
    use tokio::sync::mpsc;
    use tokio_util::sync::CancellationToken;

    /// Answers from a script: `Ok(latest)` or an error, then repeats the last answer.
    struct Scripted(Mutex<Vec<Result<&'static str, ()>>>);

    #[async_trait]
    impl UpdateClient for Scripted {
        async fn check(&self, current: &str) -> Result<UpdateInfo, UpdateError> {
            let mut script = self.0.lock().unwrap();
            let next = if script.len() > 1 {
                script.remove(0)
            } else {
                script[0]
            };
            next.map(|latest| UpdateInfo {
                current_version: current.to_owned(),
                latest_version: Some(latest.to_owned()),
                update_available: crate::version::is_newer(latest, current),
                release_url: None,
                asset_name: None,
                download_url: None,
                sha256: None,
                release_notes: None,
                checked_at: Utc::now(),
            })
            .map_err(|()| UpdateError::Network("offline".to_owned()))
        }

        async fn download(&self, _: &UpdateInfo, _: &Path) -> Result<PathBuf, UpdateError> {
            Err(UpdateError::NoAsset)
        }
    }

    fn context(
        config: HubConfig,
    ) -> (
        CollectorContext,
        mpsc::Receiver<IngestEvent>,
        CancellationToken,
    ) {
        let (tx, rx) = mpsc::channel(16);
        let shutdown = CancellationToken::new();
        let ctx = CollectorContext {
            events: tx,
            shutdown: shutdown.clone(),
            config: Arc::new(config),
        };
        (ctx, rx, shutdown)
    }

    #[test]
    fn backoff_matches_v0() {
        let s = CheckSchedule::default();
        let minutes: Vec<u64> = (0..7).map(|f| s.delay(f).as_secs() / 60).collect();
        assert_eq!(minutes, [15, 1, 2, 4, 8, 15, 15]);
    }

    #[tokio::test]
    async fn emits_status_and_heartbeats_with_backoff_until_shutdown() {
        let client = Arc::new(Scripted(Mutex::new(vec![Err(()), Ok("2.0.0")])));
        let collector = Arc::new(UpdateCollector::new(client, "0.26.0").with_schedule(
            CheckSchedule {
                interval: Duration::from_millis(30),
                first_retry: Duration::from_millis(5),
            },
        ));
        let (ctx, mut rx, shutdown) = context(HubConfig::default());
        assert!(collector.enabled(&ctx.config));
        let task = tokio::spawn({
            let collector = collector.clone();
            async move { collector.run(ctx).await }
        });

        let Some(IngestEvent::CollectorHeartbeat(failed)) = rx.recv().await else {
            panic!()
        };
        assert!(!failed.healthy);
        assert!(failed.detail.unwrap().contains("offline"));
        let Some(IngestEvent::UpdateStatusChanged(info)) = rx.recv().await else {
            panic!()
        };
        assert!(info.update_available);
        assert_eq!(info.latest_version.as_deref(), Some("2.0.0"));
        let Some(IngestEvent::CollectorHeartbeat(ok)) = rx.recv().await else {
            panic!()
        };
        assert!(ok.healthy && ok.enabled);
        assert_eq!((ok.name.as_str(), ok.events_ingested), (COLLECTOR_NAME, 1));
        assert_eq!(ok.detail.as_deref(), Some("update 2.0.0 available"));
        // Keeps checking on the interval.
        assert!(matches!(
            rx.recv().await,
            Some(IngestEvent::UpdateStatusChanged(_))
        ));

        shutdown.cancel();
        task.await.unwrap().unwrap();
    }

    #[tokio::test]
    async fn disabled_by_config() {
        let collector =
            UpdateCollector::new(Arc::new(Scripted(Mutex::new(vec![Ok("2.0.0")]))), "0.26.0");
        let config = HubConfig {
            auto_check_updates: false,
            ..HubConfig::default()
        };
        assert!(!collector.enabled(&config));
        let (ctx, mut rx, _shutdown) = context(config);
        assert!(matches!(
            collector.run(ctx).await,
            Err(CollectorError::Disabled)
        ));
        assert!(rx.try_recv().is_err(), "no request, no event");
    }
}
