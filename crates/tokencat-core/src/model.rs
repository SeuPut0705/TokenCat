//! Domain types shared by every TokenCat v2 crate and by the Tauri IPC layer.
//!
//! All types are `serde`-serializable with `snake_case` names so the JSON shape is stable across Rust,
//! the `/v1/events` push API and the web UI.
//!
//! Privacy contract: none of these types has a field for prompt, response or tool content. Producers must
//! keep labels to short, non-content descriptions (project name, agent name, model) and must never put
//! secrets or conversation text in any string field.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

use crate::error::CoreError;

// ---------------------------------------------------------------------------------------------------------
// Sources and providers
// ---------------------------------------------------------------------------------------------------------

/// Where an observation came from. Declared from highest to lowest precedence, so the derived `Ord` sorts
/// the most trustworthy source first; [`SourceKind::fidelity`] gives the same order as a number.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SourceKind {
    /// An agent's own local log or transcript files.
    LogParser,
    /// OpenTelemetry (OTLP) metrics/logs an agent exports to TokenCat's local receiver.
    Otlp,
    /// An agent or hook pushing events to TokenCat's local `/v1/events` endpoint.
    LocalEventPush,
    /// The Momo workspace adapter.
    MomoAdapter,
    /// OS-level observation of a process talking to an LLM API. Knows that something is working, never how
    /// many tokens or how fast.
    OsNetworkDetector,
}

impl SourceKind {
    /// All sources, highest precedence first.
    pub const ALL: [SourceKind; 5] = [
        SourceKind::LogParser,
        SourceKind::Otlp,
        SourceKind::LocalEventPush,
        SourceKind::MomoAdapter,
        SourceKind::OsNetworkDetector,
    ];

    /// Precedence rank; higher is more trustworthy.
    pub fn fidelity(self) -> u8 {
        match self {
            SourceKind::LogParser => 5,
            SourceKind::Otlp => 4,
            SourceKind::LocalEventPush => 3,
            SourceKind::MomoAdapter => 2,
            SourceKind::OsNetworkDetector => 1,
        }
    }

    /// True for every source that knows about an actual agent session (everything but the OS detector).
    pub fn is_session_aware(self) -> bool {
        self != SourceKind::OsNetworkDetector
    }
}

/// The agent or LLM client a session belongs to.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProviderKind {
    ClaudeCode,
    Codex,
    Omp,
    Momo,
    Antigravity,
    OpenCode,
    Cursor,
    Gemini,
    Qwen,
    Cline,
    Ollama,
    LmStudio,
    /// An LLM client TokenCat cannot identify more precisely (typically from the OS detector).
    GenericLlm,
    /// A user-defined or pushed provider name.
    Custom(String),
}

impl ProviderKind {
    /// Only the client executable identifies an agent. A shared API host can
    /// also serve an unrelated script, IDE or browser.
    pub fn from_process_name(short_name: &str) -> Option<Self> {
        Some(match short_name.to_ascii_lowercase().as_str() {
            "claude" | "claude-code" => Self::ClaudeCode,
            "codex" => Self::Codex,
            "omp" | "pi" => Self::Omp,
            "momo" => Self::Momo,
            "antigravity" | "agy" => Self::Antigravity,
            "opencode" => Self::OpenCode,
            "cursor" => Self::Cursor,
            "gemini" => Self::Gemini,
            "qwen" => Self::Qwen,
            "cline" => Self::Cline,
            "ollama" => Self::Ollama,
            "lm studio" | "lmstudio" | "lms" => Self::LmStudio,
            _ => return None,
        })
    }

    /// Short human-readable name used in default labels.
    pub fn display_name(&self) -> &str {
        match self {
            ProviderKind::ClaudeCode => "Claude Code",
            ProviderKind::Codex => "Codex",
            ProviderKind::Omp => "omp",
            ProviderKind::Momo => "Momo",
            ProviderKind::Antigravity => "Antigravity",
            ProviderKind::OpenCode => "OpenCode",
            ProviderKind::Cursor => "Cursor",
            ProviderKind::Gemini => "Gemini",
            ProviderKind::Qwen => "Qwen",
            ProviderKind::Cline => "Cline",
            ProviderKind::Ollama => "Ollama",
            ProviderKind::LmStudio => "LM Studio",
            ProviderKind::GenericLlm => "AI",
            ProviderKind::Custom(name) => name,
        }
    }

    /// True for providers that run models on this machine, which have no list price.
    pub fn is_local_runtime(&self) -> bool {
        matches!(self, ProviderKind::Ollama | ProviderKind::LmStudio)
    }

    /// True when this is the unidentified fallback.
    pub fn is_generic(&self) -> bool {
        matches!(self, ProviderKind::GenericLlm)
    }
}

impl fmt::Display for ProviderKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.display_name())
    }
}

// ---------------------------------------------------------------------------------------------------------
// Activity and mood
// ---------------------------------------------------------------------------------------------------------

/// What a single session is doing.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum ActivityState {
    /// Generating output or running tools.
    Working,
    /// Model is reasoning before output.
    Thinking,
    /// Blocked on the user (permission prompt, question).
    Waiting,
    /// Open but not active.
    #[default]
    Idle,
    /// Session finished.
    Done,
    /// Session hit an error (API failure, crash).
    Error,
}

impl ActivityState {
    /// Working or thinking: the cat is busy for this session.
    pub fn is_busy(self) -> bool {
        matches!(self, ActivityState::Working | ActivityState::Thinking)
    }

    /// Any state except [`ActivityState::Done`].
    pub fn is_open(self) -> bool {
        self != ActivityState::Done
    }

    /// The mood this state alone would put the cat in.
    pub fn cat_mood(self) -> CatMood {
        match self {
            ActivityState::Working | ActivityState::Thinking => CatMood::Working,
            ActivityState::Waiting => CatMood::Waiting,
            ActivityState::Idle => CatMood::Idle,
            ActivityState::Done => CatMood::Sleeping,
            ActivityState::Error => CatMood::Alert,
        }
    }
}

/// The pixel cat's aggregate mood, which picks the tray icon animation.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Default,
)]
#[serde(rename_all = "snake_case")]
pub enum CatMood {
    /// No open sessions.
    #[default]
    Sleeping,
    /// Sessions are open but none is busy.
    Idle,
    /// At least one session is working or thinking (typing animation).
    Working,
    /// High measured output speed or many concurrent busy sessions.
    Hyper,
    /// A session waits on the user and nothing is busy.
    Waiting,
    /// A session is in an error state.
    Alert,
}

// ---------------------------------------------------------------------------------------------------------
// Process and host
// ---------------------------------------------------------------------------------------------------------

/// Where a process runs relative to the TokenCat host.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Default)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum HostEnvironment {
    /// The machine TokenCat runs on.
    #[default]
    Native,
    /// A WSL distribution; PIDs are in the distro's namespace.
    Wsl { distro: String },
    /// A remote machine (SSH, dev container); host name only.
    Remote { host: String },
}

impl HostEnvironment {
    /// Stable key used in derived session ids.
    pub fn key(&self) -> String {
        match self {
            HostEnvironment::Native => "native".to_owned(),
            HostEnvironment::Wsl { distro } => format!("wsl-{distro}"),
            HostEnvironment::Remote { host } => format!("remote-{host}"),
        }
    }
}

/// The OS process behind a session.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct ProcessInfo {
    pub pid: Option<u32>,
    /// Executable name (for example `claude` or `node`), never a full command line.
    pub name: String,
    pub exe_path: Option<String>,
    #[serde(default)]
    pub host_env: HostEnvironment,
}

impl ProcessInfo {
    /// A native process with a pid and name.
    pub fn native(pid: u32, name: impl Into<String>) -> Self {
        Self {
            pid: Some(pid),
            name: name.into(),
            exe_path: None,
            host_env: HostEnvironment::Native,
        }
    }

    /// True when both describe the same pid in the same host namespace.
    pub fn same_process(&self, other: &ProcessInfo) -> bool {
        self.pid.is_some() && self.pid == other.pid && self.host_env == other.host_env
    }

    /// The executable name without directories or a `.exe` suffix.
    pub fn short_name(&self) -> String {
        let base = self
            .name
            .rsplit(['/', '\\'])
            .next()
            .unwrap_or(&self.name)
            .trim();
        let base = base
            .rsplit_once('.')
            .filter(|(_, ext)| ext.eq_ignore_ascii_case("exe"))
            .map_or(base, |(name, _)| name);
        if base.is_empty() {
            "process".to_owned()
        } else {
            base.to_owned()
        }
    }
}

// ---------------------------------------------------------------------------------------------------------
// Usage and speed
// ---------------------------------------------------------------------------------------------------------

/// Token counts for a session or a delta.
///
/// `reasoning_tokens` follows the OpenAI convention of being a subset of `output_tokens`; it is reported
/// separately and never added again by [`TokenUsage::total_tokens`] or cost estimates.
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct TokenUsage {
    pub input_tokens: u64,
    pub output_tokens: u64,
    pub cache_read_tokens: u64,
    pub cache_write_tokens: u64,
    pub reasoning_tokens: u64,
    /// Reported cost or a list-price estimate. Log parsers price individual requests
    /// before aggregating across model switches. The hub also prices unpriced usage.
    /// Unknown and local models have no estimate.
    pub cost_usd: Option<f64>,
}

impl TokenUsage {
    /// Input + output + cache read + cache write.
    pub fn total_tokens(&self) -> u64 {
        self.input_tokens
            .saturating_add(self.output_tokens)
            .saturating_add(self.cache_read_tokens)
            .saturating_add(self.cache_write_tokens)
    }

    /// True when every count is zero and no cost is set.
    pub fn is_empty(&self) -> bool {
        self.total_tokens() == 0 && self.reasoning_tokens == 0 && self.cost_usd.is_none()
    }

    /// Adds a delta (saturating). Costs add when either side has one.
    pub fn accumulate(&mut self, delta: &TokenUsage) {
        self.input_tokens = self.input_tokens.saturating_add(delta.input_tokens);
        self.output_tokens = self.output_tokens.saturating_add(delta.output_tokens);
        self.cache_read_tokens = self
            .cache_read_tokens
            .saturating_add(delta.cache_read_tokens);
        self.cache_write_tokens = self
            .cache_write_tokens
            .saturating_add(delta.cache_write_tokens);
        self.reasoning_tokens = self.reasoning_tokens.saturating_add(delta.reasoning_tokens);
        self.cost_usd = add_cost(self.cost_usd, delta.cost_usd);
    }

    /// Merges a cumulative snapshot of the same session: every field keeps its maximum, so replays and
    /// out-of-order snapshots never make totals go backwards.
    pub fn merge_cumulative(&mut self, snapshot: &TokenUsage) {
        self.input_tokens = self.input_tokens.max(snapshot.input_tokens);
        self.output_tokens = self.output_tokens.max(snapshot.output_tokens);
        self.cache_read_tokens = self.cache_read_tokens.max(snapshot.cache_read_tokens);
        self.cache_write_tokens = self.cache_write_tokens.max(snapshot.cache_write_tokens);
        self.reasoning_tokens = self.reasoning_tokens.max(snapshot.reasoning_tokens);
        self.cost_usd = match (self.cost_usd, snapshot.cost_usd) {
            (Some(a), Some(b)) => Some(a.max(b)),
            (a, b) => a.or(b),
        };
    }

    /// How far `self` (a newer cumulative snapshot) is ahead of `previous`, per field, never negative.
    pub fn saturating_delta(&self, previous: &TokenUsage) -> TokenUsage {
        TokenUsage {
            input_tokens: self.input_tokens.saturating_sub(previous.input_tokens),
            output_tokens: self.output_tokens.saturating_sub(previous.output_tokens),
            cache_read_tokens: self
                .cache_read_tokens
                .saturating_sub(previous.cache_read_tokens),
            cache_write_tokens: self
                .cache_write_tokens
                .saturating_sub(previous.cache_write_tokens),
            reasoning_tokens: self
                .reasoning_tokens
                .saturating_sub(previous.reasoning_tokens),
            cost_usd: match (self.cost_usd, previous.cost_usd) {
                (Some(now), Some(before)) => Some((now - before).max(0.0)),
                (Some(now), None) => Some(now),
                (None, _) => None,
            },
        }
    }
}

fn add_cost(a: Option<f64>, b: Option<f64>) -> Option<f64> {
    match (a, b) {
        (Some(a), Some(b)) => Some(a + b),
        (a, b) => a.or(b),
    }
}

/// Output speed of a session.
///
/// Invariant: `output_tps` is `Some` only when `measured` is true, and then it is finite and non-negative.
/// The fields are private and deserialization validates, so the invariant holds for every value in memory.
/// Speed must come from genuinely measured streaming, OTLP or telemetry timing; never estimate it from log
/// write timestamps. An unmeasured speed renders as `—`.
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
#[serde(try_from = "SpeedMeasurementWire", into = "SpeedMeasurementWire")]
pub struct SpeedMeasurement {
    output_tps: Option<f64>,
    measured: bool,
    sample_window_ms: Option<u64>,
}

impl SpeedMeasurement {
    /// No measured speed.
    pub const fn unmeasured() -> Self {
        Self {
            output_tps: None,
            measured: false,
            sample_window_ms: None,
        }
    }

    /// A genuinely measured speed. Fails for NaN, infinite or negative values.
    pub fn measured(output_tps: f64, sample_window_ms: Option<u64>) -> Result<Self, CoreError> {
        if !output_tps.is_finite() || output_tps < 0.0 {
            return Err(CoreError::InvalidSpeed(output_tps.to_string()));
        }
        Ok(Self {
            output_tps: Some(output_tps),
            measured: true,
            sample_window_ms,
        })
    }

    /// Tokens per second, only when measured.
    pub fn output_tps(&self) -> Option<f64> {
        self.output_tps
    }

    pub fn is_measured(&self) -> bool {
        self.measured
    }

    pub fn sample_window_ms(&self) -> Option<u64> {
        self.sample_window_ms
    }
}

#[derive(Serialize, Deserialize)]
struct SpeedMeasurementWire {
    #[serde(default)]
    output_tps: Option<f64>,
    #[serde(default)]
    measured: bool,
    #[serde(default)]
    sample_window_ms: Option<u64>,
}

impl TryFrom<SpeedMeasurementWire> for SpeedMeasurement {
    type Error = CoreError;

    fn try_from(wire: SpeedMeasurementWire) -> Result<Self, Self::Error> {
        match (wire.measured, wire.output_tps) {
            (true, Some(tps)) => SpeedMeasurement::measured(tps, wire.sample_window_ms),
            (true, None) => Err(CoreError::InvalidSpeed(
                "measured without output_tps".to_owned(),
            )),
            (false, Some(_)) => Err(CoreError::InvalidSpeed(
                "output_tps without measured=true".to_owned(),
            )),
            (false, None) => Ok(SpeedMeasurement::unmeasured()),
        }
    }
}

impl From<SpeedMeasurement> for SpeedMeasurementWire {
    fn from(speed: SpeedMeasurement) -> Self {
        Self {
            output_tps: speed.output_tps,
            measured: speed.measured,
            sample_window_ms: speed.sample_window_ms,
        }
    }
}

// ---------------------------------------------------------------------------------------------------------
// Sessions
// ---------------------------------------------------------------------------------------------------------

/// One agent session as the UI shows it, fused from every source that observed it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SessionRecord {
    pub id: String,
    /// Short non-content label (project, agent, model). Never prompt text.
    pub label: String,
    pub provider: ProviderKind,
    pub model: Option<String>,
    pub state: ActivityState,
    /// `None` when no source knows token counts (OS-only detection).
    pub usage: Option<TokenUsage>,
    pub speed: SpeedMeasurement,
    pub sources: BTreeSet<SourceKind>,
    pub process: Option<ProcessInfo>,
    pub workspace: Option<String>,
    /// Host or domain of the LLM API only; never a path, query or credential.
    pub remote_endpoint: Option<String>,
    pub started_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    pub last_activity_at: DateTime<Utc>,
}

impl SessionRecord {
    /// True when the only source is the OS network detector: an honest stub with no usage or speed.
    pub fn is_os_only(&self) -> bool {
        !self.sources.is_empty() && self.sources.iter().all(|s| !s.is_session_aware())
    }
}

/// Session id the hub uses for an OS-detector stub.
pub fn os_session_id(process: &ProcessInfo) -> String {
    match process.pid {
        Some(pid) => format!("os:{}:{pid}", process.host_env.key()),
        None => format!(
            "os:{}:name:{}",
            process.host_env.key(),
            process.short_name()
        ),
    }
}

/// Reduces a URL or endpoint string to a lowercase host (no scheme, credentials, port, path or query).
/// Returns `None` when nothing host-like remains.
pub fn sanitize_endpoint(raw: &str) -> Option<String> {
    let s = raw.trim();
    let s = s.split_once("://").map_or(s, |(_, rest)| rest);
    let authority = s.split(['/', '?', '#']).next().unwrap_or("");
    let host_port = authority
        .rsplit_once('@')
        .map_or(authority, |(_, host)| host);
    let host = if let Some(rest) = host_port.strip_prefix('[') {
        rest.split_once(']').map(|(h, _)| h)?
    } else if host_port.matches(':').count() == 1 {
        host_port.split(':').next().unwrap_or("")
    } else {
        host_port
    };
    let host = host.trim_end_matches('.').to_ascii_lowercase();
    let valid = !host.is_empty()
        && host.len() <= 253
        && host
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_' | ':'));
    valid.then_some(host)
}

/// Maximum characters kept in a session label.
pub const MAX_LABEL_CHARS: usize = 96;

/// Collapses whitespace and control characters and truncates to [`MAX_LABEL_CHARS`].
pub fn sanitize_label(raw: &str) -> String {
    let collapsed = raw
        .split(|c: char| c.is_whitespace() || c.is_control())
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join(" ");
    if collapsed.chars().count() <= MAX_LABEL_CHARS {
        collapsed
    } else {
        let mut cut: String = collapsed.chars().take(MAX_LABEL_CHARS - 1).collect();
        cut.push('…');
        cut
    }
}

// ---------------------------------------------------------------------------------------------------------
// Ingest events
// ---------------------------------------------------------------------------------------------------------

/// A session-aware source reporting a session's current state. Unset optional fields leave the hub's
/// existing values alone.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SessionUpsert {
    pub source: SourceKind,
    pub session_id: String,
    pub provider: ProviderKind,
    #[serde(default)]
    pub label: Option<String>,
    #[serde(default)]
    pub model: Option<String>,
    #[serde(default)]
    pub state: Option<ActivityState>,
    /// Cumulative usage for the whole session so far (merged field-wise by maximum).
    #[serde(default)]
    pub usage: Option<TokenUsage>,
    /// `Some` replaces the session's speed; `None` keeps it.
    #[serde(default)]
    pub speed: Option<SpeedMeasurement>,
    #[serde(default)]
    pub process: Option<ProcessInfo>,
    #[serde(default)]
    pub workspace: Option<String>,
    #[serde(default)]
    pub remote_endpoint: Option<String>,
    #[serde(default)]
    pub started_at: Option<DateTime<Utc>>,
    pub observed_at: DateTime<Utc>,
}

impl SessionUpsert {
    /// An upsert with only the required fields set.
    pub fn new(
        source: SourceKind,
        session_id: impl Into<String>,
        provider: ProviderKind,
        observed_at: DateTime<Utc>,
    ) -> Self {
        Self {
            source,
            session_id: session_id.into(),
            provider,
            label: None,
            model: None,
            state: None,
            usage: None,
            speed: None,
            process: None,
            workspace: None,
            remote_endpoint: None,
            started_at: None,
            observed_at,
        }
    }
}

/// Incremental usage for one request or turn.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct UsageDelta {
    pub source: SourceKind,
    pub session_id: String,
    pub delta: TokenUsage,
    #[serde(default)]
    pub model: Option<String>,
    #[serde(default)]
    pub speed: Option<SpeedMeasurement>,
    pub observed_at: DateTime<Utc>,
}

/// A session finished or failed.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SessionEnded {
    pub source: SourceKind,
    pub session_id: String,
    /// True when it ended in an error rather than normally.
    #[serde(default)]
    pub error: bool,
    pub observed_at: DateTime<Utc>,
}

/// The OS detector saw a process with (or without) an open connection to an LLM API.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct OsLlmActivity {
    pub process: ProcessInfo,
    /// LLM API host; sanitized to a bare host by the hub.
    #[serde(default)]
    pub remote_endpoint: Option<String>,
    /// Provider guessed from the endpoint or executable, when the detector can tell.
    #[serde(default)]
    pub provider_hint: Option<ProviderKind>,
    /// True while the connection is active; false when it closed.
    pub active: bool,
    pub observed_at: DateTime<Utc>,
}

/// Normalized event pushed into the hub by parsers, the OTLP receiver, `/v1/events`, the Momo adapter, the
/// OS detector, collectors and the updater.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum IngestEvent {
    SessionUpsert(SessionUpsert),
    UsageDelta(UsageDelta),
    SessionEnded(SessionEnded),
    OsLlmActivity(OsLlmActivity),
    CollectorHeartbeat(CollectorHealth),
    UpdateStatusChanged(UpdateInfo),
}

// ---------------------------------------------------------------------------------------------------------
// Collectors, updates and snapshots
// ---------------------------------------------------------------------------------------------------------

/// Health of one collector, reported by heartbeat.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CollectorHealth {
    pub name: String,
    pub enabled: bool,
    pub healthy: bool,
    pub last_heartbeat: Option<DateTime<Utc>>,
    /// Short status text without secrets or content.
    #[serde(default)]
    pub detail: Option<String>,
    #[serde(default)]
    pub events_ingested: u64,
}

/// Result of the latest update check.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UpdateInfo {
    pub current_version: String,
    pub latest_version: Option<String>,
    pub update_available: bool,
    pub release_url: Option<String>,
    pub asset_name: Option<String>,
    pub download_url: Option<String>,
    /// Expected SHA-256 of the asset, lowercase hex, when the release publishes one.
    #[serde(default)]
    pub sha256: Option<String>,
    #[serde(default)]
    pub release_notes: Option<String>,
    pub checked_at: DateTime<Utc>,
}

/// Everything the UI renders, broadcast after every change.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct HubSnapshot {
    pub schema_version: u32,
    pub app_version: String,
    pub generated_at: DateTime<Utc>,
    pub cat_mood: CatMood,
    /// Sessions, most recently active first.
    pub sessions: Vec<SessionRecord>,
    /// Sessions not in [`ActivityState::Done`].
    pub active_session_count: usize,
    /// Sessions working or thinking.
    pub working_session_count: usize,
    /// Tokens counted today (local calendar day) across all sessions.
    pub total_tokens_today: u64,
    /// Reported or list-price cost today; `None` when no counted token had a known price.
    pub total_cost_usd_today: Option<f64>,
    /// Sum of measured speeds of busy sessions; `None` when none is measured.
    pub aggregate_measured_tps: Option<f64>,
    pub collectors: Vec<CollectorHealth>,
    pub update: Option<UpdateInfo>,
}

// ---------------------------------------------------------------------------------------------------------
// Config
// ---------------------------------------------------------------------------------------------------------

/// UI language.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum Language {
    #[default]
    Ko,
    En,
}

/// Default local bind address of the daemon's HTTP endpoints.
pub const DEFAULT_BIND_ADDR: &str = "127.0.0.1:16493";

/// Daemon and hub settings.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct HubConfig {
    /// Loopback address for OTLP and `/v1/events`. Must stay on loopback: data never leaves the machine.
    pub bind_addr: String,
    pub enable_os_detector: bool,
    pub enable_otlp: bool,
    pub enable_momo: bool,
    pub auto_check_updates: bool,
    pub language: Language,
    /// Busy sessions without activity for this long become idle.
    pub idle_timeout_secs: u64,
    /// OS-only stubs and finished sessions without activity for this long are dropped.
    pub stale_timeout_secs: u64,
    /// Environment variables applied to collectors (for example agent home overrides).
    pub env_overrides: BTreeMap<String, String>,
}

impl Default for HubConfig {
    fn default() -> Self {
        Self {
            bind_addr: DEFAULT_BIND_ADDR.to_owned(),
            enable_os_detector: true,
            enable_otlp: true,
            enable_momo: true,
            auto_check_updates: true,
            language: Language::Ko,
            idle_timeout_secs: 90,
            stale_timeout_secs: 600,
            env_overrides: BTreeMap::new(),
        }
    }
}

impl HubConfig {
    /// Checks the bind address is a loopback socket address and the timeouts are consistent.
    pub fn validate(&self) -> Result<(), CoreError> {
        let addr: std::net::SocketAddr =
            self.bind_addr
                .parse()
                .map_err(|e: std::net::AddrParseError| CoreError::InvalidConfig {
                    field: "bind_addr",
                    reason: e.to_string(),
                })?;
        if !addr.ip().is_loopback() {
            return Err(CoreError::InvalidConfig {
                field: "bind_addr",
                reason: "must be a loopback address (local-only)".to_owned(),
            });
        }
        if self.idle_timeout_secs == 0 {
            return Err(CoreError::InvalidConfig {
                field: "idle_timeout_secs",
                reason: "must be > 0".to_owned(),
            });
        }
        if self.stale_timeout_secs < self.idle_timeout_secs {
            return Err(CoreError::InvalidConfig {
                field: "stale_timeout_secs",
                reason: "must be >= idle_timeout_secs".to_owned(),
            });
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn speed_invariant_holds_on_construct_and_deserialize() {
        assert_eq!(SpeedMeasurement::unmeasured().output_tps(), None);
        assert!(SpeedMeasurement::measured(f64::NAN, None).is_err());
        assert!(SpeedMeasurement::measured(-1.0, None).is_err());
        let s = SpeedMeasurement::measured(42.5, Some(1000)).unwrap();
        assert!(s.is_measured());
        assert_eq!(s.output_tps(), Some(42.5));

        let bad: Result<SpeedMeasurement, _> =
            serde_json::from_str(r#"{"output_tps":10.0,"measured":false}"#);
        assert!(bad.is_err(), "unmeasured speed must not carry a value");
        let bad: Result<SpeedMeasurement, _> = serde_json::from_str(r#"{"measured":true}"#);
        assert!(bad.is_err());
        let ok: SpeedMeasurement = serde_json::from_str(r#"{}"#).unwrap();
        assert_eq!(ok, SpeedMeasurement::unmeasured());
        let round: SpeedMeasurement =
            serde_json::from_str(&serde_json::to_string(&s).unwrap()).unwrap();
        assert_eq!(round, s);
    }

    #[test]
    fn usage_accumulate_merge_and_delta() {
        let mut u = TokenUsage {
            input_tokens: 10,
            output_tokens: 5,
            ..Default::default()
        };
        u.accumulate(&TokenUsage {
            input_tokens: 2,
            output_tokens: 3,
            cost_usd: Some(0.5),
            ..Default::default()
        });
        assert_eq!(u.total_tokens(), 20);
        assert_eq!(u.cost_usd, Some(0.5));

        let older = TokenUsage {
            input_tokens: 5,
            output_tokens: 100,
            ..Default::default()
        };
        u.merge_cumulative(&older);
        assert_eq!(
            (u.input_tokens, u.output_tokens),
            (12, 100),
            "merge never goes backwards"
        );

        let delta = u.saturating_delta(&TokenUsage {
            input_tokens: 20,
            ..Default::default()
        });
        assert_eq!(delta.input_tokens, 0);
        assert_eq!(delta.output_tokens, 100);

        let with_reasoning = TokenUsage {
            output_tokens: 10,
            reasoning_tokens: 8,
            ..Default::default()
        };
        assert_eq!(
            with_reasoning.total_tokens(),
            10,
            "reasoning is a subset of output"
        );
    }

    #[test]
    fn endpoint_sanitizer_keeps_host_only() {
        assert_eq!(
            sanitize_endpoint("https://user:secret@API.Anthropic.com:443/v1/messages?key=abc")
                .as_deref(),
            Some("api.anthropic.com")
        );
        assert_eq!(
            sanitize_endpoint("api.openai.com").as_deref(),
            Some("api.openai.com")
        );
        assert_eq!(sanitize_endpoint("[::1]:11434").as_deref(), Some("::1"));
        assert_eq!(
            sanitize_endpoint("http://127.0.0.1:1234/v1").as_deref(),
            Some("127.0.0.1")
        );
        assert_eq!(sanitize_endpoint("  "), None);
        assert_eq!(sanitize_endpoint("bad host!"), None);
    }

    #[test]
    fn label_sanitizer_collapses_and_truncates() {
        assert_eq!(sanitize_label("  my\tproject\n  run "), "my project run");
        let long = "x".repeat(500);
        let cut = sanitize_label(&long);
        assert_eq!(cut.chars().count(), MAX_LABEL_CHARS);
        assert!(cut.ends_with('…'));
    }

    #[test]
    fn serde_shapes_are_stable() {
        assert_eq!(
            serde_json::to_string(&SourceKind::OsNetworkDetector).unwrap(),
            r#""os_network_detector""#
        );
        assert_eq!(
            serde_json::to_string(&ProviderKind::ClaudeCode).unwrap(),
            r#""claude_code""#
        );
        assert_eq!(
            serde_json::to_string(&ProviderKind::Custom("x".into())).unwrap(),
            r#"{"custom":"x"}"#
        );
        assert_eq!(
            serde_json::to_string(&HostEnvironment::Wsl {
                distro: "Ubuntu".into()
            })
            .unwrap(),
            r#"{"kind":"wsl","distro":"Ubuntu"}"#
        );
        let ev = IngestEvent::SessionEnded(SessionEnded {
            source: SourceKind::LocalEventPush,
            session_id: "s1".into(),
            error: false,
            observed_at: DateTime::<Utc>::UNIX_EPOCH,
        });
        let json = serde_json::to_value(&ev).unwrap();
        assert_eq!(json["type"], "session_ended");
        let back: IngestEvent = serde_json::from_value(json).unwrap();
        assert_eq!(back, ev);
    }

    #[test]
    fn source_order_is_precedence() {
        let mut sorted = SourceKind::ALL;
        sorted.sort();
        assert_eq!(sorted, SourceKind::ALL);
        assert!(
            SourceKind::ALL
                .windows(2)
                .all(|w| w[0].fidelity() > w[1].fidelity())
        );
    }

    #[test]
    fn config_defaults_and_validation() {
        let cfg = HubConfig::default();
        assert_eq!(cfg.bind_addr, "127.0.0.1:16493");
        assert!(cfg.validate().is_ok());
        let public = HubConfig {
            bind_addr: "0.0.0.0:16493".into(),
            ..HubConfig::default()
        };
        assert!(
            public.validate().is_err(),
            "only loopback binds are allowed"
        );
        let parsed: HubConfig = serde_json::from_str(r#"{"language":"en"}"#).unwrap();
        assert_eq!(parsed.language, Language::En);
        assert_eq!(parsed.idle_timeout_secs, cfg.idle_timeout_secs);
    }

    #[test]
    fn process_names_and_os_ids() {
        let p = ProcessInfo {
            pid: Some(42),
            name: r"C:\Tools\node.exe".into(),
            exe_path: None,
            host_env: HostEnvironment::Wsl {
                distro: "Ubuntu".into(),
            },
        };
        assert_eq!(p.short_name(), "node");
        assert_eq!(os_session_id(&p), "os:wsl-Ubuntu:42");
        assert!(
            !p.same_process(&ProcessInfo::native(42, "node")),
            "WSL and native pids are different namespaces"
        );
    }
}
