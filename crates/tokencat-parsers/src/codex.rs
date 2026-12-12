use std::path::{Path, PathBuf};

use chrono::{DateTime, Local, Utc};
use serde_json::Value;
use tokencat_core::{
    ActivityState, AgentParser, FileParser, IngestEvent, ParseError, ParserEnv, ProviderKind,
    TokenUsage, pricing,
};

use crate::common::{counts, field_id, is_jsonl, json, managed_roots, roots, timestamp, upsert};

#[derive(Default)]
pub struct CodexParser;

impl AgentParser for CodexParser {
    fn name(&self) -> &'static str {
        "codex"
    }
    fn provider(&self) -> ProviderKind {
        ProviderKind::Codex
    }
    fn log_roots(&self, env: &ParserEnv) -> Vec<PathBuf> {
        let mut dirs = roots(env, "CODEX_HOME", &[".codex"], "sessions");
        dirs.extend(managed_roots(env, &["codex"], &["sessions"]));
        dirs
    }
    fn matches_path(&self, path: &Path) -> bool {
        is_jsonl(path)
    }
    fn open(&self, _: &Path, _: &ParserEnv) -> Box<dyn FileParser> {
        Box::new(CodexFile::default())
    }
}

#[derive(Default)]
struct CodexFile {
    session: Option<String>,
    created_at: Option<DateTime<Utc>>,
    inherited_turn: bool,
    inherited_usage: TokenUsage,
    model: Option<String>,
    usage: TokenUsage,
}

fn usage(value: &Value) -> Option<TokenUsage> {
    let mut usage = counts(
        value,
        [
            "input_tokens",
            "output_tokens",
            "cached_input_tokens",
            "cache_write_tokens",
        ],
    )?;
    // Codex includes cache reads and writes in input and reasoning in output.
    if let Some(writes) = value["cache_write_input_tokens"].as_u64() {
        usage.cache_write_tokens = writes;
    }
    usage.input_tokens = usage
        .input_tokens
        .saturating_sub(usage.cache_read_tokens)
        .saturating_sub(usage.cache_write_tokens);
    usage.reasoning_tokens = value["reasoning_output_tokens"]
        .as_u64()
        .unwrap_or_default();
    Some(usage)
}

impl FileParser for CodexFile {
    fn feed_line(&mut self, line: &str, _: DateTime<Utc>) -> Result<Vec<IngestEvent>, ParseError> {
        use ActivityState::*;
        let row = json(line)?;
        let kind = row["type"].as_str();
        let payload = &row["payload"];
        if kind == Some("session_meta") {
            // Forks may replay the parent's session_meta after their own header.
            if self.session.is_some() {
                return Ok(vec![]);
            }
            self.session = field_id(payload, "id")
                .or_else(|| field_id(payload, "session_id"))
                .map(str::to_owned);
            self.created_at =
                timestamp(&payload["timestamp"]).or_else(|| timestamp(&row["timestamp"]));
        }
        let Some(session) = &self.session else {
            return Ok(vec![]);
        };
        if matches!(
            kind,
            Some("turn_context" | "session_meta" | "token_usage_record")
        ) && let Some(model) = field_id(payload, "model")
        {
            self.model = Some(model.to_owned());
        }
        let Some(at) = timestamp(&row["timestamp"]).or_else(|| timestamp(&payload["timestamp"]))
        else {
            return Ok(vec![]);
        };
        let detail = payload["type"].as_str();
        if kind == Some("event_msg") && matches!(detail, Some("task_started" | "turn_started")) {
            // started_at can be Unix seconds, rounded down from the header's precise time.
            let started = payload["started_at"]
                .as_i64()
                .and_then(|s| DateTime::from_timestamp(s, 0))
                .or_else(|| timestamp(&payload["started_at"]))
                .unwrap_or(at);
            self.inherited_turn = self
                .created_at
                .is_some_and(|created| (created - started).num_milliseconds() > 1500);
        }
        let total = match (kind, detail) {
            (Some("event_msg"), Some("token_count")) => {
                usage(&payload["info"]["total_token_usage"])
            }
            (Some("token_usage_record"), _) => usage(&payload["thread_token_usage"]),
            _ => None,
        };
        if self.inherited_turn {
            if let Some(total) = total {
                self.inherited_usage.merge_cumulative(&total);
            }
            return Ok(vec![]);
        }
        let mut snapshot = None;
        let mut events = Vec::new();
        let state = match (kind, detail) {
            (Some("session_meta"), _) => Some(Idle),
            (Some("turn_context"), _) => None,
            (
                Some("event_msg"),
                Some("task_started" | "turn_started" | "user_message" | "agent_message"),
            ) => Some(Working),
            (Some("event_msg"), Some("agent_reasoning" | "agent_reasoning_raw_content")) => {
                Some(Thinking)
            }
            (Some("event_msg"), Some("task_complete" | "turn_complete" | "turn_aborted")) => {
                Some(Idle)
            }
            (
                Some("event_msg"),
                Some(
                    "request_user_input" | "exec_approval_request" | "apply_patch_approval_request",
                ),
            ) => Some(Waiting),
            (Some("event_msg"), Some("error")) => Some(Error),
            (Some("response_item"), Some("reasoning")) => Some(Thinking),
            (
                Some("response_item"),
                Some("function_call" | "custom_tool_call" | "agent_message"),
            ) => Some(Working),
            (Some("response_item"), Some("message")) if payload["role"] == "assistant" => {
                Some(Working)
            }
            (Some("event_msg"), Some("token_count")) | (Some("token_usage_record"), _) => {
                let last = if kind == Some("token_usage_record") {
                    usage(&payload["usage"])
                } else {
                    usage(&payload["info"]["last_token_usage"])
                };
                let mut delta = if let Some(total) = total {
                    // Some forks carry parent totals forward, others start a new counter.
                    if total.total_tokens() < self.inherited_usage.total_tokens() {
                        self.inherited_usage = TokenUsage::default();
                    }
                    let total = total.saturating_delta(&self.inherited_usage);
                    // A bounded tail can start after local midnight. Seed the hub with
                    // the unseen prefix on the old day, not as one enormous request today.
                    if self.usage.is_empty()
                        && let Some(start) = self.created_at
                        && start.with_timezone(&Local).date_naive()
                            < at.with_timezone(&Local).date_naive()
                        && let Some(last) = last
                    {
                        let mut prefix = total.saturating_delta(&last);
                        if !prefix.is_empty() {
                            let mut base = upsert(ProviderKind::Codex, session, start, None);
                            base.model = self.model.clone();
                            prefix.cost_usd = pricing::effective_cost(
                                &base.provider,
                                base.model.as_deref(),
                                &prefix,
                            );
                            self.usage = prefix;
                            base.usage = Some(prefix);
                            events.push(IngestEvent::SessionUpsert(base));
                        }
                    }
                    total.saturating_delta(&self.usage)
                } else if let Some(delta) = last {
                    delta
                } else {
                    return Ok(vec![]);
                };
                delta.cost_usd =
                    pricing::effective_cost(&ProviderKind::Codex, self.model.as_deref(), &delta);
                self.usage.accumulate(&delta);
                snapshot = Some(self.usage);
                None
            }
            _ => return Ok(vec![]),
        };
        let mut event = upsert(ProviderKind::Codex, session, at, state);
        event.model = self.model.clone();
        event.usage = snapshot;
        events.push(IngestEvent::SessionUpsert(event));
        Ok(events)
    }
}
