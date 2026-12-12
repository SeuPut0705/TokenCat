use chrono::{DateTime, Utc};
use std::path::{Path, PathBuf};
use tokencat_core::{
    ActivityState, AgentParser, FileParser, IngestEvent, ParseError, ParserEnv, ProviderKind,
    SpeedMeasurement, pricing,
};

use crate::common::{
    UsageBook, cost, counts, field_id, is_jsonl, json, managed_roots, roots, timestamp, upsert,
};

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
        let mut dirs = roots(
            env,
            "PI_CODING_AGENT_DIR",
            &[".omp/agent", ".pi/agent"],
            "sessions",
        );
        dirs.extend(managed_roots(
            env,
            &["omp", "pi"],
            &[
                "agent/sessions",
                "sessions",
                ".omp/agent/sessions",
                ".pi/agent/sessions",
            ],
        ));
        dirs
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
        let mut speed = None;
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
                    delta.cost_usd = cost(&usage["cost"]["total"]).or(delta.cost_usd);
                    delta.cost_usd =
                        pricing::effective_cost(&ProviderKind::Omp, self.model.as_deref(), &delta);
                    // Only an assistant response's own streaming telemetry can
                    // measure generation. Never time log writes or an entire turn.
                    if let (Some(ms), Some(ttft)) = (msg["duration"].as_u64(), msg["ttft"].as_u64())
                        && ms > ttft
                        && ttft > 0
                        && delta.output_tokens > 0
                    {
                        let window = ms - ttft;
                        speed = SpeedMeasurement::measured(
                            delta.output_tokens as f64 * 1000.0 / window as f64,
                            Some(window),
                        )
                        .ok();
                    }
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
        event.speed = speed;
        Ok(vec![IngestEvent::SessionUpsert(event)])
    }
}
