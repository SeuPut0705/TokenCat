//! OTLP/HTTP JSON decoding (logs, metrics, traces) into [`IngestEvent`]s.
//!
//! Understands the OpenTelemetry GenAI semantic conventions (`gen_ai.*`) plus the attribute names the
//! Windows TokenCat telemetry receiver already handles for Claude Code (`claude_code.api_request`,
//! `claude_code.llm_request`, `claude_code.token.usage`, `claude_code.cost.usage`), Codex
//! (`codex.sse_event` token counts) and Gemini CLI / Qwen Code (`*.api_response`).
//!
//! # Privacy
//!
//! Attributes are read through an allowlist of count, id, model and timing keys; anything else is never
//! copied out of the request. Prompt, completion and message content keys (`gen_ai.prompt*`,
//! `gen_ai.completion*`, `gen_ai.content.*`, `gen_ai.input.messages`, ...) are additionally dropped by an
//! explicit denylist, and log bodies are only compared against known event names, never stored.
//!
//! # Honest speed
//!
//! A speed is only produced by [`speed_from`] when a record has both a positive duration and positive
//! output tokens; otherwise the speed is [`SpeedMeasurement::unmeasured`].
//!
//! # Counting each token once
//!
//! - Logs and spans are per-request deltas ([`UsageDelta`]); a repeated request id is counted once.
//! - Claude Code reports each request both as an `api_request` log and an `llm_request` span; spans of
//!   `claude_code.*` without a request id contribute speed only.
//! - Agent-level GenAI spans (`invoke_agent`, ...) aggregate their child calls and contribute no tokens.
//! - Metrics are converted to per-session cumulative totals and sent as [`SessionUpsert::usage`], which
//!   the hub merges by maximum, so they never add on top of the same tokens counted from logs.

use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};
use std::sync::{Mutex, PoisonError};

use chrono::{DateTime, Duration, Utc};
use serde_json::Value;
use thiserror::Error;
use tokencat_core::{
    ActivityState, IngestEvent, ProviderKind, SessionUpsert, SourceKind, SpeedMeasurement,
    TokenUsage, UsageDelta,
};

use crate::provider::{parse_provider_name, slug};

/// The three OTLP/HTTP signals.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum OtlpSignal {
    Logs,
    Metrics,
    Traces,
}

impl OtlpSignal {
    /// The OTLP/HTTP path of this signal.
    pub fn path(self) -> &'static str {
        match self {
            OtlpSignal::Logs => "/v1/logs",
            OtlpSignal::Metrics => "/v1/metrics",
            OtlpSignal::Traces => "/v1/traces",
        }
    }

    fn keys(self) -> (&'static str, &'static str, &'static str) {
        match self {
            OtlpSignal::Logs => ("resourceLogs", "scopeLogs", "logRecords"),
            OtlpSignal::Metrics => ("resourceMetrics", "scopeMetrics", "metrics"),
            OtlpSignal::Traces => ("resourceSpans", "scopeSpans", "spans"),
        }
    }
}

/// The request does not have the OTLP JSON shape.
#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum OtlpError {
    #[error("OTLP request body must be a JSON object")]
    NotObject,
    #[error("`{0}` must be an array of objects")]
    Shape(&'static str),
}

// ---------------------------------------------------------------------------------------------------------
// Privacy: attribute allowlist and content denylist
// ---------------------------------------------------------------------------------------------------------

/// The only attribute keys ever read. Everything else is skipped without being copied.
const ALLOWED_KEYS: &[&str] = &[
    // identity
    "service.name",
    "service.instance.id",
    "session.id",
    "session_id",
    "gen_ai.conversation.id",
    "conversation.id",
    "conversation_id",
    "gen_ai.system",
    "gen_ai.provider.name",
    "gen_ai.operation.name",
    "gen_ai.request.model",
    "gen_ai.response.model",
    "model",
    "request_id",
    "request.id",
    "gen_ai.response.id",
    "response_id",
    "event.name",
    "event_name",
    "success",
    "role",
    "subagent_name",
    "type",
    "gen_ai.token.type",
    // GenAI semantic-convention usage
    "gen_ai.usage.input_tokens",
    "gen_ai.usage.prompt_tokens",
    "gen_ai.usage.output_tokens",
    "gen_ai.usage.completion_tokens",
    "gen_ai.usage.cache_read.input_tokens",
    "gen_ai.usage.cache_read_input_tokens",
    "gen_ai.usage.cache_creation.input_tokens",
    "gen_ai.usage.cache_creation_input_tokens",
    "gen_ai.usage.reasoning.output_tokens",
    "gen_ai.usage.reasoning_tokens",
    "gen_ai.client.operation.duration",
    // Claude Code
    "input_tokens",
    "output_tokens",
    "cache_read_tokens",
    "cache_creation_tokens",
    "cost_usd",
    "duration_ms",
    // Codex / Gemini CLI / Qwen Code
    "input_token_count",
    "output_token_count",
    "cached_token_count",
    "cached_content_token_count",
    "thoughts_token_count",
    "reasoning_token_count",
];

/// True for attribute keys that may carry prompt, completion or message content. They are dropped before
/// the allowlist is even consulted.
pub fn is_content_key(key: &str) -> bool {
    const CONTENT_PREFIXES: &[&str] = &[
        "gen_ai.prompt",
        "gen_ai.completion",
        "gen_ai.content",
        "gen_ai.input.messages",
        "gen_ai.output.messages",
        "gen_ai.system_instructions",
        "gen_ai.tool.call.arguments",
        "gen_ai.tool.call.result",
        "gen_ai.tool.definitions",
        "gen_ai.choice",
        "gen_ai.user.message",
        "gen_ai.assistant.message",
        "gen_ai.system.message",
        "gen_ai.tool.message",
        "llm.prompts",
        "llm.completions",
        "llm.input_messages",
        "llm.output_messages",
        "input.value",
        "output.value",
    ];
    const CONTENT_WORDS: &[&str] = &[
        "prompt",
        "completion",
        "content",
        "message",
        "messages",
        "body",
        "text",
        "input.value",
        "output.value",
    ];
    let key = key.trim();
    CONTENT_PREFIXES.iter().any(|p| key.starts_with(p))
        || CONTENT_WORDS
            .iter()
            .any(|w| key == *w || key.ends_with(&format!(".{w}")))
}

#[derive(Debug, Clone, PartialEq)]
enum Attr {
    Str(String),
    Int(i64),
    Double(f64),
    Bool(bool),
}

/// Allowlisted attributes of one record (resource attributes merged under record attributes).
#[derive(Debug, Clone, Default, PartialEq)]
struct Attrs(BTreeMap<&'static str, Attr>);

const MAX_ATTR_STRING_CHARS: usize = 256;

impl Attrs {
    fn parse(list: Option<&Value>) -> Self {
        let mut attrs = Attrs::default();
        attrs.extend_from(list);
        attrs
    }

    fn extend_from(&mut self, list: Option<&Value>) {
        let Some(Value::Array(items)) = list else {
            return;
        };
        for item in items {
            let Some(key) = item.get("key").and_then(Value::as_str) else {
                continue;
            };
            if is_content_key(key) {
                continue;
            }
            let Some(&allowed) = ALLOWED_KEYS.iter().find(|k| **k == key) else {
                continue;
            };
            if let Some(value) = item.get("value").and_then(any_value) {
                self.0.insert(allowed, value);
            }
        }
    }

    fn merged(&self, record: Option<&Value>) -> Self {
        let mut merged = self.clone();
        merged.extend_from(record);
        merged
    }

    fn text(&self, keys: &[&str]) -> Option<&str> {
        keys.iter().find_map(|k| match self.0.get(*k) {
            Some(Attr::Str(s)) if !s.trim().is_empty() => Some(s.trim()),
            _ => None,
        })
    }

    fn id(&self, keys: &[&str]) -> Option<String> {
        if let Some(text) = self.text(keys) {
            return Some(text.to_owned());
        }
        keys.iter().find_map(|k| match self.0.get(*k) {
            Some(Attr::Int(i)) => Some(i.to_string()),
            _ => None,
        })
    }

    fn num(&self, key: &str) -> Option<f64> {
        let n = match self.0.get(key)? {
            Attr::Int(i) => *i as f64,
            Attr::Double(d) => *d,
            Attr::Str(s) => s.trim().parse().ok()?,
            Attr::Bool(_) => return None,
        };
        (n.is_finite() && n >= 0.0).then_some(n)
    }

    fn count(&self, key: &str) -> Option<u64> {
        self.num(key).map(|n| n.round() as u64)
    }

    fn first_count(&self, keys: &[&str]) -> Option<u64> {
        keys.iter().find_map(|k| self.count(k))
    }

    fn flag(&self, key: &str) -> Option<bool> {
        match self.0.get(key)? {
            Attr::Bool(b) => Some(*b),
            Attr::Str(s) => s.trim().parse().ok(),
            _ => None,
        }
    }
}

fn any_value(value: &Value) -> Option<Attr> {
    if let Some(s) = value.get("stringValue").and_then(Value::as_str) {
        return Some(Attr::Str(s.chars().take(MAX_ATTR_STRING_CHARS).collect()));
    }
    if let Some(v) = value.get("intValue") {
        return int_of(v).map(Attr::Int);
    }
    if let Some(v) = value.get("doubleValue") {
        return match v {
            Value::Number(n) => n.as_f64().map(Attr::Double),
            Value::String(s) => s.parse().ok().map(Attr::Double),
            _ => None,
        };
    }
    value
        .get("boolValue")
        .and_then(Value::as_bool)
        .map(Attr::Bool)
}

fn int_of(v: &Value) -> Option<i64> {
    match v {
        Value::Number(n) => n.as_i64().or_else(|| n.as_f64().map(|f| f as i64)),
        Value::String(s) => s.trim().parse().ok(),
        _ => None,
    }
}

fn num_of(v: Option<&Value>) -> Option<f64> {
    match v? {
        Value::Number(n) => n.as_f64(),
        Value::String(s) => s.trim().parse().ok(),
        _ => None,
    }
}

/// Converts an OTLP `*UnixNano` value; zero and out-of-range values become `None`.
fn nanos(v: Option<&Value>) -> Option<i64> {
    let n = match v? {
        Value::Number(n) => n.as_i64().or_else(|| n.as_u64().map(|u| u as i64))?,
        Value::String(s) => s.trim().parse().ok()?,
        _ => return None,
    };
    (n > 0).then_some(n)
}

fn timestamp(n: Option<i64>, now: DateTime<Utc>) -> DateTime<Utc> {
    match n.map(DateTime::<Utc>::from_timestamp_nanos) {
        // Clock skew: never let a sender put activity in the future.
        Some(at) if at <= now + Duration::minutes(5) => at,
        _ => now,
    }
}

fn objects<'a>(parent: &'a Value, key: &'static str) -> Result<&'a [Value], OtlpError> {
    match parent.get(key) {
        None | Some(Value::Null) => Ok(&[]),
        Some(Value::Array(items)) if items.iter().all(Value::is_object) => Ok(items),
        Some(_) => Err(OtlpError::Shape(key)),
    }
}

// ---------------------------------------------------------------------------------------------------------
// Identity and usage
// ---------------------------------------------------------------------------------------------------------

const SESSION_KEYS: &[&str] = &[
    "session.id",
    "session_id",
    "gen_ai.conversation.id",
    "conversation.id",
    "conversation_id",
];
const REQUEST_KEYS: &[&str] = &[
    "request_id",
    "request.id",
    "gen_ai.response.id",
    "response_id",
];
const MODEL_KEYS: &[&str] = &["gen_ai.response.model", "gen_ai.request.model", "model"];
const EVENT_KEYS: &[&str] = &["event.name", "event_name"];

#[derive(Debug, Clone)]
struct Identity {
    provider: ProviderKind,
    session_id: String,
    /// The sender named the session; otherwise the id is derived from the service.
    explicit: bool,
    model: Option<String>,
}

fn provider_of(attrs: &Attrs, record_name: Option<&str>) -> ProviderKind {
    let service = attrs
        .text(&["service.name"])
        .filter(|s| !s.starts_with("unknown_service"));
    if let Some(service) = service {
        let p = parse_provider_name(service);
        if !p.is_generic() {
            return p;
        }
    }
    if let Some(name) = record_name {
        for (prefix, provider) in [
            ("claude_code.", ProviderKind::ClaudeCode),
            ("codex.", ProviderKind::Codex),
            ("gemini_cli.", ProviderKind::Gemini),
            ("qwen-code.", ProviderKind::Qwen),
        ] {
            if name.starts_with(prefix) {
                return provider;
            }
        }
    }
    match attrs.text(&["gen_ai.provider.name", "gen_ai.system"]) {
        Some(system) => match parse_provider_name(system) {
            p @ (ProviderKind::Ollama | ProviderKind::LmStudio) => p,
            // `openai`, `anthropic`, ... name the API vendor, not the agent.
            _ => ProviderKind::GenericLlm,
        },
        None => ProviderKind::GenericLlm,
    }
}

fn identity(attrs: &Attrs, record_name: Option<&str>) -> Identity {
    let provider = provider_of(attrs, record_name);
    let model = attrs.text(MODEL_KEYS).map(str::to_owned);
    match attrs.id(SESSION_KEYS) {
        Some(session_id) => Identity {
            provider,
            session_id: session_id.chars().take(256).collect(),
            explicit: true,
            model,
        },
        None => {
            let owner = attrs
                .text(&["service.name"])
                .filter(|s| !s.starts_with("unknown_service"))
                .or_else(|| attrs.text(&["gen_ai.provider.name", "gen_ai.system"]))
                .map_or_else(|| slug(provider.display_name()), slug);
            let instance = attrs
                .text(&["service.instance.id"])
                .or(model.as_deref())
                .map_or_else(|| "default".to_owned(), slug);
            Identity {
                provider,
                session_id: format!("otlp:{owner}:{instance}"),
                explicit: false,
                model,
            }
        }
    }
}

/// Token usage of one request, normalized so `input_tokens` never includes cache tokens (the GenAI
/// convention, Codex and Gemini include cached input in their input count; Claude does not).
fn usage_of(attrs: &Attrs) -> Option<TokenUsage> {
    let cost_usd = attrs.num("cost_usd");

    let gen_in = attrs.first_count(&["gen_ai.usage.input_tokens", "gen_ai.usage.prompt_tokens"]);
    let gen_out = attrs.first_count(&[
        "gen_ai.usage.output_tokens",
        "gen_ai.usage.completion_tokens",
    ]);
    let gen_cr = attrs.first_count(&[
        "gen_ai.usage.cache_read.input_tokens",
        "gen_ai.usage.cache_read_input_tokens",
    ]);
    let gen_cw = attrs.first_count(&[
        "gen_ai.usage.cache_creation.input_tokens",
        "gen_ai.usage.cache_creation_input_tokens",
    ]);
    if gen_in.is_some() || gen_out.is_some() || gen_cr.is_some() || gen_cw.is_some() {
        let (cr, cw) = (gen_cr.unwrap_or(0), gen_cw.unwrap_or(0));
        return Some(TokenUsage {
            input_tokens: gen_in.unwrap_or(0).saturating_sub(cr.saturating_add(cw)),
            output_tokens: gen_out.unwrap_or(0),
            cache_read_tokens: cr,
            cache_write_tokens: cw,
            reasoning_tokens: attrs
                .first_count(&[
                    "gen_ai.usage.reasoning.output_tokens",
                    "gen_ai.usage.reasoning_tokens",
                ])
                .unwrap_or(0),
            cost_usd,
        });
    }

    let (ci, co) = (attrs.count("input_tokens"), attrs.count("output_tokens"));
    let (ccr, ccw) = (
        attrs.count("cache_read_tokens"),
        attrs.count("cache_creation_tokens"),
    );
    if ci.is_some() || co.is_some() || ccr.is_some() || ccw.is_some() {
        return Some(TokenUsage {
            input_tokens: ci.unwrap_or(0),
            output_tokens: co.unwrap_or(0),
            cache_read_tokens: ccr.unwrap_or(0),
            cache_write_tokens: ccw.unwrap_or(0),
            reasoning_tokens: 0,
            cost_usd,
        });
    }

    let (ti, to) = (
        attrs.count("input_token_count"),
        attrs.count("output_token_count"),
    );
    if ti.is_some() || to.is_some() {
        let cached = attrs
            .first_count(&["cached_token_count", "cached_content_token_count"])
            .unwrap_or(0);
        // Gemini reports thoughts apart from candidates; OpenAI-style reasoning is already in output.
        let thoughts = attrs.count("thoughts_token_count").unwrap_or(0);
        return Some(TokenUsage {
            input_tokens: ti.unwrap_or(0).saturating_sub(cached),
            output_tokens: to.unwrap_or(0).saturating_add(thoughts),
            cache_read_tokens: cached,
            cache_write_tokens: 0,
            reasoning_tokens: attrs.count("reasoning_token_count").unwrap_or(thoughts),
            cost_usd,
        });
    }

    cost_usd.map(|cost| TokenUsage {
        cost_usd: Some(cost),
        ..TokenUsage::default()
    })
}

/// A genuinely measured speed when `duration_ms > 0` and `output_tokens > 0`, else unmeasured.
pub fn speed_from(output_tokens: u64, duration_ms: f64) -> SpeedMeasurement {
    if output_tokens == 0 || !duration_ms.is_finite() || duration_ms <= 0.0 {
        return SpeedMeasurement::unmeasured();
    }
    let tps = output_tokens as f64 / (duration_ms / 1000.0);
    SpeedMeasurement::measured(tps, Some(duration_ms.round() as u64))
        .unwrap_or(SpeedMeasurement::unmeasured())
}

// ---------------------------------------------------------------------------------------------------------
// Decoder
// ---------------------------------------------------------------------------------------------------------

const MAX_SEEN_REQUESTS: usize = 4096;
const MAX_TRACKED_SERIES: usize = 8192;

#[derive(Debug, Default)]
struct DecoderState {
    seen_order: VecDeque<String>,
    seen: HashSet<String>,
    /// Last cumulative value per metric series.
    series: HashMap<String, f64>,
    /// Running per-session totals built from metrics.
    metric_totals: HashMap<String, TokenUsage>,
}

impl DecoderState {
    /// Records a request id; returns false when it was already counted.
    fn first_sighting(&mut self, key: String) -> bool {
        if self.seen.contains(&key) {
            return false;
        }
        if self.seen_order.len() >= MAX_SEEN_REQUESTS
            && let Some(old) = self.seen_order.pop_front()
        {
            self.seen.remove(&old);
        }
        self.seen.insert(key.clone());
        self.seen_order.push_back(key);
        true
    }
}

/// Stateful OTLP JSON decoder (request-id dedup and metric series tracking). Share one per server.
#[derive(Debug, Default)]
pub struct OtlpDecoder {
    state: Mutex<DecoderState>,
}

/// One request (log record or span) worth reporting.
struct Observation {
    id: Identity,
    usage: Option<TokenUsage>,
    speed: Option<SpeedMeasurement>,
    observed_at: DateTime<Utc>,
}

impl OtlpDecoder {
    pub fn new() -> Self {
        Self::default()
    }

    /// Decodes one OTLP/HTTP JSON request body. An empty object is an empty batch.
    pub fn decode(
        &self,
        signal: OtlpSignal,
        root: &Value,
        now: DateTime<Utc>,
    ) -> Result<Vec<IngestEvent>, OtlpError> {
        if !root.is_object() {
            return Err(OtlpError::NotObject);
        }
        let (resource_key, scope_key, items_key) = signal.keys();
        let mut observations = Vec::new();
        let mut metric_points = Vec::new();
        for resource in objects(root, resource_key)? {
            let resource_attrs =
                Attrs::parse(resource.get("resource").and_then(|r| r.get("attributes")));
            for scope in objects(resource, scope_key)? {
                for item in objects(scope, items_key)? {
                    match signal {
                        OtlpSignal::Logs => {
                            observations.extend(self.log_record(&resource_attrs, item, now));
                        }
                        OtlpSignal::Traces => {
                            observations.extend(self.span(&resource_attrs, item, now));
                        }
                        OtlpSignal::Metrics => {
                            metric_point_values(&resource_attrs, item, now, &mut metric_points);
                        }
                    }
                }
            }
        }
        Ok(match signal {
            OtlpSignal::Metrics => self.metric_events(metric_points),
            _ => observations
                .into_iter()
                .flat_map(observation_events)
                .collect(),
        })
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, DecoderState> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn log_record(&self, resource: &Attrs, log: &Value, now: DateTime<Utc>) -> Option<Observation> {
        let attrs = resource.merged(log.get("attributes"));
        if attrs.flag("success") == Some(false) {
            return None;
        }
        // The body is only compared against event-name shapes, never stored.
        let body_name = log
            .get("body")
            .and_then(|b| b.get("stringValue"))
            .and_then(Value::as_str)
            .filter(|s| looks_like_event_name(s));
        let name = attrs.text(EVENT_KEYS).or(body_name);
        let observed_at = timestamp(
            nanos(log.get("timeUnixNano")).or_else(|| nanos(log.get("observedTimeUnixNano"))),
            now,
        );
        let duration_ms = attrs.num("duration_ms").or_else(|| {
            attrs
                .num("gen_ai.client.operation.duration")
                .map(|s| s * 1000.0)
        });
        // Codex `sse_event` durations time one stream event, not the generation; Gemini/Qwen subagent
        // and utility calls share the parent session id.
        let speed_eligible = !name.is_some_and(|n| n.starts_with("codex."))
            && !attrs.0.contains_key("subagent_name")
            && attrs.text(&["role"]).is_none_or(|r| r == "main");
        self.observe(
            &attrs,
            name,
            duration_ms,
            speed_eligible,
            false,
            observed_at,
        )
    }

    fn span(&self, resource: &Attrs, span: &Value, now: DateTime<Utc>) -> Option<Observation> {
        let attrs = resource.merged(span.get("attributes"));
        if attrs.flag("success") == Some(false) {
            return None;
        }
        let name = span.get("name").and_then(Value::as_str);
        let failed = span
            .get("status")
            .and_then(|s| s.get("code"))
            .and_then(int_of)
            == Some(2);
        let start = nanos(span.get("startTimeUnixNano"));
        let end = nanos(span.get("endTimeUnixNano"));
        let observed_at = timestamp(end.or(start), now);
        let duration_ms = attrs
            .num("duration_ms")
            .or_else(|| {
                attrs
                    .num("gen_ai.client.operation.duration")
                    .map(|s| s * 1000.0)
            })
            .or_else(|| match (start, end) {
                (Some(s), Some(e)) if e > s => Some((e - s) as f64 / 1_000_000.0),
                _ => None,
            });
        let aggregate = attrs
            .text(&["gen_ai.operation.name"])
            .is_some_and(|op| matches!(op, "invoke_agent" | "create_agent" | "invoke_workflow"));
        let claude_span = name.is_some_and(|n| n.starts_with("claude_code."));
        let speed_only = aggregate || (claude_span && attrs.id(REQUEST_KEYS).is_none());
        self.observe(
            &attrs,
            name,
            duration_ms,
            !failed && !aggregate,
            speed_only,
            observed_at,
        )
    }

    fn observe(
        &self,
        attrs: &Attrs,
        name: Option<&str>,
        duration_ms: Option<f64>,
        speed_eligible: bool,
        speed_only: bool,
        observed_at: DateTime<Utc>,
    ) -> Option<Observation> {
        let id = identity(attrs, name);
        let mut usage = usage_of(attrs);
        // A counted request reports its own speed: measured when timed, otherwise honestly unmeasured.
        // Records whose timing is not generation time (agent spans, Codex SSE events, subagents, failed
        // spans) leave the session's speed alone.
        let speed = match usage {
            Some(u) if speed_eligible => {
                Some(duration_ms.map_or(SpeedMeasurement::unmeasured(), |d| {
                    speed_from(u.output_tokens, d)
                }))
            }
            _ => None,
        };
        let duplicate = attrs.id(REQUEST_KEYS).is_some_and(|rid| {
            usage.is_some()
                && !speed_only
                && !self
                    .lock()
                    .first_sighting(format!("{}|{}", id.session_id, rid))
        });
        if speed_only || duplicate {
            usage = None;
        }
        if usage.is_none() && speed.is_none_or(|s| !s.is_measured()) && !id.explicit {
            return None;
        }
        Some(Observation {
            id,
            usage: usage.filter(|u| !u.is_empty()),
            speed,
            observed_at,
        })
    }

    fn metric_events(&self, points: Vec<MetricPoint>) -> Vec<IngestEvent> {
        #[derive(Default)]
        struct Agg {
            provider: Option<ProviderKind>,
            model: Option<String>,
            observed_at: Option<DateTime<Utc>>,
            delta: TokenUsage,
            tokens: bool,
            duration_s: f64,
        }
        let mut aggs: BTreeMap<String, Agg> = BTreeMap::new();
        {
            let mut state = self.lock();
            if state.series.len() > MAX_TRACKED_SERIES {
                state.series.clear();
            }
            for p in points {
                let delta = if p.cumulative {
                    let previous = state.series.insert(p.series_key, p.value);
                    match previous {
                        Some(prev) if p.value >= prev => p.value - prev,
                        _ => p.value,
                    }
                } else {
                    p.value
                };
                if delta <= 0.0 {
                    continue;
                }
                let agg = aggs.entry(p.id.session_id.clone()).or_default();
                if agg.provider.as_ref().is_none_or(ProviderKind::is_generic) {
                    agg.provider = Some(p.id.provider.clone());
                }
                agg.model = agg.model.take().or(p.id.model.clone());
                agg.observed_at = agg.observed_at.max(Some(p.observed_at));
                let tokens = delta.round() as u64;
                let d = &mut agg.delta;
                match p.kind {
                    MetricKind::Input => d.input_tokens = d.input_tokens.saturating_add(tokens),
                    MetricKind::Output => d.output_tokens = d.output_tokens.saturating_add(tokens),
                    MetricKind::CacheRead => {
                        d.cache_read_tokens = d.cache_read_tokens.saturating_add(tokens);
                    }
                    MetricKind::CacheWrite => {
                        d.cache_write_tokens = d.cache_write_tokens.saturating_add(tokens);
                    }
                    MetricKind::Cost => d.cost_usd = Some(d.cost_usd.unwrap_or(0.0) + delta),
                    MetricKind::DurationSeconds => agg.duration_s += delta,
                }
                agg.tokens |= p.kind != MetricKind::DurationSeconds;
            }
            if state.metric_totals.len() > MAX_TRACKED_SERIES {
                state.metric_totals.clear();
            }
            let mut events = Vec::new();
            for (session_id, agg) in aggs {
                let speed = speed_from(agg.delta.output_tokens, agg.duration_s * 1000.0);
                if !agg.tokens && !speed.is_measured() {
                    continue;
                }
                let observed_at = agg.observed_at.unwrap_or_else(Utc::now);
                let mut upsert = SessionUpsert::new(
                    SourceKind::Otlp,
                    session_id.clone(),
                    agg.provider.unwrap_or(ProviderKind::GenericLlm),
                    observed_at,
                );
                upsert.model = agg.model;
                if agg.tokens {
                    let total = state.metric_totals.entry(session_id).or_default();
                    total.accumulate(&agg.delta);
                    upsert.usage = Some(*total);
                    upsert.state = Some(ActivityState::Working);
                }
                // Metrics aggregate many requests: only a measured speed may replace the session's.
                upsert.speed = speed.is_measured().then_some(speed);
                events.push(IngestEvent::SessionUpsert(upsert));
            }
            events
        }
    }
}

fn looks_like_event_name(s: &str) -> bool {
    s.len() <= 96
        && s.contains(['.', '_'])
        && s.chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'))
}

fn observation_events(o: Observation) -> Vec<IngestEvent> {
    let mut upsert = SessionUpsert::new(
        SourceKind::Otlp,
        o.id.session_id.clone(),
        o.id.provider,
        o.observed_at,
    );
    upsert.model = o.id.model.clone();
    upsert.state = Some(ActivityState::Working);
    upsert.speed = o.speed;
    let mut events = vec![IngestEvent::SessionUpsert(upsert)];
    if let Some(delta) = o.usage {
        events.push(IngestEvent::UsageDelta(UsageDelta {
            source: SourceKind::Otlp,
            session_id: o.id.session_id,
            delta,
            model: o.id.model,
            speed: None,
            observed_at: o.observed_at,
        }));
    }
    events
}

// ---------------------------------------------------------------------------------------------------------
// Metrics
// ---------------------------------------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum MetricKind {
    Input,
    Output,
    CacheRead,
    CacheWrite,
    Cost,
    DurationSeconds,
}

struct MetricPoint {
    id: Identity,
    kind: MetricKind,
    value: f64,
    cumulative: bool,
    series_key: String,
    observed_at: DateTime<Utc>,
}

fn metric_point_values(
    resource: &Attrs,
    metric: &Value,
    now: DateTime<Utc>,
    out: &mut Vec<MetricPoint>,
) {
    let Some(name) = metric.get("name").and_then(Value::as_str) else {
        return;
    };
    if !matches!(
        name,
        "gen_ai.client.token.usage"
            | "gen_ai.client.operation.duration"
            | "claude_code.token.usage"
            | "claude_code.cost.usage"
    ) {
        return;
    }
    let unit = metric.get("unit").and_then(Value::as_str).unwrap_or("");
    let (data, histogram) = if let Some(h) = metric.get("histogram") {
        (h, true)
    } else if let Some(h) = metric.get("exponentialHistogram") {
        (h, true)
    } else if let Some(s) = metric.get("sum") {
        (s, false)
    } else {
        return;
    };
    // 1 = DELTA, 2 = CUMULATIVE; treat unspecified as cumulative so a resend never double counts.
    let cumulative = data.get("aggregationTemporality").and_then(int_of) != Some(1);
    let Ok(points) = objects(data, "dataPoints") else {
        return;
    };
    for point in points {
        let attrs = resource.merged(point.get("attributes"));
        let kind = match name {
            "gen_ai.client.token.usage" => match attrs.text(&["gen_ai.token.type"]) {
                Some("input") => MetricKind::Input,
                Some("output") => MetricKind::Output,
                _ => continue,
            },
            "claude_code.token.usage" => match attrs.text(&["type"]) {
                Some("input") => MetricKind::Input,
                Some("output") => MetricKind::Output,
                Some("cacheRead") => MetricKind::CacheRead,
                Some("cacheCreation") => MetricKind::CacheWrite,
                _ => continue,
            },
            "claude_code.cost.usage" => MetricKind::Cost,
            _ => MetricKind::DurationSeconds,
        };
        let raw = if histogram {
            num_of(point.get("sum"))
        } else {
            num_of(point.get("asDouble"))
                .or_else(|| point.get("asInt").and_then(int_of).map(|i| i as f64))
        };
        let Some(mut value) = raw.filter(|v| v.is_finite() && *v >= 0.0) else {
            continue;
        };
        if kind == MetricKind::DurationSeconds && unit == "ms" {
            value /= 1000.0;
        }
        let start = nanos(point.get("startTimeUnixNano")).unwrap_or(0);
        out.push(MetricPoint {
            id: identity(&attrs, Some(name)),
            kind,
            value,
            cumulative,
            series_key: format!("{name}|{start}|{:?}", attrs.0),
            observed_at: timestamp(nanos(point.get("timeUnixNano")), now),
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn kv(key: &str, value: Value) -> Value {
        json!({"key": key, "value": value})
    }

    #[test]
    fn content_keys_are_denied() {
        for key in [
            "gen_ai.prompt",
            "gen_ai.prompt.0.content",
            "gen_ai.completion.0.content",
            "gen_ai.content.prompt",
            "gen_ai.input.messages",
            "llm.prompts.0.content",
            "prompt",
            "message.content",
            "body",
        ] {
            assert!(is_content_key(key), "{key}");
        }
        for key in [
            "gen_ai.usage.input_tokens",
            "session.id",
            "model",
            "duration_ms",
        ] {
            assert!(!is_content_key(key), "{key}");
        }
    }

    #[test]
    fn genai_usage_excludes_cache_from_input() {
        let attrs = Attrs::parse(Some(&json!([
            kv("gen_ai.usage.input_tokens", json!({"intValue": "1000"})),
            kv(
                "gen_ai.usage.cache_read.input_tokens",
                json!({"intValue": 600})
            ),
            kv(
                "gen_ai.usage.cache_creation.input_tokens",
                json!({"intValue": "100"})
            ),
            kv("gen_ai.usage.output_tokens", json!({"intValue": "50"})),
        ])));
        let u = usage_of(&attrs).unwrap();
        assert_eq!(
            (
                u.input_tokens,
                u.cache_read_tokens,
                u.cache_write_tokens,
                u.output_tokens
            ),
            (300, 600, 100, 50)
        );
    }

    #[test]
    fn speed_requires_duration_and_output() {
        assert_eq!(speed_from(100, 2000.0).output_tps(), Some(50.0));
        assert!(!speed_from(0, 2000.0).is_measured());
        assert!(!speed_from(100, 0.0).is_measured());
        assert!(!speed_from(100, f64::NAN).is_measured());
    }

    #[test]
    fn repeated_request_id_counts_once() {
        let body = json!({"resourceLogs": [{
            "resource": {"attributes": [kv("service.name", json!({"stringValue": "claude-code"}))]},
            "scopeLogs": [{"logRecords": [{
                "attributes": [
                    kv("event.name", json!({"stringValue": "api_request"})),
                    kv("session.id", json!({"stringValue": "s1"})),
                    kv("request_id", json!({"stringValue": "r1"})),
                    kv("output_tokens", json!({"intValue": "10"})),
                ]
            }]}]
        }]});
        let decoder = OtlpDecoder::new();
        let first = decoder.decode(OtlpSignal::Logs, &body, Utc::now()).unwrap();
        let second = decoder.decode(OtlpSignal::Logs, &body, Utc::now()).unwrap();
        let deltas = |evs: &[IngestEvent]| {
            evs.iter()
                .filter(|e| matches!(e, IngestEvent::UsageDelta(_)))
                .count()
        };
        assert_eq!(deltas(&first), 1);
        assert_eq!(deltas(&second), 0);
    }

    #[test]
    fn bad_shapes_are_errors_and_empty_is_ok() {
        let decoder = OtlpDecoder::new();
        assert!(
            decoder
                .decode(OtlpSignal::Logs, &json!({}), Utc::now())
                .unwrap()
                .is_empty()
        );
        assert_eq!(
            decoder.decode(OtlpSignal::Logs, &json!([]), Utc::now()),
            Err(OtlpError::NotObject)
        );
        assert_eq!(
            decoder.decode(OtlpSignal::Traces, &json!({"resourceSpans": 3}), Utc::now()),
            Err(OtlpError::Shape("resourceSpans"))
        );
    }
}
