use std::collections::BTreeMap;
use std::io;
use std::process::Stdio;
use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use chrono::{DateTime, Utc};
use serde::Deserialize;
use tokencat_core::{
    ActivityState, Collector, CollectorContext, CollectorError, HubConfig, IngestEvent,
    ProviderKind, SessionUpsert, SourceKind, SpeedMeasurement,
};

use crate::common::{heartbeat, identifier};

#[async_trait]
pub trait CommandRunner: Send + Sync {
    /// Run the executable directly with literal arguments and return successful stdout.
    async fn run(&self, program: &str, args: &[&str]) -> io::Result<Vec<u8>>;
}

struct CliRunner;

#[async_trait]
impl CommandRunner for CliRunner {
    async fn run(&self, program: &str, args: &[&str]) -> io::Result<Vec<u8>> {
        let mut command = tokio::process::Command::new(program);
        command
            .args(args)
            .stdin(Stdio::null())
            .stderr(Stdio::null())
            .kill_on_drop(true);
        #[cfg(windows)]
        command.creation_flags(0x08000000); // CREATE_NO_WINDOW
        let output = command.output().await?;
        if output.status.success() {
            Ok(output.stdout)
        } else {
            Err(io::Error::other("Momo CLI returned an error"))
        }
    }
}

pub struct MomoCollector {
    runner: Arc<dyn CommandRunner>,
}

impl Default for MomoCollector {
    fn default() -> Self {
        Self::with_runner(Arc::new(CliRunner))
    }
}

impl MomoCollector {
    pub fn with_runner(runner: Arc<dyn CommandRunner>) -> Self {
        Self { runner }
    }
}

#[derive(Deserialize)]
struct Listing {
    worktrees: Vec<Worktree>,
}
#[derive(Deserialize)]
struct Worktree {
    sessions: Vec<CliSession>,
}
#[derive(Deserialize)]
struct CliSession {
    session: Option<String>,
    state: Option<String>,
    #[serde(rename = "lastActivity")]
    last_activity: Option<String>,
}

type Observations = BTreeMap<String, (DateTime<Utc>, ActivityState)>;

fn observations(stdout: &[u8], previous: &Observations) -> io::Result<Observations> {
    let listing: Listing = serde_json::from_slice(stdout)
        .map_err(|_| io::Error::new(io::ErrorKind::InvalidData, "invalid Momo session list"))?;
    let mut found = Observations::new();
    for row in listing.worktrees.into_iter().flat_map(|w| w.sessions) {
        let Some(id) = row.session.as_deref().and_then(identifier) else {
            continue;
        };
        let Some(at) = row
            .last_activity
            .as_deref()
            .and_then(|at| at.parse::<DateTime<Utc>>().ok())
        else {
            continue;
        };
        let state = match row.state.as_deref() {
            Some("running" | "working" | "starting") => ActivityState::Working,
            Some("waiting" | "blocked") => ActivityState::Waiting,
            Some("idle") => ActivityState::Idle,
            Some("saved" | "stopped") if previous.contains_key(id) => ActivityState::Done,
            _ => continue,
        };
        if found.get(id).is_none_or(|(seen, _)| *seen <= at) {
            found.insert(id.to_owned(), (at, state));
        }
    }
    Ok(found)
}

#[async_trait]
impl Collector for MomoCollector {
    fn name(&self) -> &str {
        "momo"
    }
    fn source_kind(&self) -> SourceKind {
        SourceKind::MomoAdapter
    }
    fn enabled(&self, config: &HubConfig) -> bool {
        config.enable_momo
    }

    async fn run(&self, ctx: CollectorContext) -> Result<(), CollectorError> {
        if !self.enabled(&ctx.config) {
            return Err(CollectorError::Disabled);
        }
        let program = ctx
            .config
            .env_overrides
            .get("MOMO_CLI_COMMAND")
            .cloned()
            .or_else(|| std::env::var("MOMO_CLI_COMMAND").ok())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| "momo".into());
        let mut previous = Observations::new();
        let mut count = 0;
        let mut interval = tokio::time::interval(Duration::from_secs(15));
        interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
        loop {
            tokio::select! { biased;
                _ = ctx.shutdown.cancelled() => return Ok(()),
                _ = interval.tick() => {},
            }
            // The worktree list includes regular folders and bot workers. Each session
            // has a source timestamp, even on CLI versions whose 'sessions' lists render text.
            let args = [
                "worktree", "ps", "--device", "local", "--limit", "100", "--json",
            ];
            let poll = async {
                let result =
                    tokio::time::timeout(Duration::from_secs(10), self.runner.run(&program, &args))
                        .await;
                let rows = match result {
                    Ok(Ok(output)) => observations(&output, &previous),
                    Ok(Err(e)) => Err(e),
                    Err(_) => Err(io::ErrorKind::TimedOut.into()),
                };
                let (healthy, detail) = match rows {
                    Ok(current) => {
                        for (id, &(at, state)) in &current {
                            if previous.get(id) == Some(&(at, state)) {
                                continue;
                            }
                            let mut event = SessionUpsert::new(
                                self.source_kind(),
                                format!("momo:{id}"),
                                ProviderKind::Momo,
                                at,
                            );
                            event.state = Some(state);
                            event.speed = Some(SpeedMeasurement::unmeasured());
                            ctx.emit(IngestEvent::SessionUpsert(event)).await?;
                            count += 1;
                        }
                        previous = current;
                        (true, None)
                    }
                    Err(e) if e.kind() == io::ErrorKind::NotFound => {
                        (true, Some("Momo CLI unavailable"))
                    }
                    Err(_) => (false, Some("Momo session list unavailable")),
                };
                ctx.emit(heartbeat(self.name(), count, healthy, detail))
                    .await
            };
            tokio::select! { biased;
                _ = ctx.shutdown.cancelled() => return Ok(()),
                result = poll => result?,
            }
        }
    }
}
