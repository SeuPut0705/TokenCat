use std::path::{Path, PathBuf};

use chrono::{DateTime, Utc};
use serde_json::Value;
use tokencat_core::{
    ActivityState, AgentParser, FileParser, IngestEvent, ParseError, ParserEnv, ProviderKind,
    TokenUsage,
};

use crate::common::{counts, field_id, is_jsonl, json, roots, timestamp, upsert};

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
        roots(env, "CODEX_HOME", &[".codex"], "sessions")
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
    // Codex includes cached input in input_tokens and reasoning in output_tokens.
    usage.input_tokens = usage.input_tokens.saturating_sub(usage.cache_read_tokens);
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
            self.created_at = timestamp(&payload["timestamp"]);
        }
        let Some(session) = &self.session else {
            return Ok(vec![]);
        };
        if matches!(kind, Some("turn_context" | "session_meta"))
            && let Some(model) = field_id(payload, "model")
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
                if let Some(total) = total {
                    // Some forks carry parent totals forward, others start a new counter.
                    if total.total_tokens() < self.inherited_usage.total_tokens() {
                        self.inherited_usage = TokenUsage::default();
                    }
                    self.usage
                        .merge_cumulative(&total.saturating_delta(&self.inherited_usage));
                } else if let Some(delta) = usage(&payload["info"]["last_token_usage"]) {
                    self.usage.accumulate(&delta);
                } else {
                    return Ok(vec![]);
                }
                snapshot = Some(self.usage);
                None
            }
            _ => return Ok(vec![]),
        };
        let mut event = upsert(ProviderKind::Codex, session, at, state);
        event.model = self.model.clone();
        event.usage = snapshot;
        Ok(vec![IngestEvent::SessionUpsert(event)])
    }
}
