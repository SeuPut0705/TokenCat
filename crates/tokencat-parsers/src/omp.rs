use chrono::{DateTime, Utc};
use std::path::{Path, PathBuf};
use tokencat_core::{
    ActivityState, AgentParser, FileParser, IngestEvent, ParseError, ParserEnv, ProviderKind,
};

use crate::common::{UsageBook, counts, field_id, is_jsonl, json, roots, timestamp, upsert};

#[derive(Default)]
pub struct OmpParser {
    usage: UsageBook,
}

impl AgentParser for OmpParser {
    fn name(&self) -> &'static str {
        "omp"
    }
    fn provider(&self) -> ProviderKind {
        ProviderKind::Omp
    }
    fn log_roots(&self, env: &ParserEnv) -> Vec<PathBuf> {
        roots(
            env,
            "PI_CODING_AGENT_DIR",
            &[".omp/agent", ".pi/agent"],
            "sessions",
        )
    }
    fn matches_path(&self, path: &Path) -> bool {
        is_jsonl(path)
    }
    fn open(&self, _: &Path, _: &ParserEnv) -> Box<dyn FileParser> {
        Box::new(OmpFile {
            session: None,
            model: None,
            usage: self.usage.clone(),
        })
    }
}

struct OmpFile {
    session: Option<String>,
    model: Option<String>,
    usage: UsageBook,
}

impl FileParser for OmpFile {
    fn feed_line(&mut self, line: &str, _: DateTime<Utc>) -> Result<Vec<IngestEvent>, ParseError> {
        use ActivityState::*;
        let row = json(line)?;
        let kind = row["type"].as_str();
        let msg = &row["message"];
        if kind == Some("session") {
            self.session = field_id(&row, "id").map(str::to_owned);
            self.model = None;
        }
        let Some(session) = &self.session else {
            return Ok(vec![]);
        };
        if kind == Some("model_change")
            && let Some(model) = field_id(&row, "modelId").or_else(|| {
                field_id(&row, "model").map(|s| s.split_once('/').map_or(s, |(_, model)| model))
            })
        {
            self.model = Some(model.to_owned());
        }
        let Some(at) = timestamp(&row["timestamp"]).or_else(|| timestamp(&msg["timestamp"])) else {
            return Ok(vec![]);
        };
        let mut snapshot = None;
        let state = match (kind, msg["role"].as_str()) {
            (Some("session"), _) => Some(Idle),
            (Some("model_change"), _) => None,
            (Some("message"), Some("user" | "toolResult")) => Some(Working),
            (Some("message"), Some("assistant")) => {
                if let Some(model) = field_id(msg, "model") {
                    self.model = Some(model.to_owned());
                }
                let usage = &msg["usage"];
                if let Some(mut delta) =
                    counts(usage, ["input", "output", "cacheRead", "cacheWrite"])
                {
                    delta.cost_usd = usage["cost"]["total"]
                        .as_f64()
                        .filter(|c| c.is_finite() && *c >= 0.0);
                    let fallback = at.to_rfc3339();
                    let id = field_id(&row, "id").unwrap_or(&fallback);
                    snapshot = Some(self.usage.record(session, id, delta));
                }
                Some(match msg["stopReason"].as_str() {
                    Some("stop" | "length" | "aborted") => Idle,
                    Some("error") => Error,
                    _ => Working,
                })
            }
            (Some("custom"), _) if row["customType"] == "session_exit" => {
                Some(if row["data"]["kind"] == "normal" {
                    Done
                } else {
                    Error
                })
            }
            _ => return Ok(vec![]),
        };
        let mut event = upsert(ProviderKind::Omp, session, at, state);
        event.model = self.model.clone();
        event.usage = snapshot;
        Ok(vec![IngestEvent::SessionUpsert(event)])
    }
}
