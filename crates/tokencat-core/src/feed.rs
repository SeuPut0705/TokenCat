//! Rate-limited snapshot delivery for UIs.
//!
//! The hub broadcasts a full snapshot after every change. A log scan or an OTLP burst can make thousands of
//! changes per second, and pushing each one over IPC to a WebView (and redrawing the tray) freezes or
//! crashes it. [`SnapshotFeed`] hands out at most one snapshot per interval, always the newest one, and
//! never sits on a change: the last snapshot of a burst arrives at most one interval later.

use std::sync::{Arc, Weak};
use std::time::Duration;

use tokio::sync::broadcast::Receiver;
use tokio::sync::broadcast::error::{RecvError, TryRecvError};
use tokio::time::Instant;

use crate::hub::CentralHub;
use crate::model::HubSnapshot;

/// Default spacing between UI snapshots (about 5 per second).
pub const SNAPSHOT_MIN_INTERVAL: Duration = Duration::from_millis(200);

pub struct SnapshotFeed {
    rx: Receiver<HubSnapshot>,
    hub: Weak<CentralHub>,
    min_interval: Duration,
    last: Option<Instant>,
}

impl SnapshotFeed {
    /// Subscribes to `hub`. Take the initial snapshot after this so no change in between is lost.
    pub fn new(hub: &Arc<CentralHub>, min_interval: Duration) -> Self {
        Self::from_receiver(hub.subscribe(), Arc::downgrade(hub), min_interval)
    }

    pub fn from_receiver(
        rx: Receiver<HubSnapshot>,
        hub: Weak<CentralHub>,
        min_interval: Duration,
    ) -> Self {
        Self {
            rx,
            hub,
            min_interval,
            last: None,
        }
    }

    /// Records that the caller just delivered a snapshot itself (for example the initial one).
    pub fn mark_delivered(&mut self) {
        self.last = Some(Instant::now());
    }

    /// Waits for the next change and returns the newest snapshot, no sooner than `min_interval` after the
    /// previous one. `None` once the hub is gone.
    pub async fn next(&mut self) -> Option<HubSnapshot> {
        let mut latest = match self.rx.recv().await {
            Ok(snapshot) => snapshot,
            Err(RecvError::Lagged(_)) => self.current()?,
            Err(RecvError::Closed) => return None,
        };
        if let Some(last) = self.last {
            tokio::time::sleep_until(last + self.min_interval).await;
        }
        // Everything queued meanwhile is older than the newest: keep only that.
        loop {
            match self.rx.try_recv() {
                Ok(snapshot) => latest = snapshot,
                Err(TryRecvError::Lagged(_)) => {
                    latest = self.current()?;
                    break;
                }
                Err(TryRecvError::Empty | TryRecvError::Closed) => break,
            }
        }
        self.last = Some(Instant::now());
        Some(latest)
    }

    /// Drops the backlog and reads the hub's current state. Subscribing first means no later change is
    /// missed.
    fn current(&mut self) -> Option<HubSnapshot> {
        self.rx = self.rx.resubscribe();
        Some(self.hub.upgrade()?.snapshot())
    }
}

impl std::fmt::Debug for SnapshotFeed {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SnapshotFeed")
            .field("min_interval", &self.min_interval)
            .finish_non_exhaustive()
    }
}

#[cfg(test)]
mod tests {
    use chrono::Utc;

    use super::*;
    use crate::model::{HubConfig, IngestEvent, ProviderKind, SessionUpsert, SourceKind};

    fn session(hub: &CentralHub, id: &str) {
        let at = Utc::now();
        hub.ingest(IngestEvent::SessionUpsert(SessionUpsert::new(
            SourceKind::Otlp,
            id,
            ProviderKind::Codex,
            at,
        )));
    }

    #[tokio::test(start_paused = true)]
    async fn bursts_are_coalesced_and_the_latest_snapshot_still_arrives() {
        let hub = Arc::new(CentralHub::new(HubConfig::default()));
        let mut feed = SnapshotFeed::new(&hub, SNAPSHOT_MIN_INTERVAL);

        // The first change goes out at once.
        session(&hub, "s0");
        let start = Instant::now();
        let first = feed.next().await.unwrap();
        assert_eq!(first.sessions.len(), 1);
        assert_eq!(start.elapsed(), Duration::ZERO);

        // A burst of 500 changes (far beyond the broadcast buffer) yields one snapshot, one interval later,
        // carrying the final state.
        for i in 1..=500 {
            session(&hub, &format!("s{i}"));
        }
        let start = Instant::now();
        let burst = feed.next().await.unwrap();
        assert_eq!(start.elapsed(), SNAPSHOT_MIN_INTERVAL);
        assert_eq!(hub.snapshot().sessions, burst.sessions, "latest state");
        assert!(matches!(feed.rx.try_recv(), Err(TryRecvError::Empty)));

        // After a quiet spell the next change is delivered promptly.
        tokio::time::sleep(Duration::from_secs(1)).await;
        session(&hub, "after");
        let start = Instant::now();
        let after = feed.next().await.unwrap();
        assert_eq!(start.elapsed(), Duration::ZERO);
        assert!(after.sessions.iter().any(|s| s.id == "after"));

        drop(hub);
        assert!(feed.next().await.is_none(), "ends with the hub");
    }
}
