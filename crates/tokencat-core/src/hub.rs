//! The central hub: fuses events from every source into one deduplicated session list and broadcasts a
//! [`HubSnapshot`] after each change.
//!
//! Fusion rules:
//!
//! - Session-aware sources (log parsers, OTLP, `/v1/events`, Momo) merge into one session per `session_id`.
//! - When a session-aware session carries a pid, any OS-detector stub for the same pid (same host namespace)
//!   is absorbed into it instead of being shown twice.
//! - Without an exact pid, a live agent hides its own OS-only helpers on the same host.
//!   This is a presentation rule, never a basis for assigning a pid or tokens to a session.
//! - Token counts and speeds are only ever copied from events, never invented. Daily totals count each
//!   token once: cumulative upserts contribute only their increase over what the hub already had.
//!
//! Recency rules (the live list shows what is happening now, not every log file on disk):
//!
//! - Busy sessions without activity for `idle_timeout_secs` become idle, even when their last event is
//!   replayed history.
//! - Sessions that are not busy and saw no activity for `stale_timeout_secs` leave the live list. OS-only
//!   stubs are dropped; session-aware sessions are *retired*: kept off the list (bounded by
//!   [`RETIRED_CAPACITY`]) so that a session coming back resumes its cumulative usage instead of counting
//!   it again as today's tokens. Replayed history still counts toward the day it happened.
//! - The snapshot shows every busy or waiting session plus at most [`MAX_RECENT_SESSIONS`] others, newest
//!   first, and folds OS-only stubs of the same executable and endpoint (helper processes) into one row.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::{PoisonError, RwLock, RwLockReadGuard, RwLockWriteGuard};

use chrono::{DateTime, Local, NaiveDate, Utc};
use tokio::sync::broadcast;

use crate::model::{
    ActivityState, CatMood, CollectorHealth, HostEnvironment, HubConfig, HubSnapshot, IngestEvent,
    OsLlmActivity, ProcessInfo, ProviderKind, SessionEnded, SessionRecord, SessionUpsert,
    SourceKind, SpeedMeasurement, TokenUsage, UpdateInfo, UsageDelta, os_session_id,
    sanitize_endpoint, sanitize_label,
};
use crate::{APP_VERSION, SNAPSHOT_SCHEMA_VERSION, pricing};

/// Busy sessions at or above this count make the cat [`CatMood::Hyper`].
pub const HYPER_SESSION_COUNT: usize = 3;
/// Aggregate measured output speed (tokens/s) at or above which the cat is [`CatMood::Hyper`].
pub const HYPER_TPS: f64 = 120.0;

const BROADCAST_CAPACITY: usize = 64;
/// Not-busy sessions the snapshot lists besides every busy or waiting one.
pub const MAX_RECENT_SESSIONS: usize = 15;
/// Retired sessions remembered so a returning session does not count its cumulative usage twice.
pub const RETIRED_CAPACITY: usize = 4096;

/// Thread-safe session hub. Share it as `Arc<CentralHub>`.
#[derive(Debug)]
pub struct CentralHub {
    config: HubConfig,
    state: RwLock<HubState>,
    tx: broadcast::Sender<HubSnapshot>,
    clock: fn() -> DateTime<Utc>,
}

#[derive(Debug, Default)]
struct HubState {
    sessions: BTreeMap<String, SessionRecord>,
    /// Sessions that left the live list; see the module docs.
    retired: BTreeMap<String, SessionRecord>,
    collectors: BTreeMap<String, CollectorHealth>,
    update: Option<UpdateInfo>,
    daily: DailyTotals,
}

/// Token and cost totals for one local calendar day.
#[derive(Debug, Default)]
struct DailyTotals {
    day: Option<NaiveDate>,
    tokens: u64,
    cost_usd: Option<f64>,
}

fn local_day(at: DateTime<Utc>) -> NaiveDate {
    at.with_timezone(&Local).date_naive()
}

impl DailyTotals {
    /// Moves to `day` (resetting) when it is later than the tracked day. Returns whether totals were cleared.
    fn roll_to(&mut self, day: NaiveDate) -> bool {
        if self.day.is_some_and(|current| current >= day) {
            return false;
        }
        let visible = self.tokens > 0 || self.cost_usd.is_some();
        *self = DailyTotals {
            day: Some(day),
            tokens: 0,
            cost_usd: None,
        };
        visible
    }

    /// Counts `delta` toward the day of `at`; usage from an earlier day is not today's.
    fn add(
        &mut self,
        at: DateTime<Utc>,
        provider: &ProviderKind,
        model: Option<&str>,
        delta: &TokenUsage,
    ) {
        let day = local_day(at);
        self.roll_to(day);
        if self.day != Some(day) || delta.is_empty() {
            return;
        }
        self.tokens = self.tokens.saturating_add(delta.total_tokens());
        if let Some(cost) = pricing::effective_cost(provider, model, delta) {
            self.cost_usd = Some(self.cost_usd.unwrap_or(0.0) + cost);
        }
    }
}

impl CentralHub {
    pub fn new(config: HubConfig) -> Self {
        Self::with_clock(config, Utc::now)
    }

    /// A hub that judges recency against `clock` instead of the system time (for tests and replays).
    pub fn with_clock(config: HubConfig, clock: fn() -> DateTime<Utc>) -> Self {
        let (tx, _) = broadcast::channel(BROADCAST_CAPACITY);
        Self {
            config,
            state: RwLock::new(HubState::default()),
            tx,
            clock,
        }
    }

    pub fn config(&self) -> &HubConfig {
        &self.config
    }

    /// Receives a snapshot after every change. Slow receivers skip to newer snapshots (`Lagged`).
    pub fn subscribe(&self) -> broadcast::Receiver<HubSnapshot> {
        self.tx.subscribe()
    }

    /// The current state.
    pub fn snapshot(&self) -> HubSnapshot {
        self.read().snapshot((self.clock)(), &self.config)
    }

    /// One session by id, as the snapshot would show it; also finds sessions retired from the live list.
    pub fn session(&self, id: &str) -> Option<SessionRecord> {
        let state = self.read();
        state
            .sessions
            .get(id)
            .or_else(|| state.retired.get(id))
            .map(present_session)
    }

    /// Applies one event. Returns whether anything changed (and a snapshot was broadcast).
    pub fn ingest(&self, event: IngestEvent) -> bool {
        let now = (self.clock)();
        let snapshot = {
            let mut state = self.write();
            if !state.apply(event, now, &self.config) {
                return false;
            }
            // Building a snapshot clones every listed session: skip it when nobody listens.
            if self.tx.receiver_count() == 0 {
                return true;
            }
            state.snapshot(now, &self.config)
        };
        let _ = self.tx.send(snapshot);
        true
    }

    /// Time-based housekeeping; call every few seconds. Idles busy sessions after `idle_timeout_secs`
    /// without activity, drops OS-only stubs and finished or failed sessions after `stale_timeout_secs`,
    /// and starts a new day's totals at local midnight. Returns whether anything changed.
    pub fn tick(&self, now: DateTime<Utc>) -> bool {
        let snapshot = {
            let mut state = self.write();
            if !state.tick(now, &self.config) {
                return false;
            }
            state.snapshot((self.clock)(), &self.config)
        };
        let _ = self.tx.send(snapshot);
        true
    }

    fn read(&self) -> RwLockReadGuard<'_, HubState> {
        self.state.read().unwrap_or_else(PoisonError::into_inner)
    }

    fn write(&self) -> RwLockWriteGuard<'_, HubState> {
        self.state.write().unwrap_or_else(PoisonError::into_inner)
    }
}

/// Aggregate cat mood for a set of sessions: an error alerts; busy sessions work (hyper when many or fast);
/// otherwise a waiting session waits, an open one idles, and nothing open sleeps.
pub fn compute_cat_mood(sessions: &[SessionRecord]) -> CatMood {
    if sessions.iter().any(|s| s.state == ActivityState::Error) {
        return CatMood::Alert;
    }
    let busy = sessions.iter().filter(|s| s.state.is_busy()).count();
    if busy > 0 {
        let fast = aggregate_measured_tps(sessions).is_some_and(|tps| tps >= HYPER_TPS);
        return if busy >= HYPER_SESSION_COUNT || fast {
            CatMood::Hyper
        } else {
            CatMood::Working
        };
    }
    if sessions.iter().any(|s| s.state == ActivityState::Waiting) {
        CatMood::Waiting
    } else if sessions.iter().any(|s| s.state == ActivityState::Idle) {
        CatMood::Idle
    } else {
        CatMood::Sleeping
    }
}

/// Sum of measured speeds of busy sessions; `None` when no busy session has a measured speed.
pub fn aggregate_measured_tps(sessions: &[SessionRecord]) -> Option<f64> {
    sessions
        .iter()
        .filter(|s| s.state.is_busy())
        .filter_map(|s| s.speed.output_tps())
        .fold(None, |sum, tps| Some(sum.unwrap_or(0.0) + tps))
}

/// Label shown when no source supplied one.
fn default_label(record: &SessionRecord) -> String {
    let workspace = record
        .workspace
        .as_deref()
        .and_then(|w| w.trim_end_matches(['/', '\\']).rsplit(['/', '\\']).next())
        .filter(|name| !name.is_empty());
    match workspace {
        Some(name) => sanitize_label(&format!("{} · {name}", record.provider)),
        None => record.provider.display_name().to_owned(),
    }
}

/// The snapshot view of a stored session: default label filled in and, when the source reported no cost,
/// the list-price estimate (still `None` for unknown or local models).
fn present_session(record: &SessionRecord) -> SessionRecord {
    let mut view = record.clone();
    if view.label.is_empty() {
        view.label = default_label(&view);
    }
    if let Some(usage) = view.usage.as_mut()
        && usage.cost_usd.is_none()
    {
        usage.cost_usd = pricing::effective_cost(&view.provider, view.model.as_deref(), usage);
    }
    view
}

fn new_record(id: &str, provider: ProviderKind, at: DateTime<Utc>) -> SessionRecord {
    SessionRecord {
        id: id.to_owned(),
        label: String::new(),
        provider,
        model: None,
        state: ActivityState::Idle,
        usage: None,
        speed: SpeedMeasurement::unmeasured(),
        sources: Default::default(),
        process: None,
        workspace: None,
        remote_endpoint: None,
        started_at: at,
        updated_at: at,
        last_activity_at: at,
    }
}

fn secs(value: u64) -> chrono::Duration {
    chrono::Duration::seconds(i64::try_from(value).unwrap_or(i64::MAX))
}

/// Busy sessions quiet for the idle timeout are idle, however old the event that last made them busy.
fn settle_idle(rec: &mut SessionRecord, now: DateTime<Utc>, config: &HubConfig) -> bool {
    if rec.state.is_busy() && now - rec.last_activity_at >= secs(config.idle_timeout_secs) {
        rec.state = ActivityState::Idle;
        rec.updated_at = rec.updated_at.max(now);
        return true;
    }
    false
}

/// Whether a session no longer belongs on the live list.
fn is_stale(rec: &SessionRecord, now: DateTime<Utc>, config: &HubConfig) -> bool {
    !rec.state.is_busy() && now - rec.last_activity_at >= secs(config.stale_timeout_secs)
}

/// Busy or waiting: always listed.
fn needs_attention(rec: &SessionRecord) -> bool {
    rec.state.is_busy() || rec.state == ActivityState::Waiting
}

fn non_empty(value: Option<String>) -> Option<String> {
    value.map(|v| v.trim().to_owned()).filter(|v| !v.is_empty())
}

fn touch(record: &mut SessionRecord, at: DateTime<Utc>) {
    record.updated_at = record.updated_at.max(at);
    record.last_activity_at = record.last_activity_at.max(at);
}

impl HubState {
    fn apply(&mut self, event: IngestEvent, now: DateTime<Utc>, config: &HubConfig) -> bool {
        let session = match &event {
            IngestEvent::SessionUpsert(u) => Some(u.session_id.trim().to_owned()),
            IngestEvent::UsageDelta(d) => Some(d.session_id.trim().to_owned()),
            IngestEvent::SessionEnded(e) => Some(e.session_id.trim().to_owned()),
            _ => None,
        };
        if let Some(id) = &session
            && let Some(rec) = self.retired.remove(id)
        {
            self.sessions.insert(id.clone(), rec);
        }
        let changed = match event {
            IngestEvent::SessionUpsert(upsert) => self.apply_upsert(upsert),
            IngestEvent::UsageDelta(delta) => self.apply_delta(delta),
            IngestEvent::SessionEnded(ended) => self.apply_ended(ended),
            IngestEvent::OsLlmActivity(activity) => self.apply_os_activity(activity),
            other => return self.apply_status(other),
        };
        // Replayed history settles at once instead of flashing onto the live list until the next tick.
        // Its usage has already counted toward the day it happened.
        if let Some(id) = &session
            && let Some(rec) = self.sessions.get_mut(id)
        {
            settle_idle(rec, now, config);
            if is_stale(rec, now, config) {
                self.retire(id);
            }
        }
        changed
    }

    fn apply_status(&mut self, event: IngestEvent) -> bool {
        match event {
            IngestEvent::CollectorHeartbeat(health) => {
                self.collectors.insert(health.name.clone(), health);
                true
            }
            IngestEvent::UpdateStatusChanged(info) => {
                self.update = Some(info);
                true
            }
            _ => false,
        }
    }

    /// Moves a session off the live list, dropping OS-only stubs and the oldest retirees beyond capacity.
    fn retire(&mut self, id: &str) {
        let Some(rec) = self.sessions.remove(id) else {
            return;
        };
        if rec.is_os_only() {
            return;
        }
        self.retired.insert(rec.id.clone(), rec);
        while self.retired.len() > RETIRED_CAPACITY {
            let oldest = self
                .retired
                .values()
                .min_by_key(|r| r.last_activity_at)
                .map(|r| r.id.clone());
            match oldest {
                Some(id) => self.retired.remove(&id),
                None => break,
            };
        }
    }

    fn apply_upsert(&mut self, u: SessionUpsert) -> bool {
        let id = u.session_id.trim();
        if id.is_empty() {
            tracing::debug!(source = ?u.source, "dropping session upsert without a session id");
            return false;
        }
        let mut rec = self
            .sessions
            .remove(id)
            .unwrap_or_else(|| new_record(id, u.provider.clone(), u.observed_at));

        if rec.provider.is_generic() || !u.provider.is_generic() {
            rec.provider = u.provider;
        }
        if let Some(label) = u
            .label
            .map(|l| sanitize_label(&l))
            .filter(|l| !l.is_empty())
        {
            rec.label = label;
        }
        // Rewrites (notably Antigravity's transcript) can replay older states.
        let current = u.observed_at >= rec.last_activity_at;
        if let Some(model) = non_empty(u.model)
            && (current || rec.model.is_none())
        {
            rec.model = Some(model);
        }
        if let Some(state) = u.state
            && current
        {
            rec.state = state;
        }
        if let Some(snapshot) = u.usage {
            let mut merged = rec.usage.unwrap_or_default();
            let delta = snapshot.saturating_delta(&merged);
            merged.merge_cumulative(&snapshot);
            rec.usage = Some(merged);
            self.daily
                .add(u.observed_at, &rec.provider, rec.model.as_deref(), &delta);
        }
        if let Some(speed) = u.speed
            && current
        {
            rec.speed = speed;
        }
        if let Some(process) = u.process
            && (process.pid.is_some() || rec.process.is_none())
        {
            rec.process = Some(process);
        }
        if let Some(workspace) = non_empty(u.workspace) {
            rec.workspace = Some(workspace);
        }
        if let Some(endpoint) = u.remote_endpoint.as_deref().and_then(sanitize_endpoint) {
            rec.remote_endpoint = Some(endpoint);
        }
        if let Some(started) = u.started_at {
            rec.started_at = rec.started_at.min(started);
        }
        rec.sources.insert(u.source);
        touch(&mut rec, u.observed_at);

        self.absorb_os_stubs(&mut rec);
        self.sessions.insert(rec.id.clone(), rec);
        true
    }

    fn apply_delta(&mut self, d: UsageDelta) -> bool {
        let id = d.session_id.trim();
        if id.is_empty() {
            tracing::debug!(source = ?d.source, "dropping usage delta without a session id");
            return false;
        }
        let rec = self
            .sessions
            .entry(id.to_owned())
            .or_insert_with(|| new_record(id, ProviderKind::GenericLlm, d.observed_at));
        if let Some(model) = non_empty(d.model) {
            rec.model = Some(model);
        }
        let mut usage = rec.usage.unwrap_or_default();
        usage.accumulate(&d.delta);
        rec.usage = Some(usage);
        if let Some(speed) = d.speed {
            rec.speed = speed;
        }
        rec.sources.insert(d.source);
        touch(rec, d.observed_at);
        self.daily
            .add(d.observed_at, &rec.provider, rec.model.as_deref(), &d.delta);
        true
    }

    fn apply_ended(&mut self, e: SessionEnded) -> bool {
        let Some(rec) = self.sessions.get_mut(e.session_id.trim()) else {
            return false;
        };
        rec.state = if e.error {
            ActivityState::Error
        } else {
            ActivityState::Done
        };
        rec.sources.insert(e.source);
        touch(rec, e.observed_at);
        true
    }

    fn apply_os_activity(&mut self, a: OsLlmActivity) -> bool {
        let endpoint = a.remote_endpoint.as_deref().and_then(sanitize_endpoint);

        // A session-aware session already covers this process: only note that the OS detector agrees.
        let covered: Vec<String> = self
            .sessions
            .values()
            .filter(|s| {
                !s.is_os_only()
                    && s.process
                        .as_ref()
                        .is_some_and(|p| p.same_process(&a.process))
            })
            .map(|s| s.id.clone())
            .collect();
        if !covered.is_empty() {
            let mut changed = self.remove_os_stubs_for(&a.process).is_some();
            for id in covered {
                let Some(rec) = self.sessions.get_mut(&id) else {
                    continue;
                };
                let added = rec.sources.insert(SourceKind::OsNetworkDetector);
                let filled = rec.remote_endpoint.is_none() && endpoint.is_some();
                if filled {
                    rec.remote_endpoint = endpoint.clone();
                }
                if added || filled {
                    rec.updated_at = rec.updated_at.max(a.observed_at);
                    changed = true;
                }
            }
            return changed;
        }

        let id = os_session_id(&a.process);
        if !a.active && !self.sessions.contains_key(&id) {
            return false;
        }
        let stub = self
            .sessions
            .entry(id.clone())
            .or_insert_with(|| new_record(&id, ProviderKind::GenericLlm, a.observed_at));
        // A pid can be reused for a different executable or change endpoints.
        stub.provider = a.provider_hint.unwrap_or(ProviderKind::GenericLlm);
        stub.label = sanitize_label(&format!("{} · AI working", a.process.short_name()));
        stub.process = Some(a.process);
        stub.sources.insert(SourceKind::OsNetworkDetector);
        stub.remote_endpoint = endpoint;
        stub.updated_at = stub.updated_at.max(a.observed_at);
        if a.active {
            stub.state = ActivityState::Working;
            stub.last_activity_at = stub.last_activity_at.max(a.observed_at);
        } else {
            stub.state = ActivityState::Idle;
        }
        true
    }

    /// Folds OS-only stubs for `rec`'s process into `rec`.
    fn absorb_os_stubs(&mut self, rec: &mut SessionRecord) {
        if rec.is_os_only() {
            return;
        }
        let Some(process) = rec.process.clone() else {
            return;
        };
        while let Some(stub) = self.remove_os_stubs_for(&process) {
            rec.sources.extend(stub.sources);
            rec.started_at = rec.started_at.min(stub.started_at);
            if rec.remote_endpoint.is_none() {
                rec.remote_endpoint = stub.remote_endpoint;
            }
        }
    }

    /// Removes and returns one OS-only stub for the same process, if any.
    fn remove_os_stubs_for(&mut self, process: &ProcessInfo) -> Option<SessionRecord> {
        let id = self
            .sessions
            .values()
            .find(|s| s.is_os_only() && s.process.as_ref().is_some_and(|p| p.same_process(process)))
            .map(|s| s.id.clone())?;
        self.sessions.remove(&id)
    }

    fn tick(&mut self, now: DateTime<Utc>, config: &HubConfig) -> bool {
        let mut changed = self.daily.roll_to(local_day(now));
        for rec in self.sessions.values_mut() {
            changed |= settle_idle(rec, now, config);
        }
        let stale: Vec<String> = self
            .sessions
            .values()
            .filter(|rec| is_stale(rec, now, config))
            .map(|rec| rec.id.clone())
            .collect();
        for id in &stale {
            self.retire(id);
        }
        changed || !stale.is_empty()
    }

    /// The live list: busy or waiting sessions first, then the newest others up to
    /// [`MAX_RECENT_SESSIONS`]; OS-only helper processes folded into one row each.
    fn listed_sessions(&self, now: DateTime<Utc>, config: &HubConfig) -> Vec<SessionRecord> {
        let mut rows: Vec<SessionRecord> = Vec::new();
        let mut os_rows: BTreeMap<(String, String, Option<String>), usize> = BTreeMap::new();
        let mut live: Vec<&SessionRecord> = self
            .sessions
            .values()
            .filter(|rec| !is_stale(rec, now, config))
            .collect();
        let covered: BTreeSet<_> = live
            .iter()
            .filter(|rec| !rec.is_os_only() && rec.state.is_open())
            .map(|rec| {
                (
                    rec.process
                        .as_ref()
                        .map_or(HostEnvironment::Native, |p| p.host_env.clone()),
                    rec.provider.clone(),
                )
            })
            .collect();
        // Newest first so a folded OS row keeps its latest process and activity.
        live.sort_by(|a, b| {
            b.last_activity_at
                .cmp(&a.last_activity_at)
                .then_with(|| a.id.cmp(&b.id))
        });
        for rec in live {
            if rec.is_os_only()
                && let Some(process) = &rec.process
            {
                let name = process.short_name().to_ascii_lowercase();
                if let Some(provider) = ProviderKind::from_process_name(&name)
                    && !provider.is_local_runtime()
                    && (rec.provider.is_generic() || rec.provider == provider)
                    && rec.remote_endpoint.as_deref() != Some("localhost")
                    && covered.contains(&(process.host_env.clone(), provider))
                {
                    continue;
                }
                let key = (process.host_env.key(), name, rec.remote_endpoint.clone());
                if let Some(&at) = os_rows.get(&key) {
                    let row = &mut rows[at];
                    if rec.state.is_busy() && !row.state.is_busy() {
                        row.state = rec.state;
                    }
                    row.started_at = row.started_at.min(rec.started_at);
                    continue;
                }
                os_rows.insert(key, rows.len());
            }
            rows.push(present_session(rec));
        }
        rows.sort_by(|a, b| {
            needs_attention(b)
                .cmp(&needs_attention(a))
                .then_with(|| a.is_os_only().cmp(&b.is_os_only()))
                .then_with(|| a.usage.is_none().cmp(&b.usage.is_none()))
                .then_with(|| b.last_activity_at.cmp(&a.last_activity_at))
                .then_with(|| a.id.cmp(&b.id))
        });
        let attention = rows.iter().filter(|r| needs_attention(r)).count();
        rows.truncate(attention + MAX_RECENT_SESSIONS);
        rows
    }

    fn snapshot(&self, now: DateTime<Utc>, config: &HubConfig) -> HubSnapshot {
        let sessions = self.listed_sessions(now, config);
        HubSnapshot {
            schema_version: SNAPSHOT_SCHEMA_VERSION,
            app_version: APP_VERSION.to_owned(),
            generated_at: now,
            cat_mood: compute_cat_mood(&sessions),
            active_session_count: sessions.iter().filter(|s| s.state.is_open()).count(),
            working_session_count: sessions.iter().filter(|s| s.state.is_busy()).count(),
            total_tokens_today: self.daily.tokens,
            total_cost_usd_today: self.daily.cost_usd,
            aggregate_measured_tps: aggregate_measured_tps(&sessions),
            collectors: self.collectors.values().cloned().collect(),
            update: self.update.clone(),
            sessions,
        }
    }
}

#[cfg(test)]
mod tests {
    use chrono::{Duration, TimeZone};

    use super::*;

    fn t0() -> DateTime<Utc> {
        // Midday so local-day arithmetic stays on one day in any time zone within ±11h.
        Utc.with_ymd_and_hms(2026, 6, 15, 12, 0, 0).unwrap()
    }

    fn hub() -> CentralHub {
        CentralHub::with_clock(HubConfig::default(), t0)
    }

    fn os(pid: u32, name: &str, active: bool, at: DateTime<Utc>) -> IngestEvent {
        IngestEvent::OsLlmActivity(OsLlmActivity {
            process: ProcessInfo::native(pid, name),
            remote_endpoint: Some("https://api.anthropic.com/v1/messages?beta=1".into()),
            provider_hint: None,
            active,
            observed_at: at,
        })
    }

    fn upsert(source: SourceKind, id: &str, at: DateTime<Utc>) -> SessionUpsert {
        SessionUpsert::new(source, id, ProviderKind::ClaudeCode, at)
    }

    #[test]
    fn os_only_detection_creates_an_honest_generic_stub() {
        let hub = hub();
        assert!(hub.ingest(os(100, "node.exe", true, t0())));
        let snap = hub.snapshot();
        assert_eq!(snap.sessions.len(), 1);
        let s = &snap.sessions[0];
        assert_eq!(s.id, "os:native:100");
        assert_eq!(s.label, "node · AI working");
        assert_eq!(s.provider, ProviderKind::GenericLlm);
        assert_eq!(s.usage, None, "no token counts are invented");
        assert_eq!(s.speed, SpeedMeasurement::unmeasured());
        assert_eq!(s.state, ActivityState::Working);
        assert_eq!(s.remote_endpoint.as_deref(), Some("api.anthropic.com"));
        assert_eq!(snap.aggregate_measured_tps, None);
        assert_eq!(snap.cat_mood, CatMood::Working);
        assert_eq!(snap.total_tokens_today, 0);
    }

    #[test]
    fn inactive_os_report_without_stub_changes_nothing() {
        let hub = hub();
        assert!(!hub.ingest(os(100, "node", false, t0())));
        assert!(hub.snapshot().sessions.is_empty());
    }

    #[test]
    fn higher_fidelity_session_replaces_os_stub_for_same_pid() {
        let hub = hub();
        hub.ingest(os(100, "claude", true, t0()));
        let mut u = upsert(SourceKind::LogParser, "sess-1", t0() + Duration::seconds(5));
        u.process = Some(ProcessInfo::native(100, "claude"));
        u.state = Some(ActivityState::Working);
        hub.ingest(IngestEvent::SessionUpsert(u));

        let snap = hub.snapshot();
        assert_eq!(
            snap.sessions.len(),
            1,
            "stub must be absorbed, not duplicated"
        );
        let s = &snap.sessions[0];
        assert_eq!(s.id, "sess-1");
        assert_eq!(s.provider, ProviderKind::ClaudeCode);
        assert_eq!(s.label, "Claude Code");
        assert!(s.sources.contains(&SourceKind::LogParser));
        assert!(s.sources.contains(&SourceKind::OsNetworkDetector));
        assert_eq!(s.started_at, t0(), "keeps the earliest observation");
        assert_eq!(s.remote_endpoint.as_deref(), Some("api.anthropic.com"));
    }

    #[test]
    fn os_activity_for_covered_pid_does_not_create_a_stub() {
        let hub = hub();
        let mut u = upsert(SourceKind::Otlp, "sess-1", t0());
        u.process = Some(ProcessInfo::native(200, "codex"));
        hub.ingest(IngestEvent::SessionUpsert(u));
        assert!(hub.ingest(os(200, "codex", true, t0())));
        assert!(
            !hub.ingest(os(200, "codex", true, t0())),
            "repeat report changes nothing"
        );

        let snap = hub.snapshot();
        assert_eq!(snap.sessions.len(), 1);
        assert!(
            snap.sessions[0]
                .sources
                .contains(&SourceKind::OsNetworkDetector)
        );
    }

    #[test]
    fn pids_in_different_host_namespaces_do_not_merge() {
        let hub = hub();
        let mut wsl = ProcessInfo::native(300, "claude");
        wsl.host_env = HostEnvironment::Wsl {
            distro: "Ubuntu".into(),
        };
        hub.ingest(IngestEvent::OsLlmActivity(OsLlmActivity {
            process: wsl,
            remote_endpoint: None,
            provider_hint: Some(ProviderKind::ClaudeCode),
            active: true,
            observed_at: t0(),
        }));
        let mut u = upsert(SourceKind::LogParser, "native-sess", t0());
        u.process = Some(ProcessInfo::native(300, "claude"));
        hub.ingest(IngestEvent::SessionUpsert(u));
        let snap = hub.snapshot();
        assert_eq!(snap.sessions.len(), 2);
        let stub = snap
            .sessions
            .iter()
            .find(|s| s.id == "os:wsl-Ubuntu:300")
            .unwrap();
        assert_eq!(stub.provider, ProviderKind::ClaudeCode);
        assert_eq!(stub.usage, None);
    }

    #[test]
    fn same_session_from_two_sources_merges_and_counts_tokens_once() {
        let hub = hub();
        let mut a = upsert(SourceKind::LogParser, "s", t0());
        a.model = Some("claude-sonnet-4-5".into());
        a.usage = Some(TokenUsage {
            input_tokens: 1000,
            output_tokens: 500,
            ..Default::default()
        });
        hub.ingest(IngestEvent::SessionUpsert(a.clone()));
        // A replay of the same cumulative snapshot must not double count.
        hub.ingest(IngestEvent::SessionUpsert(a));

        let mut b = upsert(SourceKind::Otlp, "s", t0() + Duration::seconds(1));
        b.usage = Some(TokenUsage {
            input_tokens: 1500,
            output_tokens: 500,
            ..Default::default()
        });
        b.speed = Some(SpeedMeasurement::measured(55.0, Some(2000)).unwrap());
        b.state = Some(ActivityState::Working);
        hub.ingest(IngestEvent::SessionUpsert(b));

        let snap = hub.snapshot();
        assert_eq!(snap.sessions.len(), 1);
        let s = &snap.sessions[0];
        assert_eq!(s.usage.unwrap().total_tokens(), 2000);
        assert_eq!(s.sources.len(), 2);
        assert_eq!(snap.total_tokens_today, 2000);
        assert_eq!(snap.aggregate_measured_tps, Some(55.0));
        let expected_cost =
            pricing::cost_for_model("claude-sonnet-4-5", &s.usage.unwrap()).unwrap();
        assert!((snap.total_cost_usd_today.unwrap() - expected_cost).abs() < 1e-12);
        assert!((s.usage.unwrap().cost_usd.unwrap() - expected_cost).abs() < 1e-12);
    }

    #[test]
    fn usage_deltas_accumulate_and_unknown_models_have_no_cost() {
        let hub = hub();
        for i in 0..3 {
            hub.ingest(IngestEvent::UsageDelta(UsageDelta {
                source: SourceKind::LocalEventPush,
                session_id: "local".into(),
                delta: TokenUsage {
                    input_tokens: 10,
                    output_tokens: 5,
                    ..Default::default()
                },
                model: Some("llama3.1:8b".into()),
                speed: None,
                observed_at: t0() + Duration::seconds(i),
            }));
        }
        let snap = hub.snapshot();
        assert_eq!(snap.total_tokens_today, 45);
        assert_eq!(snap.total_cost_usd_today, None);
        assert_eq!(snap.sessions[0].usage.unwrap().cost_usd, None);
        assert_eq!(snap.sessions[0].speed.output_tps(), None);
    }

    #[test]
    fn usage_from_an_earlier_day_is_not_counted_today() {
        let hub = hub();
        let mut today = upsert(SourceKind::LogParser, "a", t0());
        today.usage = Some(TokenUsage {
            output_tokens: 10,
            ..Default::default()
        });
        hub.ingest(IngestEvent::SessionUpsert(today));
        let mut old = upsert(SourceKind::LogParser, "b", t0() - Duration::days(2));
        old.usage = Some(TokenUsage {
            output_tokens: 999,
            ..Default::default()
        });
        hub.ingest(IngestEvent::SessionUpsert(old));
        assert_eq!(hub.snapshot().total_tokens_today, 10);

        assert!(
            hub.tick(t0() + Duration::days(1)),
            "new day resets the totals"
        );
        assert_eq!(hub.snapshot().total_tokens_today, 0);
    }

    #[test]
    fn tick_idles_busy_sessions_and_drops_stale_stubs() {
        let hub = hub();
        let cfg = hub.config().clone();
        let mut u = upsert(SourceKind::LogParser, "s", t0());
        u.state = Some(ActivityState::Working);
        hub.ingest(IngestEvent::SessionUpsert(u));
        hub.ingest(os(400, "python", true, t0()));

        assert!(!hub.tick(t0() + Duration::seconds(1)));
        assert!(hub.tick(t0() + Duration::seconds(cfg.idle_timeout_secs as i64)));
        let snap = hub.snapshot();
        assert!(snap.sessions.iter().all(|s| s.state == ActivityState::Idle));
        assert_eq!(snap.cat_mood, CatMood::Idle);

        assert!(hub.tick(t0() + Duration::seconds(cfg.stale_timeout_secs as i64)));
        let snap = hub.snapshot();
        assert!(
            snap.sessions.is_empty(),
            "OS stub expires; the idle session leaves the live list"
        );
        assert_eq!(snap.active_session_count, 0);
        assert!(hub.session("s").is_some(), "but stays retrievable");
    }

    #[test]
    fn ended_sessions_set_done_or_error_and_expire() {
        let hub = hub();
        hub.ingest(IngestEvent::SessionUpsert(upsert(
            SourceKind::LogParser,
            "ok",
            t0(),
        )));
        hub.ingest(IngestEvent::SessionUpsert(upsert(
            SourceKind::LogParser,
            "bad",
            t0(),
        )));
        let end = |id: &str, error| {
            IngestEvent::SessionEnded(SessionEnded {
                source: SourceKind::LogParser,
                session_id: id.into(),
                error,
                observed_at: t0(),
            })
        };
        assert!(hub.ingest(end("ok", false)));
        assert!(hub.ingest(end("bad", true)));
        assert!(!hub.ingest(end("missing", false)));
        let snap = hub.snapshot();
        assert_eq!(snap.cat_mood, CatMood::Alert);
        assert_eq!(snap.active_session_count, 1);
        hub.tick(t0() + Duration::seconds(hub.config().stale_timeout_secs as i64));
        assert!(hub.snapshot().sessions.is_empty());
    }

    #[test]
    fn mood_reflects_busy_count_speed_and_waiting() {
        let rec = |id: &str, state, tps: Option<f64>| {
            let mut r = new_record(id, ProviderKind::Codex, t0());
            r.state = state;
            if let Some(tps) = tps {
                r.speed = SpeedMeasurement::measured(tps, None).unwrap();
            }
            r
        };
        assert_eq!(compute_cat_mood(&[]), CatMood::Sleeping);
        assert_eq!(
            compute_cat_mood(&[rec("a", ActivityState::Done, None)]),
            CatMood::Sleeping
        );
        assert_eq!(
            compute_cat_mood(&[rec("a", ActivityState::Idle, None)]),
            CatMood::Idle
        );
        assert_eq!(
            compute_cat_mood(&[
                rec("a", ActivityState::Idle, None),
                rec("b", ActivityState::Waiting, None)
            ]),
            CatMood::Waiting
        );
        assert_eq!(
            compute_cat_mood(&[
                rec("a", ActivityState::Thinking, None),
                rec("b", ActivityState::Waiting, None)
            ]),
            CatMood::Working
        );
        assert_eq!(
            compute_cat_mood(&[rec("a", ActivityState::Working, Some(HYPER_TPS))]),
            CatMood::Hyper
        );
        let many: Vec<_> = (0..HYPER_SESSION_COUNT)
            .map(|i| rec(&i.to_string(), ActivityState::Working, None))
            .collect();
        assert_eq!(compute_cat_mood(&many), CatMood::Hyper);
        // Idle sessions' last measured speed does not count toward the aggregate.
        assert_eq!(
            aggregate_measured_tps(&[rec("a", ActivityState::Idle, Some(500.0))]),
            None
        );
    }

    #[test]
    fn heartbeats_and_update_status_appear_in_snapshot() {
        let hub = hub();
        hub.ingest(IngestEvent::CollectorHeartbeat(CollectorHealth {
            name: "otlp".into(),
            enabled: true,
            healthy: true,
            last_heartbeat: Some(t0()),
            detail: None,
            events_ingested: 3,
        }));
        hub.ingest(IngestEvent::UpdateStatusChanged(UpdateInfo {
            current_version: "2.0.0-alpha.1".into(),
            latest_version: Some("2.0.0".into()),
            update_available: true,
            release_url: None,
            asset_name: None,
            download_url: None,
            sha256: None,
            release_notes: None,
            checked_at: t0(),
        }));
        let snap = hub.snapshot();
        assert_eq!(snap.collectors.len(), 1);
        assert!(snap.update.unwrap().update_available);
        assert_eq!(snap.schema_version, SNAPSHOT_SCHEMA_VERSION);
    }

    #[test]
    fn labels_are_sanitized_and_default_from_workspace() {
        let hub = hub();
        let mut u = upsert(SourceKind::MomoAdapter, "m", t0());
        u.workspace = Some("/home/me/projects/TokenCat/".into());
        hub.ingest(IngestEvent::SessionUpsert(u));
        assert_eq!(hub.session("m").unwrap().label, "Claude Code · TokenCat");

        let mut u = upsert(SourceKind::MomoAdapter, "m", t0());
        u.label = Some("  fix\nbug  ".into());
        hub.ingest(IngestEvent::SessionUpsert(u));
        assert_eq!(hub.session("m").unwrap().label, "fix bug");
    }

    fn tokens(output_tokens: u64) -> Option<TokenUsage> {
        Some(TokenUsage {
            output_tokens,
            ..Default::default()
        })
    }

    #[test]
    fn history_from_earlier_today_counts_tokens_without_cluttering_the_list() {
        let hub = hub();
        // A log scan replays 250 sessions that worked three hours ago.
        for i in 0..250 {
            let mut u = upsert(
                SourceKind::LogParser,
                &format!("old-{i}"),
                t0() - Duration::hours(3),
            );
            u.state = Some(ActivityState::Working);
            u.usage = tokens(10);
            hub.ingest(IngestEvent::SessionUpsert(u));
        }
        let mut live = upsert(SourceKind::LogParser, "live", t0());
        live.state = Some(ActivityState::Working);
        live.usage = tokens(5);
        hub.ingest(IngestEvent::SessionUpsert(live));

        let snap = hub.snapshot();
        assert_eq!(
            snap.total_tokens_today, 2505,
            "history still counts for today"
        );
        assert_eq!(snap.sessions.len(), 1, "only the live session is listed");
        assert_eq!(snap.sessions[0].id, "live");
        assert_eq!(snap.active_session_count, 1);
        assert_eq!(snap.working_session_count, 1);
        assert!(hub.session("old-7").is_some());
    }

    #[test]
    fn replayed_busy_state_settles_to_idle_at_once() {
        let hub = hub();
        let mut u = upsert(SourceKind::LogParser, "s", t0() - Duration::minutes(5));
        u.state = Some(ActivityState::Thinking);
        hub.ingest(IngestEvent::SessionUpsert(u));
        let snap = hub.snapshot();
        assert_eq!(snap.sessions[0].state, ActivityState::Idle);
        assert_eq!(snap.working_session_count, 0);
        assert_eq!(snap.cat_mood, CatMood::Idle);
    }

    #[test]
    fn list_keeps_every_busy_session_and_the_newest_others() {
        let hub = hub();
        for i in 0..20 {
            let u = upsert(
                SourceKind::Otlp,
                &format!("idle-{i:02}"),
                t0() - Duration::seconds(i),
            );
            hub.ingest(IngestEvent::SessionUpsert(u));
        }
        for id in ["busy-a", "busy-b"] {
            let mut u = upsert(SourceKind::Otlp, id, t0() - Duration::seconds(30));
            u.state = Some(ActivityState::Working);
            hub.ingest(IngestEvent::SessionUpsert(u));
        }
        let snap = hub.snapshot();
        assert_eq!(snap.sessions.len(), 2 + MAX_RECENT_SESSIONS);
        assert!(snap.sessions[..2].iter().all(|s| s.state.is_busy()));
        assert_eq!(snap.sessions[2].id, "idle-00", "then newest first");
        assert!(!snap.sessions.iter().any(|s| s.id == "idle-19"));
        assert_eq!(snap.active_session_count, 2 + MAX_RECENT_SESSIONS);
    }

    #[test]
    fn returning_session_resumes_cumulative_usage_after_retirement() {
        let hub = hub();
        let mut first = upsert(SourceKind::LogParser, "s", t0() - Duration::hours(1));
        first.usage = tokens(100);
        hub.ingest(IngestEvent::SessionUpsert(first));
        assert!(hub.snapshot().sessions.is_empty(), "retired as stale");
        let mut again = upsert(SourceKind::LogParser, "s", t0());
        again.usage = tokens(150);
        hub.ingest(IngestEvent::SessionUpsert(again));
        let snap = hub.snapshot();
        assert_eq!(snap.total_tokens_today, 150, "not 100 + 150");
        assert_eq!(snap.sessions[0].usage.unwrap().total_tokens(), 150);
    }

    #[test]
    fn matching_live_provider_hides_only_its_helpers_in_either_arrival_order() {
        for (source, provider, name, endpoint) in [
            (
                SourceKind::LogParser,
                ProviderKind::ClaudeCode,
                "Claude.exe",
                "api.anthropic.com",
            ),
            (
                SourceKind::Otlp,
                ProviderKind::Codex,
                "codex",
                "chatgpt.com",
            ),
            (
                SourceKind::LocalEventPush,
                ProviderKind::Codex,
                "Codex.EXE",
                "api.openai.com",
            ),
            (
                SourceKind::MomoAdapter,
                ProviderKind::Antigravity,
                "agy",
                "generativelanguage.googleapis.com",
            ),
            (
                SourceKind::LogParser,
                ProviderKind::Omp,
                "pi",
                "api.anthropic.com",
            ),
        ] {
            let hub = hub();
            let helper = |pid| {
                IngestEvent::OsLlmActivity(OsLlmActivity {
                    process: ProcessInfo::native(pid, name),
                    remote_endpoint: Some(endpoint.into()),
                    provider_hint: Some(provider.clone()),
                    active: true,
                    observed_at: t0(),
                })
            };
            hub.ingest(helper(1));
            assert_eq!(hub.snapshot().sessions.len(), 1);
            let mut real = SessionUpsert::new(source, "real", provider.clone(), t0());
            real.state = Some(ActivityState::Waiting);
            real.usage = tokens(35);
            hub.ingest(IngestEvent::SessionUpsert(real));
            hub.ingest(helper(2));
            let snap = hub.snapshot();
            assert_eq!(snap.sessions.len(), 1);
            assert_eq!(snap.cat_mood, CatMood::Waiting);
            assert_eq!(snap.working_session_count, 0);
            assert_eq!(snap.sessions[0].usage, tokens(35));
            assert_eq!(snap.sessions[0].process, None, "no speculative pid binding");
            for (pid, client) in [(3, "node"), (4, "cursor"), (5, "python")] {
                hub.ingest(os(pid, client, true, t0()));
            }
            assert_eq!(hub.snapshot().sessions.len(), 4);
            hub.ingest(IngestEvent::SessionEnded(SessionEnded {
                source,
                session_id: "real".into(),
                error: false,
                observed_at: t0(),
            }));
            assert_eq!(
                hub.snapshot().working_session_count,
                4,
                "OS fallback returns"
            );
        }
    }

    #[test]
    fn local_connections_and_unrelated_agents_are_not_hidden() {
        let hub = hub();
        hub.ingest(IngestEvent::SessionUpsert(upsert(
            SourceKind::LogParser,
            "s",
            t0(),
        )));
        hub.ingest(os(1, "codex", true, t0()));
        hub.ingest(IngestEvent::OsLlmActivity(OsLlmActivity {
            process: ProcessInfo::native(2, "claude"),
            provider_hint: Some(ProviderKind::Ollama),
            remote_endpoint: Some("localhost".into()),
            active: true,
            observed_at: t0(),
        }));
        assert_eq!(hub.snapshot().sessions.len(), 3);
    }

    #[test]
    fn os_helper_processes_of_one_executable_fold_into_one_row() {
        let hub = hub();
        let agy = |pid, at| {
            IngestEvent::OsLlmActivity(OsLlmActivity {
                process: ProcessInfo::native(pid, "agy.exe"),
                remote_endpoint: Some("generativelanguage.googleapis.com".into()),
                provider_hint: None,
                active: true,
                observed_at: at,
            })
        };
        hub.ingest(agy(11, t0() - Duration::seconds(20)));
        hub.ingest(agy(12, t0() - Duration::seconds(10)));
        hub.ingest(agy(13, t0()));
        hub.ingest(os(14, "node", true, t0()));

        let snap = hub.snapshot();
        let agy_rows: Vec<_> = snap
            .sessions
            .iter()
            .filter(|s| s.label == "agy · AI working")
            .collect();
        assert_eq!(agy_rows.len(), 1, "{:?}", snap.sessions);
        assert_eq!(agy_rows[0].id, "os:native:13", "keeps the latest process");
        assert_eq!(agy_rows[0].last_activity_at, t0());
        assert_eq!(
            snap.sessions.len(),
            2,
            "a different executable keeps its own row"
        );
        assert_eq!(snap.active_session_count, 2);

        // Absorption still works per pid behind the folded row.
        let mut u = upsert(SourceKind::LogParser, "agy-session", t0());
        u.provider = ProviderKind::Antigravity;
        u.process = Some(ProcessInfo::native(12, "agy.exe"));
        u.state = Some(ActivityState::Working);
        hub.ingest(IngestEvent::SessionUpsert(u));
        let snap = hub.snapshot();
        assert_eq!(snap.sessions.len(), 2);
        assert!(snap.sessions.iter().any(|s| s.id == "agy-session"));
        assert!(snap.sessions.iter().all(|s| s.label != "agy · AI working"));
    }

    #[tokio::test]
    async fn subscribers_receive_a_snapshot_per_change() {
        let hub = std::sync::Arc::new(hub());
        let mut rx = hub.subscribe();
        hub.ingest(os(1, "node", true, t0()));
        let snap = rx.recv().await.unwrap();
        assert_eq!(snap.sessions.len(), 1);
        assert!(!hub.ingest(os(2, "node", false, t0())));
        assert!(rx.try_recv().is_err(), "no-op events do not broadcast");
    }
}
