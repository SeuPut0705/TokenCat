use std::path::{Path, PathBuf};

use chrono::{DateTime, Utc};
use serde::Deserialize;
use tokencat_core::{
    ActivityState, AgentParser, FileParser, IngestEvent, ParseError, ParserEnv, ProviderKind,
};

use crate::common::{env_path, identifier, roots, upsert};

/// Reads agy's primary transcript. ANTIGRAVITY_BRAIN_DIR can point directly
/// at a relocated brain directory, or ANTIGRAVITY_HOME can name its parent.
#[derive(Default)]
pub struct AntigravityParser;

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
        dirs
    }
    fn matches_path(&self, path: &Path) -> bool {
        conversation_id(path).is_some()
    }
    fn open(&self, path: &Path, _: &ParserEnv) -> Box<dyn FileParser> {
        Box::new(Transcript(conversation_id(path).map(str::to_owned)))
    }
}

struct Transcript(Option<String>);

#[derive(Deserialize)]
struct Step<'a> {
    created_at: Option<DateTime<Utc>>,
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
        let (Some(at), Some(id)) = (step.created_at, &self.0) else {
            return Ok(vec![]);
        };
        let state = match (step.status, step.kind) {
            (Some("ERROR" | "FAILED"), _) => Error,
            (Some("RUNNING" | "IN_PROGRESS"), _) => Working,
            (_, Some("USER_INPUT" | "GENERIC")) => Working,
            (Some("DONE"), Some("PLANNER_RESPONSE")) if step.tool_calls.is_empty() => Idle,
            (_, Some("PLANNER_RESPONSE")) => Working,
            _ => return Ok(vec![]),
        };
        Ok(vec![IngestEvent::SessionUpsert(upsert(
            ProviderKind::Antigravity,
            id,
            at,
            Some(state),
        ))])
    }
}
