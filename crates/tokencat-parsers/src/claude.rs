use std::path::{Path, PathBuf};

use chrono::{DateTime, Utc};
use tokencat_core::{
    ActivityState, AgentParser, FileParser, IngestEvent, ParseError, ParserEnv, ProviderKind,
};

use crate::common::{
    UsageBook, counts, field_id, identifier, is_jsonl, json, roots, timestamp, upsert,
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
        roots(env, "CLAUDE_CONFIG_DIR", &[".claude"], "projects")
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

impl FileParser for ClaudeFile {
    fn feed_line(&mut self, line: &str, _: DateTime<Utc>) -> Result<Vec<IngestEvent>, ParseError> {
        use ActivityState::*;
        let row = json(line)?;
        let Some(at) = timestamp(&row["timestamp"]) else {
            return Ok(vec![]);
        };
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
            if let Some(usage) = counts(
                &msg["usage"],
                [
                    "input_tokens",
                    "output_tokens",
                    "cache_read_input_tokens",
                    "cache_creation_input_tokens",
                ],
            ) {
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
