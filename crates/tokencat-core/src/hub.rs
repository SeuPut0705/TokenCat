//! The central hub: fuses events from every source into one deduplicated session list and broadcasts a
//! [`HubSnapshot`] after each change.
//!
//! Fusion rules:
//!
//! - Session-aware sources (log parsers, OTLP, `/v1/events`, Momo) merge into one session per `session_id`.
//! - When a session-aware session carries a pid, any OS-detector stub for the same pid (same host namespace)
//!   is absorbed into it instead of being shown twice.
//! - The OS detector alone creates an honest generic stub (`"<process> · AI working"`, no usage, unmeasured
//!   speed) only for pids no session-aware session covers.
//! - Token counts and speeds are only ever copied from events, never invented. Daily totals count each
//!   token once: cumulative upserts contribute only their increase over what the hub already had.

use std::collections::BTreeMap;
use std::sync::{PoisonError, RwLock, RwLockReadGuard, RwLockWriteGuard};

use chrono::{DateTime, Local, NaiveDate, Utc};
use tokio::sync::broadcast;

use crate::model::{
    ActivityState, CatMood, CollectorHealth, HubConfig, HubSnapshot, IngestEvent, OsLlmActivity,
    ProcessInfo, ProviderKind, SessionEnded, SessionRecord, SessionUpsert, SourceKind,
    SpeedMeasurement, TokenUsage, UpdateInfo, UsageDelta, os_session_id, sanitize_endpoint,
    sanitize_label,
};
use crate::{APP_VERSION, SNAPSHOT_SCHEMA_VERSION, pricing};

/// Busy sessions at or above this count make the cat [`CatMood::Hyper`].
pub const HYPER_SESSION_COUNT: usize = 3;
/// Aggregate measured output speed (tokens/s) at or above which the cat is [`CatMood::Hyper`].
pub const HYPER_TPS: f64 = 120.0;

const BROADCAST_CAPACITY: usize = 64;

/// Thread-safe session hub. Share it as `Arc<CentralHub>`.
#[derive(Debug)]
pub struct CentralHub {
    config: HubConfig,
    state: RwLock<HubState>,
    tx: broadcast::Sender<HubSnapshot>,
}

#[derive(Debug, Default)]
struct HubState {
    sessions: BTreeMap<String, SessionRecord>,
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
        let (tx, _) = broadcast::channel(BROADCAST_CAPACITY);
        Self {
            config,
            state: RwLock::new(HubState::default()),
            tx,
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
        self.read().snapshot(Utc::now())
    }

    /// One session by id, as the snapshot would show it.
    pub fn session(&self, id: &str) -> Option<SessionRecord> {
        self.read().sessions.get(id).map(present_session)
    }

    /// Applies one event. Returns whether anything changed (and a snapshot was broadcast).
    pub fn ingest(&self, event: IngestEvent) -> bool {
        let snapshot = {
            let mut state = self.write();
            if !state.apply(event) {
                return false;
            }
            state.snapshot(Utc::now())
        };
        // No subscribers is fine: the UI may not be open.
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
            state.snapshot(Utc::now())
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

fn non_empty(value: Option<String>) -> Option<String> {
    value.map(|v| v.trim().to_owned()).filter(|v| !v.is_empty())
}

fn touch(record: &mut SessionRecord, at: DateTime<Utc>) {
    record.updated_at = record.updated_at.max(at);
    record.last_activity_at = record.last_activity_at.max(at);
}

impl HubState {
    fn apply(&mut self, event: IngestEvent) -> bool {
        match event {
            IngestEvent::SessionUpsert(upsert) => self.apply_upsert(upsert),
            IngestEvent::UsageDelta(delta) => self.apply_delta(delta),
            IngestEvent::SessionEnded(ended) => self.apply_ended(ended),
            IngestEvent::OsLlmActivity(activity) => self.apply_os_activity(activity),
            IngestEvent::CollectorHeartbeat(health) => {
                self.collectors.insert(health.name.clone(), health);
                true
            }
            IngestEvent::UpdateStatusChanged(info) => {
                self.update = Some(info);
                true
            }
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
        if let Some(model) = non_empty(u.model) {
            rec.model = Some(model);
        }
        if let Some(state) = u.state {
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
        if let Some(speed) = u.speed {
            rec.speed = speed;
        }
        if let Some(process) = u.process {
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
        if !self.sessions.contains_key(&id) {
            if !a.active {
                return false;
            }
            let provider = a.provider_hint.clone().unwrap_or(ProviderKind::GenericLlm);
            self.sessions
                .insert(id.clone(), new_record(&id, provider, a.observed_at));
        }
        let Some(stub) = self.sessions.get_mut(&id) else {
            return false;
        };
        if let Some(hint) = a.provider_hint
            && stub.provider.is_generic()
        {
            stub.provider = hint;
        }
        stub.label = sanitize_label(&format!("{} · AI working", a.process.short_name()));
        stub.process = Some(a.process);
        stub.sources.insert(SourceKind::OsNetworkDetector);
        if endpoint.is_some() {
            stub.remote_endpoint = endpoint;
        }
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
        let idle_after =
            chrono::Duration::seconds(i64::try_from(config.idle_timeout_secs).unwrap_or(i64::MAX));
        let stale_after =
            chrono::Duration::seconds(i64::try_from(config.stale_timeout_secs).unwrap_or(i64::MAX));

        for rec in self.sessions.values_mut() {
            if rec.state.is_busy() && now - rec.last_activity_at >= idle_after {
                rec.state = ActivityState::Idle;
                rec.updated_at = rec.updated_at.max(now);
                changed = true;
            }
        }
        let before = self.sessions.len();
        self.sessions.retain(|_, rec| {
            let ephemeral =
                rec.is_os_only() || matches!(rec.state, ActivityState::Done | ActivityState::Error);
            !(ephemeral && now - rec.last_activity_at >= stale_after)
        });
        changed || self.sessions.len() != before
    }

    fn snapshot(&self, now: DateTime<Utc>) -> HubSnapshot {
        let mut sessions: Vec<SessionRecord> =
            self.sessions.values().map(present_session).collect();
        sessions.sort_by(|a, b| {
            b.last_activity_at
                .cmp(&a.last_activity_at)
                .then_with(|| a.id.cmp(&b.id))
        });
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
    use crate::model::HostEnvironment;

    fn t0() -> DateTime<Utc> {
        // Midday so local-day arithmetic stays on one day in any time zone within ±11h.
        Utc.with_ymd_and_hms(2026, 6, 15, 12, 0, 0).unwrap()
    }

    fn hub() -> CentralHub {
        CentralHub::new(HubConfig::default())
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
        assert_eq!(
            snap.sessions.len(),
            1,
            "OS stub expires; session-aware idle session stays"
        );
        assert_eq!(snap.sessions[0].id, "s");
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
