use std::collections::BTreeMap;
use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use chrono::{DateTime, Utc};
use tempfile::tempdir;
use tokencat_core::{
    ActivityState, AgentParser, CentralHub, Collector, CollectorContext, HubConfig, IngestEvent,
    ParserEnv, ProviderKind, SessionUpsert, SourceKind, SpeedMeasurement, TokenUsage,
};
use tokio::sync::mpsc;
use tokio_util::sync::CancellationToken;

use super::{
    antigravity::AntigravityParser, claude::ClaudeParser, codex::CodexParser, omp::OmpParser, *,
};

const CLAUDE: &str = include_str!("../fixtures/claude.jsonl");
const CODEX: &str = include_str!("../fixtures/codex.jsonl");
const OMP: &str = include_str!("../fixtures/omp.jsonl");
const AGY: &str = include_str!("../fixtures/antigravity.jsonl");
const MOMO: &[u8] = include_bytes!("../fixtures/momo.json");

fn at(seconds: u32) -> DateTime<Utc> {
    format!("2023-05-01T12:00:{seconds:02}Z").parse().unwrap()
}

fn parse(parser: &dyn AgentParser, path: &str, fixture: &str) -> Vec<SessionUpsert> {
    assert!(parser.matches_path(Path::new(path)));
    let mut file = parser.open(Path::new(path), &ParserEnv::default());
    fixture
        .lines()
        .flat_map(|line| file.feed_line(line, Utc::now()).unwrap())
        .map(|e| {
            assert!(!serde_json::to_string(&e).unwrap().contains("PRIVATE"));
            let IngestEvent::SessionUpsert(event) = e else {
                panic!("expected session upsert")
            };
            assert_eq!(event.speed, None);
            assert_eq!(event.source, SourceKind::LogParser);
            assert_eq!(event.provider, parser.provider());
            event
        })
        .collect()
}

#[test]
fn claude_counts_message_updates_once_and_isolates_subagents() {
    let parser = ClaudeParser::default();
    let events = parse(&parser, "claude-1.jsonl", CLAUDE);
    assert_eq!(events.len(), 3);
    assert_eq!(events[1].state, Some(ActivityState::Thinking));
    assert_eq!(events[2].session_id, "claude-1");
    assert_eq!(events[2].model.as_deref(), Some("claude-sonnet-4-5"));
    assert_eq!(events[2].observed_at, at(2));
    assert_eq!(events[2].state, Some(ActivityState::Idle));
    assert_eq!(
        events[2].usage.unwrap(),
        TokenUsage {
            input_tokens: 12,
            output_tokens: 8,
            cache_read_tokens: 5,
            cache_write_tokens: 3,
            ..Default::default()
        }
    );
    let replay = parse(&parser, "claude-1.jsonl", CLAUDE);
    assert_eq!(replay.last().unwrap().usage, events[2].usage);
    let sidechain = parse(
        &parser,
        "claude-1/subagents/agent-2.jsonl",
        CLAUDE.lines().nth(3).unwrap(),
    );
    assert_eq!(sidechain[0].session_id, "claude-1/agent-2");
    assert_eq!(sidechain[0].usage.unwrap().total_tokens(), 4);
}

#[test]
fn codex_session_counters_exclude_cached_input_from_uncached_input() {
    let events = parse(&CodexParser, "rollout-1.jsonl", CODEX);
    assert_eq!(events.len(), 6);
    assert_eq!(events[2].state, Some(ActivityState::Working));
    assert_eq!(events[3].session_id, "codex-1");
    assert_eq!(events[3].model.as_deref(), Some("gpt-5"));
    assert_eq!(events[3].usage, events[4].usage);
    assert_eq!(
        events[4].usage.unwrap(),
        TokenUsage {
            input_tokens: 20,
            output_tokens: 25,
            cache_read_tokens: 80,
            reasoning_tokens: 7,
            ..Default::default()
        }
    );
    assert_eq!(events[5].state, Some(ActivityState::Idle));
    assert_eq!(events[5].observed_at, at(5));
}

#[test]
fn codex_fork_keeps_child_identity_and_excludes_replayed_parent_turn() {
    let events = parse(
        &CodexParser,
        "child.jsonl",
        include_str!("../fixtures/codex-fork.jsonl"),
    );
    assert_eq!(events.len(), 3);
    assert!(events.iter().all(|e| e.session_id == "child"));
    assert_eq!(events[2].usage.unwrap().output_tokens, 5);
}

#[test]
fn omp_and_pi_accumulate_per_message_from_either_timestamp_layout() {
    let events = parse(&OmpParser::default(), "2023-05-01_pi-1.jsonl", OMP);
    let last = events.last().unwrap();
    assert_eq!(events[1].model.as_deref(), Some("claude-sonnet-4-5"));
    assert_eq!(last.session_id, "pi-1");
    assert_eq!(last.observed_at, at(5));
    assert_eq!(last.state, Some(ActivityState::Idle));
    assert_eq!(
        last.usage.unwrap(),
        TokenUsage {
            input_tokens: 14,
            output_tokens: 12,
            cache_read_tokens: 5,
            cache_write_tokens: 3,
            cost_usd: Some(0.01),
            ..Default::default()
        }
    );
}

#[test]
fn agy_reads_only_primary_transcript_and_reports_activity_without_usage() {
    let path = "brain/convo-1/.system_generated/logs/transcript.jsonl";
    let events = parse(&AntigravityParser, path, AGY);
    assert!(!AntigravityParser.matches_path(Path::new(
        "brain/convo-1/.system_generated/logs/transcript_full.jsonl"
    )));
    assert!(!AntigravityParser.matches_path(Path::new("brain/transcript.jsonl")));
    assert_eq!(events.len(), 4);
    for (index, event) in events.iter().enumerate() {
        assert_eq!(event.session_id, "convo-1");
        assert_eq!(event.observed_at, at(index as u32));
        assert!(event.usage.is_none());
        assert_eq!(
            event.state,
            Some(if index == 3 {
                ActivityState::Idle
            } else {
                ActivityState::Working
            })
        );
    }
}

#[test]
fn log_upsert_preserves_measured_otlp_speed() {
    let hub = CentralHub::new(HubConfig::default());
    let mut otlp = SessionUpsert::new(SourceKind::Otlp, "codex-1", ProviderKind::Codex, at(0));
    let speed = SpeedMeasurement::measured(42.5, Some(2000)).unwrap();
    otlp.speed = Some(speed);
    hub.ingest(IngestEvent::SessionUpsert(otlp));
    for log in parse(&CodexParser, "rollout-1.jsonl", CODEX) {
        hub.ingest(IngestEvent::SessionUpsert(log));
    }
    let session = hub.session("codex-1").unwrap();
    assert_eq!(session.usage.unwrap().output_tokens, 25);
    assert_eq!(session.speed, speed);
}

#[test]
fn historical_replay_never_credits_todays_usage() {
    let hub = CentralHub::new(HubConfig::default());
    hub.tick(Utc::now());
    for event in parse(&ClaudeParser::default(), "history.jsonl", CLAUDE)
        .into_iter()
        .chain(parse(&CodexParser, "old.jsonl", CODEX))
        .chain(parse(&OmpParser::default(), "old.jsonl", OMP))
    {
        hub.ingest(IngestEvent::SessionUpsert(event));
    }
    let snapshot = hub.snapshot();
    assert!(snapshot.sessions.is_empty(), "history is not live activity");
    assert_eq!(snapshot.active_session_count, 0);
    assert_eq!(snapshot.total_tokens_today, 0);
    assert!(hub.session("codex-1").is_some(), "but is remembered");
}

#[test]
fn registry_discovers_default_and_configured_roots_even_before_creation() {
    let env = ParserEnv {
        home_dir: Some("home".into()),
        vars: BTreeMap::from([
            ("CLAUDE_CONFIG_DIR".into(), "~/other-claude".into()),
            ("CODEX_HOME".into(), "other-codex".into()),
            ("PI_CODING_AGENT_DIR".into(), "other-pi".into()),
            ("ANTIGRAVITY_BRAIN_DIR".into(), "other-brain".into()),
        ]),
        ..Default::default()
    };
    let parsers = default_parsers();
    let all: Vec<_> = parsers.iter().flat_map(|p| p.log_roots(&env)).collect();
    assert_eq!(parsers.len(), 4);
    for path in [
        "home/.claude/projects",
        "home/other-claude/projects",
        "home/.codex/sessions",
        "other-codex/sessions",
        "home/.omp/agent/sessions",
        "home/.pi/agent/sessions",
        "other-pi/sessions",
        "home/.gemini/antigravity-cli/brain",
        "other-brain",
    ] {
        assert!(all.contains(&PathBuf::from(path)), "missing {path}");
    }
}

fn context(config: HubConfig) -> (CollectorContext, mpsc::Receiver<IngestEvent>) {
    let (events, rx) = mpsc::channel(32);
    (
        CollectorContext {
            events,
            config: Arc::new(config),
            shutdown: CancellationToken::new(),
        },
        rx,
    )
}

async fn receive(rx: &mut mpsc::Receiver<IngestEvent>) -> IngestEvent {
    tokio::time::timeout(Duration::from_secs(5), rx.recv())
        .await
        .expect("timed out waiting for collector")
        .expect("collector ended early")
}

async fn next_session(rx: &mut mpsc::Receiver<IngestEvent>) -> SessionUpsert {
    tokio::time::timeout(Duration::from_secs(5), async {
        loop {
            if let IngestEvent::SessionUpsert(e) = rx.recv().await.expect("collector ended early") {
                return e;
            }
        }
    })
    .await
    .expect("no session before deadline")
}

struct FixtureRunner(bool);

#[async_trait]
impl CommandRunner for FixtureRunner {
    async fn run(&self, program: &str, args: &[&str]) -> io::Result<Vec<u8>> {
        assert_eq!(program, "fixture-momo");
        assert_eq!(
            args,
            [
                "worktree", "ps", "--device", "local", "--limit", "100", "--json"
            ]
        );
        if self.0 {
            Ok(MOMO.to_vec())
        } else {
            Err(io::ErrorKind::NotFound.into())
        }
    }
}

#[tokio::test]
async fn momo_uses_only_timestamped_sessions_from_cli_and_noops_when_missing() {
    for installed in [true, false] {
        let cfg = HubConfig {
            env_overrides: BTreeMap::from([("MOMO_CLI_COMMAND".into(), "fixture-momo".into())]),
            ..HubConfig::default()
        };
        let (ctx, mut rx) = context(cfg);
        let shutdown = ctx.shutdown.clone();
        let collector = MomoCollector::with_runner(Arc::new(FixtureRunner(installed)));
        let worker = tokio::spawn(async move { collector.run(ctx).await });
        if installed {
            for (id, seconds, state) in [
                ("momo:15face0001", 0, ActivityState::Working),
                ("momo:15face0003", 2, ActivityState::Waiting),
            ] {
                let event = next_session(&mut rx).await;
                assert_eq!(event.source, SourceKind::MomoAdapter);
                assert_eq!(event.provider, ProviderKind::Momo);
                assert_eq!(event.session_id, id);
                assert_eq!(event.state, Some(state));
                assert_eq!(event.observed_at, at(seconds));
                assert_eq!(event.usage, None);
                assert_eq!(event.speed, None);
                assert!(!serde_json::to_string(&event).unwrap().contains("PRIVATE"));
            }
        }
        let IngestEvent::CollectorHeartbeat(health) = receive(&mut rx).await else {
            panic!("expected heartbeat")
        };
        assert!(health.healthy);
        assert_eq!(health.events_ingested, if installed { 2 } else { 0 });
        shutdown.cancel();
        worker.await.unwrap().unwrap();
    }
}

fn append(path: &Path, bytes: &[u8]) {
    fs::OpenOptions::new()
        .append(true)
        .open(path)
        .unwrap()
        .write_all(bytes)
        .unwrap();
}

#[tokio::test]
async fn watcher_discovers_late_root_commits_only_complete_lines_and_recovers_after_rotation() {
    let dir = tempdir().unwrap();
    let (ctx, mut rx) = context(HubConfig {
        env_overrides: BTreeMap::from([(
            "CLAUDE_CONFIG_DIR".into(),
            dir.path().to_str().unwrap().into(),
        )]),
        ..HubConfig::default()
    });
    let shutdown = ctx.shutdown.clone();
    let _cancel_on_panic = shutdown.clone().drop_guard();
    let watcher = FileWatcherCollector::new(
        ParserEnv::default(),
        vec![Box::new(ClaudeParser::default())],
    )
    .with_rescan_interval(Duration::from_millis(40));
    let worker = tokio::spawn(async move { watcher.run(ctx).await });
    assert!(matches!(
        receive(&mut rx).await,
        IngestEvent::CollectorHeartbeat(_)
    ));

    let project = dir.path().join("projects").join("project");
    fs::create_dir_all(&project).unwrap();
    let path = project.join("claude-1.jsonl");
    let mut lines = CLAUDE.lines();
    let user = lines.next().unwrap();
    let first = lines.next().unwrap();
    fs::write(&path, format!("{user}\n{first}")).unwrap();
    assert_eq!(next_session(&mut rx).await.observed_at, at(0));
    assert!(matches!(
        receive(&mut rx).await,
        IngestEvent::CollectorHeartbeat(_)
    ));
    append(&path, b"\r\n");
    assert_eq!(next_session(&mut rx).await.usage.unwrap().output_tokens, 2);
    append(
        &path,
        format!("bad-json\n{}\n", lines.next().unwrap()).as_bytes(),
    );
    assert_eq!(next_session(&mut rx).await.usage.unwrap().output_tokens, 8);

    // Replace with a longer file before the next poll, so length alone cannot detect rotation.
    fs::rename(&path, project.join("log.old")).unwrap();
    let new_line = first.replace("claude-1", "claude-2");
    fs::write(&path, format!("{new_line}\n{}\n", " ".repeat(2048))).unwrap();
    assert_eq!(next_session(&mut rx).await.session_id, "claude-2");

    fs::write(&path, format!("{user}\n")).unwrap();
    let after_truncate = next_session(&mut rx).await;
    assert_eq!(after_truncate.session_id, "claude-1");
    assert_eq!(after_truncate.observed_at, at(0));
    // Copy-truncate + regrow the same inode past its old length with fresh records.
    fs::write(&path, format!("{}\n{}\n", new_line, " ".repeat(300))).unwrap();
    assert_eq!(next_session(&mut rx).await.session_id, "claude-2");
    for _ in 0..2 {
        assert!(
            matches!(receive(&mut rx).await, IngestEvent::CollectorHeartbeat(_)),
            "unchanged file replayed"
        );
    }
    shutdown.cancel();
    tokio::time::timeout(Duration::from_secs(2), worker)
        .await
        .unwrap()
        .unwrap()
        .unwrap();
}

#[tokio::test]
async fn native_notifications_deliver_appends_between_rescans() {
    let dir = tempdir().unwrap();
    let path = dir.path().join(".codex/sessions/date/rollout.jsonl");
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    let mut lines = CODEX.lines();
    fs::write(&path, format!("{}\n", lines.next().unwrap())).unwrap();
    let (ctx, mut rx) = context(HubConfig::default());
    let shutdown = ctx.shutdown.clone();
    let _cancel_on_panic = shutdown.clone().drop_guard();
    let env = ParserEnv {
        home_dir: Some(dir.path().into()),
        ..Default::default()
    };
    let watcher = FileWatcherCollector::new(env, vec![Box::new(CodexParser)])
        .with_rescan_interval(Duration::from_secs(3600));
    let worker = tokio::spawn(async move { watcher.run(ctx).await });
    assert_eq!(next_session(&mut rx).await.observed_at, at(0));
    assert!(matches!(
        receive(&mut rx).await,
        IngestEvent::CollectorHeartbeat(_)
    ));
    append(&path, format!("{}\n", lines.next().unwrap()).as_bytes());
    assert_eq!(next_session(&mut rx).await.observed_at, at(1));
    shutdown.cancel();
    worker.await.unwrap().unwrap();
}

fn claude_line(session: &str, seconds: i64) -> String {
    let at = at(0) + chrono::Duration::seconds(seconds);
    format!(
        r#"{{"type":"user","timestamp":"{}","sessionId":"{session}","uuid":"u{seconds}","message":{{"content":"hi"}}}}"#,
        at.to_rfc3339()
    )
}

fn write_aged(path: &Path, contents: &str, age: Duration) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, contents).unwrap();
    let file = fs::File::options().write(true).open(path).unwrap();
    file.set_modified(std::time::SystemTime::now() - age)
        .unwrap();
}

/// Session events up to the heartbeat that ends a full scan.
async fn sessions_until_heartbeat(rx: &mut mpsc::Receiver<IngestEvent>) -> Vec<SessionUpsert> {
    let mut sessions = Vec::new();
    loop {
        match receive(rx).await {
            IngestEvent::SessionUpsert(e) => sessions.push(e),
            IngestEvent::CollectorHeartbeat(_) => return sessions,
            _ => {}
        }
    }
}

fn claude_watcher(dir: &Path, limits: ScanLimits, rescan: Duration) -> FileWatcherCollector {
    let env = ParserEnv {
        home_dir: Some(dir.into()),
        ..Default::default()
    };
    FileWatcherCollector::new(env, vec![Box::new(ClaudeParser::default())])
        .with_rescan_interval(rescan)
        .with_limits(limits)
}

#[tokio::test]
async fn watcher_reads_only_the_newest_recent_files() {
    let dir = tempdir().unwrap();
    let project = dir.path().join(".claude/projects/p");
    write_aged(
        &project.join("ancient.jsonl"),
        &format!("{}\n", claude_line("ancient", 0)),
        Duration::from_secs(48 * 3600),
    );
    for i in 0..5u64 {
        let id = format!("recent-{i}");
        write_aged(
            &project.join(format!("{id}.jsonl")),
            &format!("{}\n", claude_line(&id, i as i64)),
            Duration::from_secs(60 * (i + 1)),
        );
    }
    let (ctx, mut rx) = context(HubConfig::default());
    let shutdown = ctx.shutdown.clone();
    let _cancel_on_panic = shutdown.clone().drop_guard();
    let limits = ScanLimits {
        max_recent_files: 3,
        ..ScanLimits::default()
    };
    let watcher = claude_watcher(dir.path(), limits, Duration::from_secs(3600));
    let worker = tokio::spawn(async move { watcher.run(ctx).await });

    let ids: Vec<_> = sessions_until_heartbeat(&mut rx)
        .await
        .into_iter()
        .map(|e| e.session_id)
        .collect();
    assert_eq!(
        ids,
        ["recent-0", "recent-1", "recent-2"],
        "newest first, capped, no archive"
    );
    shutdown.cancel();
    worker.await.unwrap().unwrap();
}

#[tokio::test]
async fn watcher_reads_only_the_tail_of_a_huge_file_and_keeps_following_it() {
    let dir = tempdir().unwrap();
    let path = dir.path().join(".claude/projects/p/big.jsonl");
    // ~6 MiB of history: well past the default 4 MiB threshold.
    let mut contents = String::new();
    let mut last = 0;
    while contents.len() < 6 * 1024 * 1024 {
        contents.push_str(&claude_line("big", last));
        contents.push('\n');
        last += 1;
    }
    write_aged(&path, &contents, Duration::ZERO);
    let (ctx, mut rx) = context(HubConfig::default());
    let shutdown = ctx.shutdown.clone();
    let _cancel_on_panic = shutdown.clone().drop_guard();
    let limits = ScanLimits::default();
    let watcher = claude_watcher(dir.path(), limits, Duration::from_secs(3600));
    let worker = tokio::spawn(async move { watcher.run(ctx).await });

    let events = sessions_until_heartbeat(&mut rx).await;
    let line_len = claude_line("big", last - 1).len() as u64 + 1;
    let tail_lines = (limits.tail_bytes / line_len) as usize;
    assert!(
        (tail_lines..=tail_lines + 2).contains(&events.len()),
        "{} events for a {tail_lines}-line tail",
        events.len()
    );
    assert_eq!(events[0].observed_at, at(0), "header line first");
    let first_tail = events[1].observed_at - at(0);
    assert!(first_tail.num_seconds() > last / 2, "older history skipped");
    assert_eq!(
        events.last().unwrap().observed_at,
        at(0) + chrono::Duration::seconds(last - 1)
    );
    // Tail lines are complete records, each emitted once and in order.
    assert!(
        events[1..]
            .windows(2)
            .all(|w| w[1].observed_at - w[0].observed_at == chrono::Duration::seconds(1))
    );

    append(&path, format!("{}\n", claude_line("big", last)).as_bytes());
    assert_eq!(
        next_session(&mut rx).await.observed_at,
        at(0) + chrono::Duration::seconds(last)
    );
    shutdown.cancel();
    worker.await.unwrap().unwrap();
}

#[tokio::test]
async fn file_leaving_the_recent_set_resumes_where_it_stopped() {
    let dir = tempdir().unwrap();
    let project = dir.path().join(".claude/projects/p");
    let a = project.join("a.jsonl");
    let b = project.join("b.jsonl");
    write_aged(
        &a,
        &format!("{}\n", claude_line("a", 0)),
        Duration::from_secs(120),
    );
    write_aged(
        &b,
        &format!("{}\n", claude_line("b", 1)),
        Duration::from_secs(60),
    );
    let (ctx, mut rx) = context(HubConfig::default());
    let shutdown = ctx.shutdown.clone();
    let _cancel_on_panic = shutdown.clone().drop_guard();
    let limits = ScanLimits {
        max_recent_files: 1,
        ..ScanLimits::default()
    };
    let watcher = claude_watcher(dir.path(), limits, Duration::from_secs(3600));
    let worker = tokio::spawn(async move { watcher.run(ctx).await });

    let ids: Vec<_> = sessions_until_heartbeat(&mut rx)
        .await
        .into_iter()
        .map(|e| e.session_id)
        .collect();
    assert_eq!(ids, ["b"]);

    // `a` becomes the newest: it is read in full and `b` is parked.
    append(&a, format!("{}\n", claude_line("a", 2)).as_bytes());
    let first = next_session(&mut rx).await;
    let second = next_session(&mut rx).await;
    assert_eq!((first.session_id.as_str(), first.observed_at), ("a", at(0)));
    assert_eq!(
        (second.session_id.as_str(), second.observed_at),
        ("a", at(2))
    );

    // `b` comes back: its header line (for the session id) is fed again, then only its new line.
    append(&b, format!("{}\n", claude_line("b", 3)).as_bytes());
    let header = next_session(&mut rx).await;
    assert_eq!(
        (header.session_id.as_str(), header.observed_at),
        ("b", at(1))
    );
    let resumed = next_session(&mut rx).await;
    assert_eq!(
        (resumed.session_id.as_str(), resumed.observed_at),
        ("b", at(3))
    );
    assert!(
        tokio::time::timeout(Duration::from_millis(300), next_session(&mut rx))
            .await
            .is_err(),
        "no replay"
    );
    shutdown.cancel();
    worker.await.unwrap().unwrap();
}
