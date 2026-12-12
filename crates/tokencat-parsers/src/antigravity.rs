use std::path::{Path, PathBuf};

use chrono::{DateTime, Utc};
use serde::Deserialize;
use tokencat_core::{
    ActivityState, AgentParser, FileParser, IngestEvent, ParseError, ParserEnv, ProviderKind,
    TokenUsage, pricing,
};

use crate::common::{UsageBook, env_path, identifier, managed_roots, roots, upsert};

/// Reads agy's primary transcript. ANTIGRAVITY_BRAIN_DIR can point directly
/// at a relocated brain directory, or ANTIGRAVITY_HOME can name its parent.
#[derive(Default)]
pub struct AntigravityParser {
    usage: UsageBook,
}

/// Standard layout: brain/<conversation-id>/.system_generated/logs/transcript.jsonl.
fn conversation_id(path: &Path) -> Option<&str> {
    if path.file_name()? != "transcript.jsonl" {
        return None;
    }
    let logs = path.parent()?;
    let system = logs.parent()?;
    if logs.file_name()? != "logs" || system.file_name()? != ".system_generated" {
        return None;
    }
    identifier(system.parent()?.file_name()?.to_str()?)
}

impl AgentParser for AntigravityParser {
    fn name(&self) -> &'static str {
        "antigravity"
    }
    fn provider(&self) -> ProviderKind {
        ProviderKind::Antigravity
    }
    fn log_roots(&self, env: &ParserEnv) -> Vec<PathBuf> {
        let mut dirs = roots(
            env,
            "ANTIGRAVITY_HOME",
            &[".gemini/antigravity-cli", ".gemini/antigravity"],
            "brain",
        );
        dirs.extend(env_path(env, "ANTIGRAVITY_BRAIN_DIR"));
        dirs.extend(managed_roots(
            env,
            &["antigravity"],
            &[".gemini/antigravity-cli/brain", ".gemini/antigravity/brain"],
        ));
        dirs
    }
    fn matches_path(&self, path: &Path) -> bool {
        conversation_id(path).is_some()
    }
    fn open(&self, path: &Path, _: &ParserEnv) -> Box<dyn FileParser> {
        Box::new(Transcript {
            session: conversation_id(path).map(str::to_owned),
            usage: self.usage.clone(),
        })
    }
}

struct Transcript {
    session: Option<String>,
    usage: UsageBook,
}

#[derive(Deserialize)]
struct Step<'a> {
    created_at: Option<DateTime<Utc>>,
    step_index: Option<u64>,
    model: Option<&'a str>,
    input_tokens: Option<u64>,
    output_tokens: Option<u64>,
    cache_read_tokens: Option<u64>,
    cache_write_tokens: Option<u64>,
    cost_usd: Option<f64>,
    #[serde(rename = "type")]
    kind: Option<&'a str>,
    status: Option<&'a str>,
    // Only the presence of a tool call matters. Serde skips arguments and content.
    #[serde(default)]
    tool_calls: Vec<serde::de::IgnoredAny>,
}

impl FileParser for Transcript {
    fn feed_line(&mut self, line: &str, _: DateTime<Utc>) -> Result<Vec<IngestEvent>, ParseError> {
        use ActivityState::*;
        let step: Step<'_> = serde_json::from_str(line)
            .map_err(|_| ParseError::Malformed("invalid transcript step".into()))?;
        let (Some(at), Some(id)) = (step.created_at, &self.session) else {
            return Ok(vec![]);
        };
        let state = match (step.status, step.kind) {
            (Some("ERROR" | "FAILED"), _) => Some(Error),
            (Some("CANCELED" | "CANCELLED"), _) => Some(Idle),
            (Some("RUNNING" | "IN_PROGRESS"), _) => Some(Working),
            (_, Some("USER_INPUT" | "GENERIC")) => Some(Working),
            (Some("DONE"), Some("PLANNER_RESPONSE")) if step.tool_calls.is_empty() => Some(Idle),
            (_, Some("PLANNER_RESPONSE")) => Some(Working),
            _ => None,
        };
        let mut event = upsert(ProviderKind::Antigravity, id, at, state);
        event.model = step.model.and_then(identifier).map(str::to_owned);
        // Planner responses and compaction checkpoints carry per-step counters.
        // Input is already uncached. agy rewrites the transcript as steps finish.
        let mut usage = TokenUsage {
            input_tokens: step.input_tokens.unwrap_or_default(),
            output_tokens: step.output_tokens.unwrap_or_default(),
            cache_read_tokens: step.cache_read_tokens.unwrap_or_default(),
            cache_write_tokens: step.cache_write_tokens.unwrap_or_default(),
            cost_usd: step.cost_usd.filter(|c| c.is_finite() && *c >= 0.0),
            ..Default::default()
        };
        if !usage.is_empty() {
            let key = step
                .step_index
                .map_or_else(|| at.to_rfc3339(), |i| i.to_string());
            usage.cost_usd =
                pricing::effective_cost(&event.provider, event.model.as_deref(), &usage);
            event.usage = Some(self.usage.record(id, &key, usage));
        } else if state.is_none() {
            return Ok(vec![]);
        }
        Ok(vec![IngestEvent::SessionUpsert(event)])
    }
}
