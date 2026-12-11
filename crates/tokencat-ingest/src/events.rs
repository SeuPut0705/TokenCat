//! Normalization of `POST /v1/events` payloads into [`IngestEvent`]s.
//!
//! Accepted shapes:
//!
//! - one native [`IngestEvent`] object (`{"type": "session_upsert", ...}`),
//! - a batch `{"events": [...]}` or a bare JSON array `[...]`,
//! - a friendly flat event ([`FlatEvent`]) so any script can integrate with one `curl`:
//!   `{"session_id": "s1", "provider": "my-agent", "state": "working", "output_tokens": 120}`.
//!
//! Every pushed event is stamped [`SourceKind::LocalEventPush`] whatever `source` it claims, so a local
//! script cannot outrank log parsers or OTLP. Event types reserved for built-in collectors (OS activity,
//! collector heartbeats, update status) are rejected.

use chrono::{DateTime, Utc};
use serde::Deserialize;
use serde_json::{Map, Value};
use tokencat_core::{
    ActivityState, IngestEvent, ProcessInfo, ProviderKind, SessionUpsert, SourceKind,
    SpeedMeasurement, TokenUsage, UsageDelta,
};

use crate::provider::parse_provider_name;

/// Maximum events accepted in one `/v1/events` request.
pub const MAX_EVENTS_PER_REQUEST: usize = 1000;
/// Maximum length of a pushed session id.
pub const MAX_SESSION_ID_CHARS: usize = 256;
const MAX_MODEL_CHARS: usize = 128;
const MAX_PROCESS_NAME_CHARS: usize = 128;
const MAX_WORKSPACE_CHARS: usize = 512;

/// Result of normalizing one `/v1/events` request.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct NormalizedEvents {
    /// Events to ingest, in request order.
    pub events: Vec<IngestEvent>,
    /// Number of request items that were accepted (one flat item may produce several events).
    pub accepted: usize,
    /// `(item index, reason)` for every rejected item. Reasons never echo field values.
    pub rejected: Vec<(usize, String)>,
}

/// How the token counts of a [`FlatEvent`] are meant.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum UsageMode {
    /// Totals for the whole session so far (merged by maximum, safe to resend).
    #[default]
    Cumulative,
    /// Tokens of one request or turn (added to the session).
    Delta,
}

/// The friendly flat event shape of `POST /v1/events`. Unknown fields (including any content such as a
/// prompt) are ignored and never stored.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct FlatEvent {
    pub session_id: String,
    pub label: Option<String>,
    /// A provider name (`"claude-code"`, `"codex"`, `"my-agent"`) or a native [`ProviderKind`] value.
    pub provider: Option<Value>,
    pub model: Option<String>,
    /// `working`, `thinking`, `waiting`, `idle`, `done` or `error` (plus a few aliases such as `running`).
    pub state: Option<String>,
    pub input_tokens: Option<u64>,
    pub output_tokens: Option<u64>,
    pub cache_read_tokens: Option<u64>,
    #[serde(alias = "cache_creation_tokens")]
    pub cache_write_tokens: Option<u64>,
    pub reasoning_tokens: Option<u64>,
    pub cost_usd: Option<f64>,
    pub usage_mode: Option<UsageMode>,
    /// A speed the pusher genuinely measured.
    pub output_tps: Option<f64>,
    pub sample_window_ms: Option<u64>,
    /// Generation time of this delta's output; with `usage_mode: "delta"` and `output_tokens > 0` the
    /// speed is computed from it when `output_tps` is absent.
    pub duration_ms: Option<f64>,
    pub workspace: Option<String>,
    pub remote_endpoint: Option<String>,
    pub pid: Option<u32>,
    pub process_name: Option<String>,
    pub observed_at: Option<DateTime<Utc>>,
    pub started_at: Option<DateTime<Utc>>,
}

/// Splits a request body into items and normalizes each one.
///
/// Returns `Err` only when the request as a whole is unusable (too many events).
pub fn normalize_events_payload(
    payload: Value,
    now: DateTime<Utc>,
) -> Result<NormalizedEvents, String> {
    let items = match payload {
        Value::Array(items) => items,
        Value::Object(mut map)
            if !map.contains_key("type")
                && !map.contains_key("session_id")
                && map.get("events").is_some_and(Value::is_array) =>
        {
            match map.remove("events") {
                Some(Value::Array(items)) => items,
                _ => Vec::new(),
            }
        }
        single => vec![single],
    };
    if items.len() > MAX_EVENTS_PER_REQUEST {
        return Err(format!(
            "too many events in one request (max {MAX_EVENTS_PER_REQUEST})"
        ));
    }
    let mut out = NormalizedEvents::default();
    for (index, item) in items.into_iter().enumerate() {
        match normalize_item(item, now) {
            Ok(events) => {
                out.accepted += 1;
                out.events.extend(events);
            }
            Err(reason) => out.rejected.push((index, reason)),
        }
    }
    Ok(out)
}

/// Normalizes one item (native or flat).
pub fn normalize_item(item: Value, now: DateTime<Utc>) -> Result<Vec<IngestEvent>, String> {
    let Value::Object(mut map) = item else {
        return Err("event must be a JSON object".to_owned());
    };
    match map.get("type").and_then(Value::as_str) {
        Some(kind @ ("session_upsert" | "usage_delta" | "session_ended")) => {
            let kind = kind.to_owned();
            normalize_native(&mut map, now)
                .map(|event| vec![event])
                .map_err(|e| format!("invalid `{kind}` event: {e}"))
        }
        Some("os_llm_activity" | "collector_heartbeat" | "update_status_changed") => {
            Err("this event type is reserved for built-in collectors".to_owned())
        }
        Some(_) => Err("unknown event type".to_owned()),
        None if map.get("type").is_some() => Err("`type` must be a string".to_owned()),
        None => {
            let flat: FlatEvent = serde_json::from_value(Value::Object(map))
                .map_err(|e| format!("invalid flat event: {}", serde_reason(&e)))?;
            flat_to_events(flat, now)
        }
    }
}

fn normalize_native(
    map: &mut Map<String, Value>,
    now: DateTime<Utc>,
) -> Result<IngestEvent, String> {
    map.insert(
        "source".to_owned(),
        Value::String("local_event_push".to_owned()),
    );
    if map.get("observed_at").is_none_or(Value::is_null) {
        map.insert(
            "observed_at".to_owned(),
            serde_json::to_value(now).map_err(|e| e.to_string())?,
        );
    }
    let mut event: IngestEvent =
        serde_json::from_value(Value::Object(std::mem::take(map))).map_err(|e| serde_reason(&e))?;
    let session_id = match &mut event {
        IngestEvent::SessionUpsert(u) => {
            check_cost(u.usage.and_then(|usage| usage.cost_usd))?;
            u.model = non_empty(u.model.take(), MAX_MODEL_CHARS);
            u.workspace = non_empty(u.workspace.take(), MAX_WORKSPACE_CHARS);
            if let Some(process) = &mut u.process {
                process.name = bounded_text(&process.name, MAX_PROCESS_NAME_CHARS);
            }
            if let ProviderKind::Custom(name) = &u.provider {
                u.provider = parse_provider_name(name);
            }
            &mut u.session_id
        }
        IngestEvent::UsageDelta(d) => {
            check_cost(d.delta.cost_usd)?;
            d.model = non_empty(d.model.take(), MAX_MODEL_CHARS);
            &mut d.session_id
        }
        IngestEvent::SessionEnded(e) => &mut e.session_id,
        _ => return Err("unsupported event type".to_owned()),
    };
    check_session_id(session_id)?;
    *session_id = session_id.trim().to_owned();
    Ok(event)
}

/// Serde messages can quote offending values (`unknown variant \`...\``); keep only the category so a
/// rejected payload is never echoed back.
fn serde_reason(e: &serde_json::Error) -> String {
    let msg = e.to_string();
    if msg.starts_with("missing field") || msg.starts_with("invalid measured speed") {
        msg
    } else {
        "field has the wrong type or an unknown value".to_owned()
    }
}

fn check_session_id(id: &str) -> Result<(), String> {
    let id = id.trim();
    if id.is_empty() {
        return Err("`session_id` must not be empty".to_owned());
    }
    if id.chars().count() > MAX_SESSION_ID_CHARS {
        return Err(format!(
            "`session_id` is longer than {MAX_SESSION_ID_CHARS} characters"
        ));
    }
    if id.chars().any(char::is_control) {
        return Err("`session_id` must not contain control characters".to_owned());
    }
    Ok(())
}

/// Parses a flat `state` value, accepting the native names and common aliases.
pub fn parse_state(raw: &str) -> Option<ActivityState> {
    let key = raw.trim().to_ascii_lowercase().replace(['-', ' '], "_");
    Some(match key.as_str() {
        "working" | "busy" | "running" | "generating" | "streaming" | "active" | "tool_use" => {
            ActivityState::Working
        }
        "thinking" | "reasoning" => ActivityState::Thinking,
        "waiting" | "blocked" | "needs_input" | "awaiting_input" | "permission" => {
            ActivityState::Waiting
        }
        "idle" => ActivityState::Idle,
        "done" | "finished" | "completed" | "complete" | "stopped" | "ended" => ActivityState::Done,
        "error" | "failed" | "failure" | "crashed" => ActivityState::Error,
        _ => return None,
    })
}

fn parse_provider_value(value: Option<Value>) -> Result<ProviderKind, String> {
    match value {
        None | Some(Value::Null) => Ok(ProviderKind::GenericLlm),
        Some(Value::String(name)) => Ok(parse_provider_name(&name)),
        Some(other) => serde_json::from_value::<ProviderKind>(other)
            .map(|p| match p {
                ProviderKind::Custom(name) => parse_provider_name(&name),
                known => known,
            })
            .map_err(|_| "`provider` must be a string".to_owned()),
    }
}

fn non_empty(value: Option<String>, max_chars: usize) -> Option<String> {
    value
        .map(|v| bounded_text(&v, max_chars))
        .filter(|v| !v.is_empty())
}

fn bounded_text(value: &str, max_chars: usize) -> String {
    value.trim().chars().take(max_chars).collect()
}

fn check_cost(cost: Option<f64>) -> Result<(), String> {
    if cost.is_some_and(|value| !value.is_finite() || value < 0.0) {
        return Err("`cost_usd` must be a finite, non-negative number".to_owned());
    }
    Ok(())
}

/// Converts a flat event into a [`SessionUpsert`] (plus a [`UsageDelta`] in delta mode).
pub fn flat_to_events(flat: FlatEvent, now: DateTime<Utc>) -> Result<Vec<IngestEvent>, String> {
    check_session_id(&flat.session_id)?;
    let session_id = flat.session_id.trim().to_owned();
    let provider = parse_provider_value(flat.provider)?;
    let state = match flat.state.as_deref() {
        None => None,
        Some(raw) => Some(parse_state(raw).ok_or_else(|| {
            "`state` must be working, thinking, waiting, idle, done or error".to_owned()
        })?),
    };
    check_cost(flat.cost_usd)?;
    let has_usage = flat.input_tokens.is_some()
        || flat.output_tokens.is_some()
        || flat.cache_read_tokens.is_some()
        || flat.cache_write_tokens.is_some()
        || flat.reasoning_tokens.is_some()
        || flat.cost_usd.is_some();
    let usage = has_usage.then(|| TokenUsage {
        input_tokens: flat.input_tokens.unwrap_or(0),
        output_tokens: flat.output_tokens.unwrap_or(0),
        cache_read_tokens: flat.cache_read_tokens.unwrap_or(0),
        cache_write_tokens: flat.cache_write_tokens.unwrap_or(0),
        reasoning_tokens: flat.reasoning_tokens.unwrap_or(0),
        cost_usd: flat.cost_usd,
    });
    let mode = flat.usage_mode.unwrap_or_default();

    let speed = match (flat.output_tps, flat.duration_ms) {
        (Some(tps), _) => Some(
            SpeedMeasurement::measured(tps, flat.sample_window_ms)
                .map_err(|_| "`output_tps` must be a finite, non-negative number".to_owned())?,
        ),
        (None, Some(duration_ms)) if mode == UsageMode::Delta => {
            let speed = crate::otlp::speed_from(flat.output_tokens.unwrap_or(0), duration_ms);
            speed.is_measured().then_some(speed)
        }
        _ => None,
    };

    let model = non_empty(flat.model, MAX_MODEL_CHARS);
    let observed_at = flat.observed_at.unwrap_or(now);
    let mut upsert = SessionUpsert::new(
        SourceKind::LocalEventPush,
        session_id.clone(),
        provider,
        observed_at,
    );
    upsert.label = flat.label;
    upsert.model = model.clone();
    upsert.state = state;
    upsert.workspace = non_empty(flat.workspace, MAX_WORKSPACE_CHARS);
    upsert.remote_endpoint = flat.remote_endpoint;
    upsert.started_at = flat.started_at;
    if flat.pid.is_some() || flat.process_name.is_some() {
        upsert.process = Some(ProcessInfo {
            pid: flat.pid,
            name: non_empty(flat.process_name, MAX_PROCESS_NAME_CHARS).unwrap_or_default(),
            exe_path: None,
            host_env: Default::default(),
        });
    }

    let mut events = Vec::with_capacity(2);
    match mode {
        UsageMode::Cumulative => {
            upsert.usage = usage;
            upsert.speed = speed;
            events.push(IngestEvent::SessionUpsert(upsert));
        }
        UsageMode::Delta => {
            events.push(IngestEvent::SessionUpsert(upsert));
            if usage.is_some() || speed.is_some() {
                events.push(IngestEvent::UsageDelta(UsageDelta {
                    source: SourceKind::LocalEventPush,
                    session_id,
                    delta: usage.unwrap_or_default(),
                    model,
                    speed,
                    observed_at,
                }));
            }
        }
    }
    Ok(events)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn now() -> DateTime<Utc> {
        DateTime::<Utc>::UNIX_EPOCH
    }

    #[test]
    fn native_event_is_restamped_as_local_push() {
        let out = normalize_events_payload(
            json!({"type": "session_upsert", "source": "log_parser", "session_id": "a", "provider": "codex"}),
            now(),
        )
        .unwrap();
        assert_eq!(out.accepted, 1);
        let IngestEvent::SessionUpsert(u) = &out.events[0] else {
            panic!("expected upsert")
        };
        assert_eq!(u.source, SourceKind::LocalEventPush);
        assert_eq!(u.observed_at, now());
    }

    #[test]
    fn native_and_flat_events_share_string_bounds() {
        let long = "界".repeat(520);
        let provider = json!({"custom": long});
        let native = json!({"type": "session_upsert", "session_id": " a ", "model": long,
            "workspace": long, "provider": provider, "process": {"name": long}});
        let flat = json!({"session_id": " a ", "model": long, "workspace": long,
            "provider": provider, "process_name": long});
        let events = normalize_item(native, now()).unwrap();
        assert_eq!(events, normalize_item(flat, now()).unwrap());
        let IngestEvent::SessionUpsert(u) = &events[0] else {
            panic!("expected upsert")
        };
        assert_eq!(u.model.as_ref().unwrap().chars().count(), 128);
        assert_eq!(u.workspace.as_ref().unwrap().chars().count(), 512);
        assert_eq!(u.process.as_ref().unwrap().name.chars().count(), 128);
        assert_eq!(u.provider, ProviderKind::Custom("界".repeat(48)));

        let events = normalize_item(
            json!({"type": "usage_delta", "session_id": "a",
            "delta": {}, "model": long}),
            now(),
        )
        .unwrap();
        let IngestEvent::UsageDelta(d) = &events[0] else {
            panic!("expected delta")
        };
        assert_eq!(d.model, u.model);
    }

    #[test]
    fn costs_must_be_finite_and_non_negative_in_both_native_usage_shapes() {
        for cost in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY, -0.1] {
            assert!(check_cost(Some(cost)).is_err());
        }
        for cost in [-0.1, 0.0, 1.5] {
            let usage = json!({"cost_usd": cost});
            for event in [
                json!({"type": "usage_delta", "session_id": "a", "delta": usage}),
                json!({"type": "session_upsert", "session_id": "a", "provider": "codex", "usage": usage}),
            ] {
                assert_eq!(normalize_item(event, now()).is_ok(), cost >= 0.0);
            }
        }
    }

    #[test]
    fn batch_shapes_and_rejections() {
        let out = normalize_events_payload(
            json!({"events": [
                {"session_id": "a", "state": "running"},
                {"type": "collector_heartbeat", "name": "x"},
                {"session_id": "", "state": "idle"},
                {"session_id": "b", "state": "dancing"},
                7
            ]}),
            now(),
        )
        .unwrap();
        assert_eq!(out.accepted, 1);
        assert_eq!(
            out.rejected.iter().map(|r| r.0).collect::<Vec<_>>(),
            vec![1, 2, 3, 4]
        );
        let arr =
            normalize_events_payload(json!([{"session_id": "a"}, {"session_id": "b"}]), now())
                .unwrap();
        assert_eq!(arr.accepted, 2);
    }

    #[test]
    fn flat_delta_computes_honest_speed() {
        let events = normalize_item(
            json!({"session_id": "s", "usage_mode": "delta", "output_tokens": 100, "duration_ms": 2000}),
            now(),
        )
        .unwrap();
        let IngestEvent::UsageDelta(d) = &events[1] else {
            panic!("expected delta")
        };
        assert_eq!(d.speed.unwrap().output_tps(), Some(50.0));

        let events = normalize_item(
            json!({"session_id": "s", "usage_mode": "delta", "output_tokens": 0, "duration_ms": 2000}),
            now(),
        )
        .unwrap();
        let IngestEvent::UsageDelta(d) = &events[1] else {
            panic!("expected delta")
        };
        assert_eq!(d.speed, None, "no output → no measured speed");

        assert!(normalize_item(json!({"session_id": "s", "output_tps": -3.0}), now()).is_err());
    }

    #[test]
    fn rejection_reasons_do_not_echo_values() {
        let err = normalize_item(
            json!({"type": "session_upsert", "session_id": "a", "provider": {"weird": "SECRET-VALUE"}}),
            now(),
        )
        .unwrap_err();
        assert!(!err.contains("SECRET-VALUE"), "{err}");
    }
}
