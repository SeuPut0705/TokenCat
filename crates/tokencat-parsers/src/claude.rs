use std::path::{Path, PathBuf};

use chrono::{DateTime, Local, Utc};
use serde_json::Value;
use tokencat_core::{
    ActivityState, AgentParser, FileParser, IngestEvent, ParseError, ParserEnv, ProviderKind,
    TokenUsage, pricing,
};

use crate::common::{
    UsageBook, cost, counts, field_id, identifier, is_jsonl, json, managed_roots, roots, timestamp,
    upsert,
};

#[derive(Default)]
pub struct ClaudeParser {
    usage: UsageBook,
}

impl AgentParser for ClaudeParser {
    fn name(&self) -> &'static str {
        "claude-code"
    }
    fn provider(&self) -> ProviderKind {
        ProviderKind::ClaudeCode
    }
    fn log_roots(&self, env: &ParserEnv) -> Vec<PathBuf> {
        let mut dirs = roots(env, "CLAUDE_CONFIG_DIR", &[".claude"], "projects");
        dirs.extend(managed_roots(env, &["claude_code"], &["projects"]));
        dirs
    }
    fn matches_path(&self, path: &Path) -> bool {
        is_jsonl(path)
    }
    fn open(&self, path: &Path, _: &ParserEnv) -> Box<dyn FileParser> {
        let stem = path
            .file_stem()
            .and_then(|s| s.to_str())
            .and_then(identifier);
        let nested = path
            .ancestors()
            .find(|p| p.file_name().is_some_and(|n| n == "subagents"));
        let subagent = stem.filter(|s| s.starts_with("agent-") || nested.is_some());
        let session = if subagent.is_some() {
            nested
                .and_then(Path::parent)
                .and_then(Path::file_name)
                .and_then(|s| s.to_str())
                .and_then(identifier)
        } else {
            stem
        };
        Box::new(ClaudeFile {
            session: session.map(str::to_owned),
            subagent: subagent.map(str::to_owned),
            usage: self.usage.clone(),
        })
    }
}

struct ClaudeFile {
    session: Option<String>,
    subagent: Option<String>,
    usage: UsageBook,
}

// Claude Code writes a run summary without a timestamp at shutdown. Use only
// source timing, and leave cross-midnight accounting to the timestamped messages.
fn cost_state(row: &Value, session: &str, book: &UsageBook) -> Option<IngestEvent> {
    let start = row["startTime"].as_i64()?;
    let end = start.checked_add(row["totalDuration"].as_i64()?)?;
    let start = DateTime::from_timestamp_millis(start)?;
    let at = DateTime::from_timestamp_millis(end)?;
    if at < start
        || start.with_timezone(&Local).date_naive() != at.with_timezone(&Local).date_naive()
    {
        return None;
    }
    let models = row["modelUsage"].as_object()?;
    let mut total = TokenUsage::default();
    for (model, data) in models {
        let mut usage = counts(
            data,
            [
                "inputTokens",
                "outputTokens",
                "cacheReadInputTokens",
                "cacheCreationInputTokens",
            ],
        )?;
        usage.reasoning_tokens = data["thinkingTokens"].as_u64().unwrap_or_default();
        usage.cost_usd = pricing::effective_cost(&ProviderKind::ClaudeCode, Some(model), &usage);
        total.accumulate(&usage);
    }
    if total.total_tokens() == 0 {
        return None;
    }
    if row["hasUnknownModelCost"] != true {
        total.cost_usd = cost(&row["totalCostUSD"]).or(total.cost_usd);
    }
    let mut event = upsert(ProviderKind::ClaudeCode, session, at, None);
    if models.len() == 1 {
        event.model = identifier(models.keys().next()?).map(str::to_owned);
    }
    event.usage = Some(book.observe_total(session, total));
    Some(IngestEvent::SessionUpsert(event))
}

impl FileParser for ClaudeFile {
    fn feed_line(&mut self, line: &str, _: DateTime<Utc>) -> Result<Vec<IngestEvent>, ParseError> {
        use ActivityState::*;
        let row = json(line)?;
        if self.subagent.is_none() && row["isSidechain"] == true {
            return Ok(vec![]);
        }
        if let Some(id) = field_id(&row, "sessionId") {
            self.session = Some(id.to_owned());
        }
        let Some(parent) = &self.session else {
            return Ok(vec![]);
        };
        let session = match &self.subagent {
            Some(child) => format!("{parent}/{child}"),
            None => parent.clone(),
        };
        let msg = &row["message"];
        let kind = row["type"].as_str();
        if kind == Some("cost-state") {
            return Ok(cost_state(&row, &session, &self.usage)
                .into_iter()
                .collect());
        }
        let Some(at) = timestamp(&row["timestamp"]) else {
            return Ok(vec![]);
        };
        let failed = row["isApiErrorMessage"] == true || msg["model"] == "<synthetic>";
        let state = match kind {
            Some("user") if row["toolEndsTurn"] == true => Idle,
            Some("user") if row["isMeta"] != true || row.get("origin").is_some() => Working,
            Some("assistant") if failed => Error,
            Some("assistant") => match msg["stop_reason"].as_str() {
                Some("end_turn" | "stop_sequence" | "max_tokens") => Idle,
                _ if msg["content"].as_array().is_some_and(|items| {
                    items.iter().all(|v| v["type"] == "thinking") && !items.is_empty()
                }) =>
                {
                    Thinking
                }
                _ => Working,
            },
            Some("system") => match row["subtype"].as_str() {
                Some("turn_duration" | "stop_hook_summary" | "turn_aborted") => Idle,
                Some("api_error") => Error,
                _ => return Ok(vec![]),
            },
            _ => return Ok(vec![]),
        };
        let mut event = upsert(ProviderKind::ClaudeCode, &session, at, Some(state));
        if kind == Some("assistant") && !failed {
            event.model = field_id(msg, "model").map(str::to_owned);
            if let Some(mut usage) = counts(
                &msg["usage"],
                [
                    "input_tokens",
                    "output_tokens",
                    "cache_read_input_tokens",
                    "cache_creation_input_tokens",
                ],
            ) {
                let raw = &msg["usage"];
                usage.reasoning_tokens = raw["output_tokens_details"]["thinking_tokens"]
                    .as_u64()
                    .unwrap_or_default();
                usage.cost_usd = usage.cost_usd.or_else(|| cost(&row["costUSD"]));
                if usage.cost_usd.is_none() {
                    usage.cost_usd =
                        pricing::effective_cost(&event.provider, event.model.as_deref(), &usage);
                    // The table uses the default 5 min cache. One-hour writes cost twice input.
                    if let Some(hour) = raw["cache_creation"]["ephemeral_1h_input_tokens"].as_u64()
                        && let Some(price) = event.model.as_deref().and_then(pricing::lookup)
                        && let Some(cost) = &mut usage.cost_usd
                    {
                        *cost += hour.min(usage.cache_write_tokens) as f64
                            * (2.0 * price.input - price.cache_write)
                            / 1_000_000.0;
                    }
                }
                let fallback = at.to_rfc3339();
                let id = field_id(msg, "id")
                    .or_else(|| field_id(&row, "requestId"))
                    .or_else(|| field_id(&row, "uuid"))
                    .unwrap_or(&fallback);
                event.usage = Some(self.usage.record(&session, id, usage));
            }
        }
        Ok(vec![IngestEvent::SessionUpsert(event)])
    }
}
