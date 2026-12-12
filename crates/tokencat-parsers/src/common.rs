use std::collections::{BTreeSet, HashMap};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use chrono::{DateTime, Utc};
use serde_json::Value;
use tokencat_core::{
    ActivityState, CollectorHealth, IngestEvent, ParseError, ParserEnv, ProviderKind,
    SessionUpsert, SourceKind, TokenUsage,
};

pub(crate) fn json(line: &str) -> Result<Value, ParseError> {
    serde_json::from_str(line.trim_start_matches('\u{feff}'))
        .map_err(|_| ParseError::Malformed("invalid JSON".into()))
}

pub(crate) fn timestamp(value: &Value) -> Option<DateTime<Utc>> {
    if let Some(text) = value.as_str() {
        return DateTime::parse_from_rfc3339(text).ok().map(|d| d.to_utc());
    }
    value.as_i64().and_then(DateTime::from_timestamp_millis)
}

// Only wire identifiers can enter session IDs, request ledgers or model fields.
pub(crate) fn identifier(value: &str) -> Option<&str> {
    (!value.is_empty()
        && value.len() <= 256
        && value
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"-_.:/@+".contains(&b)))
    .then_some(value)
}

pub(crate) fn field_id<'a>(value: &'a Value, key: &str) -> Option<&'a str> {
    value.get(key)?.as_str().and_then(identifier)
}

pub(crate) fn is_jsonl(path: &Path) -> bool {
    path.extension().is_some_and(|ext| ext == "jsonl")
}

pub(crate) fn env_path(env: &ParserEnv, key: &str) -> Option<PathBuf> {
    let value = env.var(key)?.trim();
    if value.is_empty() {
        return None;
    }
    let path = Path::new(value);
    if let Ok(tail) = path.strip_prefix("~") {
        return Some(env.home_dir.as_ref()?.join(tail));
    }
    Some(path.to_path_buf())
}

pub(crate) fn roots(env: &ParserEnv, key: &str, defaults: &[&str], suffix: &str) -> Vec<PathBuf> {
    let mut paths = Vec::new();
    for base in env_path(env, key).into_iter().chain(
        defaults
            .iter()
            .filter_map(|base| env.home_dir.as_ref().map(|home| home.join(base))),
    ) {
        let path = base.join(suffix);
        if !paths.contains(&path) {
            paths.push(path);
        }
    }
    paths
}

/// Discover only agent log directories, never walk the Momo data directory or an
/// account itself. Re-evaluated on every rescan, including for each running WSL home.
pub(crate) fn managed_roots(env: &ParserEnv, providers: &[&str], logs: &[&str]) -> Vec<PathBuf> {
    let mut bases = BTreeSet::new();
    bases.extend(env_path(env, "APPDATA"));
    bases.extend(env_path(env, "XDG_CONFIG_HOME"));
    if let Some(home) = &env.home_dir {
        bases.insert(home.join(".config"));
        bases.insert(home.join("Library/Application Support"));
    }

    let mut paths = Vec::new();
    for base in bases {
        for provider in providers {
            let Ok(accounts) = fs::read_dir(base.join("momo/accounts").join(provider)) else {
                continue;
            };
            for account in accounts.flatten() {
                if !account.file_type().is_ok_and(|t| t.is_dir()) {
                    continue;
                }
                for suffix in logs {
                    let path = account.path().join(suffix);
                    if path.symlink_metadata().is_ok_and(|m| m.is_dir()) {
                        paths.push(path);
                    }
                }
            }
        }
    }
    paths
}

pub(crate) fn upsert(
    provider: ProviderKind,
    id: &str,
    at: DateTime<Utc>,
    state: Option<ActivityState>,
) -> SessionUpsert {
    let mut event = SessionUpsert::new(SourceKind::LogParser, id, provider, at);
    event.state = state;
    event
}

pub(crate) fn counts(value: &Value, keys: [&str; 4]) -> Option<TokenUsage> {
    let values = keys.map(|key| value[key].as_u64());
    if values.iter().all(Option::is_none) {
        return None;
    }
    let [
        input_tokens,
        output_tokens,
        cache_read_tokens,
        cache_write_tokens,
    ] = values.map(Option::unwrap_or_default);
    Some(TokenUsage {
        input_tokens,
        output_tokens,
        cache_read_tokens,
        cache_write_tokens,
        cost_usd: cost(&value["cost_usd"]).or_else(|| cost(&value["costUSD"])),
        ..Default::default()
    })
}

pub(crate) fn cost(value: &Value) -> Option<f64> {
    value.as_f64().filter(|v| v.is_finite() && *v >= 0.0)
}

#[derive(Default)]
struct SessionCounts {
    messages: HashMap<String, TokenUsage>,
    total: TokenUsage,
}

/// Delta-format logs can repeat an entire response on forks, rotation, or once per
/// content block. A provider-wide ledger also survives the reopening of a file.
#[derive(Clone, Default)]
pub(crate) struct UsageBook(Arc<Mutex<HashMap<String, SessionCounts>>>);

impl UsageBook {
    pub(crate) fn record(&self, session: &str, message: &str, usage: TokenUsage) -> TokenUsage {
        let mut sessions = self.0.lock().unwrap_or_else(|e| e.into_inner());
        let counts = sessions.entry(session.to_owned()).or_default();
        let previous = counts.messages.entry(message.to_owned()).or_default();
        counts.total.accumulate(&usage.saturating_delta(previous));
        previous.merge_cumulative(&usage);
        counts.total
    }

    /// A run summary may cover messages outside a large file's tail. It can
    /// overlap the parsed messages, and a resumed run may cover only a subset.
    pub(crate) fn observe_total(&self, session: &str, usage: TokenUsage) -> TokenUsage {
        let mut sessions = self.0.lock().unwrap_or_else(|e| e.into_inner());
        let counts = sessions.entry(session.to_owned()).or_default();
        counts.total.merge_cumulative(&usage);
        counts.total
    }
}

pub(crate) fn heartbeat(
    name: &str,
    count: u64,
    healthy: bool,
    detail: Option<&str>,
) -> IngestEvent {
    IngestEvent::CollectorHeartbeat(CollectorHealth {
        name: name.into(),
        enabled: true,
        healthy,
        last_heartbeat: Some(Utc::now()),
        detail: detail.map(str::to_owned),
        events_ingested: count,
    })
}
