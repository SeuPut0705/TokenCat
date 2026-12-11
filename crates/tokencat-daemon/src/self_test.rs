//! In-process end-to-end check of the central runtime (`tokencatd --self-test`).
//!
//! Isolated from the machine: config and v0.x settings live in a fresh temp directory, the ingest server binds
//! `127.0.0.1:0`, the OS detector, agent log watcher and Momo collector are off, and update checks use a
//! static in-process client (no network). It then drives the real HTTP endpoints and verifies the hub.

use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use async_trait::async_trait;
use chrono::Utc;
use serde_json::{Value, json};
use tokencat_core::hub::{aggregate_measured_tps, compute_cat_mood};
use tokencat_core::{
    APP_VERSION, ActivityState, CatMood, HubSnapshot, SessionRecord, SourceKind, UpdateClient,
    UpdateError, UpdateInfo,
};
use tokencat_ingest::COLLECTOR_NAME as INGEST_COLLECTOR;
use tokencat_updater::collector::COLLECTOR_NAME as UPDATER_COLLECTOR;

use crate::DaemonError;
use crate::config_store::{ConfigOrigin, load_or_init_config, save_config};
use crate::http;
use crate::runtime::{CentralRuntime, CollectorSet, ConfigSource, RuntimeOptions, UpdateSource};

/// Marker standing in for prompt / completion text; it must never reach a snapshot.
const SECRET: &str = "TOKENCAT-SELFTEST-SECRET-PROMPT-91c4";
const HTTP_TIMEOUT: Duration = Duration::from_secs(5);
const WAIT_TIMEOUT: Duration = Duration::from_secs(10);
const SELF_TEST_VERSION: &str = "99.0.0";

/// What [`run_self_test`] verified.
#[derive(Debug, Clone)]
pub struct SelfTestReport {
    /// One line per passed check, in order.
    pub checks: Vec<String>,
    /// The ephemeral ingest address the test ran against.
    pub ingest_addr: SocketAddr,
    pub elapsed: Duration,
}

/// Runs the self-test. `Err(DaemonError::SelfTest)` names the first failed check.
pub async fn run_self_test() -> Result<SelfTestReport, DaemonError> {
    let started = Instant::now();
    let dir = TempDir::new()?;
    let mut checks = Vec::new();
    let ingest_addr = run_checks(dir.path(), &mut checks).await?;
    Ok(SelfTestReport {
        checks,
        ingest_addr,
        elapsed: started.elapsed(),
    })
}

fn fail(msg: impl Into<String>) -> DaemonError {
    DaemonError::SelfTest(msg.into())
}

fn ensure(cond: bool, msg: impl FnOnce() -> String) -> Result<(), DaemonError> {
    if cond { Ok(()) } else { Err(fail(msg())) }
}

async fn run_checks(dir: &Path, checks: &mut Vec<String>) -> Result<SocketAddr, DaemonError> {
    // 1. Config: first run migrates v0.x settings non-destructively, then is persisted atomically.
    let legacy = dir.join("legacy").join("settings.json");
    let legacy_json = r#"{"autoCheckUpdates": false, "showWidget": true}"#;
    std::fs::create_dir_all(legacy.parent().unwrap_or(dir))?;
    std::fs::write(&legacy, legacy_json)?;
    let config_path = dir.join("TokenCat").join("v2-config.json");
    let loaded = load_or_init_config(&config_path, std::slice::from_ref(&legacy))?;
    ensure(
        matches!(&loaded.origin, ConfigOrigin::Migrated { from, .. } if from == &legacy)
            && !loaded.config.auto_check_updates
            && std::fs::read_to_string(&legacy)? == legacy_json,
        || format!("v0.x migration: {:?}", loaded.origin),
    )?;
    let mut config = loaded.config;
    config.bind_addr = "127.0.0.1:0".to_owned();
    save_config(&config_path, &config)?;
    checks.push("config: v0.x settings migrated (legacy file untouched), saved atomically".into());

    // 2. Runtime on the persisted config: ingest server + (config-disabled) updater only.
    let handle = CentralRuntime::start(RuntimeOptions {
        config: ConfigSource::File(config_path.clone()),
        legacy_settings_paths: Some(Vec::new()),
        collectors: CollectorSet {
            ingest: true,
            updater: true,
            ..CollectorSet::NONE
        },
        update_source: UpdateSource::Custom(Arc::new(StaticUpdateClient)),
        probe_wsl: false,
        tick_interval: Duration::from_millis(250),
        ..RuntimeOptions::default()
    })
    .await?;
    let result = drive(&handle, checks).await;
    let report = handle.shutdown().await;
    let addr = result?;
    ensure(
        report.is_clean() && report.stopped == [INGEST_COLLECTOR],
        || format!("clean shutdown: {report:?}"),
    )?;
    ensure(
        http::get(addr, "/v1/health", Duration::from_millis(500))
            .await
            .is_err(),
        || format!("ingest server still answering on {addr} after shutdown"),
    )?;
    checks.push(format!(
        "shutdown: collectors stopped, events drained, {addr} released"
    ));
    Ok(addr)
}

async fn drive(
    handle: &crate::RuntimeHandle,
    checks: &mut Vec<String>,
) -> Result<SocketAddr, DaemonError> {
    let addr = handle
        .ingest_addr()
        .ok_or_else(|| fail("ingest server not running"))?;
    ensure(
        addr.ip().is_loopback() && addr.port() != 0 && !handle.config().auto_check_updates,
        || format!("runtime config / bind: {addr}"),
    )?;
    ensure(
        handle.config_origin() == Some(&ConfigOrigin::Loaded),
        || format!("config origin {:?}", handle.config_origin()),
    )?;
    let mut updates = handle.subscribe();
    checks.push(format!(
        "runtime: started from saved config, ingest on {addr}"
    ));

    // Collectors: ingest heartbeats healthy; the updater is off because the migrated config says so.
    let snap = wait_for(handle, "ingest heartbeat", |s| {
        s.collectors
            .iter()
            .any(|c| c.name == INGEST_COLLECTOR && c.enabled && c.healthy)
    })
    .await?;
    ensure(
        snap.collectors
            .iter()
            .any(|c| c.name == UPDATER_COLLECTOR && !c.enabled),
        || {
            format!(
                "updater should be disabled by config: {:?}",
                snap.collectors
            )
        },
    )?;
    ensure(handle.collector_names() == [INGEST_COLLECTOR], || {
        format!("supervised collectors {:?}", handle.collector_names())
    })?;
    let health = http::get(addr, "/v1/health", HTTP_TIMEOUT).await?;
    let health_json: Value = serde_json::from_slice(&health.body).unwrap_or_default();
    ensure(health.status == 200 && health_json["ok"] == true, || {
        format!("/v1/health → {} {}", health.status, health.text())
    })?;
    checks.push("collectors: ingest healthy, updater disabled by config, /v1/health ok".into());

    // 3. POST /v1/events (friendly flat shape) with a measured speed and a content field to strip.
    let events = http::post_json(
        addr,
        "/v1/events",
        &json!({
            "session_id": "selftest-events",
            "label": "self-test push",
            "provider": "codex",
            "model": "gpt-5",
            "state": "running",
            "input_tokens": 1200,
            "output_tokens": 300,
            "output_tps": 42.5,
            "prompt": SECRET,
        }),
        HTTP_TIMEOUT,
    )
    .await?;
    ensure(events.status == 200, || {
        format!("/v1/events → {} {}", events.status, events.text())
    })?;

    // 4. POST /v1/logs: GenAI OTLP, one record with timing (measured) and one without (must stay unmeasured).
    let otlp = json!({"resourceLogs": [{
        "resource": {"attributes": [kv("service.name", json!("selftest-genai"))]},
        "scopeLogs": [{"scope": {"name": "tokencat-self-test"}, "logRecords": [
            {
                "body": {"stringValue": format!("{SECRET} completion text")},
                "attributes": [
                    kv("gen_ai.conversation.id", json!("selftest-otlp")),
                    kv("gen_ai.request.model", json!("gpt-5-mini")),
                    kv("gen_ai.usage.input_tokens", json!(100)),
                    kv("gen_ai.usage.output_tokens", json!(300)),
                    kv("gen_ai.client.operation.duration", json!(2.0)),
                    kv("gen_ai.prompt", json!(SECRET)),
                    kv("gen_ai.completion.0.content", json!(SECRET)),
                ]
            },
            {
                "attributes": [
                    kv("gen_ai.conversation.id", json!("selftest-unmeasured")),
                    kv("gen_ai.usage.output_tokens", json!(50)),
                ]
            }
        ]}]
    }]});
    let logs = http::post_json(addr, "/v1/logs", &otlp, HTTP_TIMEOUT).await?;
    ensure(logs.status == 200, || {
        format!("/v1/logs → {} {}", logs.status, logs.text())
    })?;

    let snap = wait_for(handle, "pushed sessions", |s| {
        ["selftest-events", "selftest-otlp", "selftest-unmeasured"]
            .iter()
            .all(|id| s.sessions.iter().any(|r| r.id == *id && r.usage.is_some()))
    })
    .await?;
    let pushed = session(&snap, "selftest-events")?;
    let usage = pushed.usage.unwrap_or_default();
    ensure(
        pushed.speed.output_tps() == Some(42.5)
            && (usage.input_tokens, usage.output_tokens) == (1200, 300)
            && pushed.sources.contains(&SourceKind::LocalEventPush)
            && pushed.state == ActivityState::Working,
        || format!("/v1/events session: {pushed:?}"),
    )?;
    checks.push("/v1/events: flat event → working session, 1500 tokens, 42.5 tok/s".into());

    let measured = session(&snap, "selftest-otlp")?;
    let unmeasured = session(&snap, "selftest-unmeasured")?;
    ensure(
        measured.speed.output_tps() == Some(150.0)
            && measured.speed.sample_window_ms() == Some(2000)
            && measured.sources.contains(&SourceKind::Otlp)
            && measured.model.as_deref() == Some("gpt-5-mini"),
        || format!("OTLP measured session: {measured:?}"),
    )?;
    checks.push("/v1/logs (GenAI OTLP): 300 output tokens / 2 s → 150.0 tok/s measured".into());

    // 5. Honest speed: no timing → no speed; aggregate = sum of measured busy sessions only.
    ensure(
        unmeasured.speed.output_tps().is_none() && !unmeasured.speed.is_measured(),
        || format!("unmeasured session got a speed: {unmeasured:?}"),
    )?;
    ensure(
        snap.sessions
            .iter()
            .all(|s| s.speed.output_tps().is_some() == s.speed.is_measured()),
        || "speed present without measurement".into(),
    )?;
    ensure(
        snap.aggregate_measured_tps == aggregate_measured_tps(&snap.sessions),
        || format!("aggregate tps {:?}", snap.aggregate_measured_tps),
    )?;
    ensure(snap.total_tokens_today >= 1950, || {
        format!("total_tokens_today {}", snap.total_tokens_today)
    })?;
    checks.push(format!(
        "honest speed: unmeasured stays None, aggregate {:?} tok/s, {} tokens today",
        snap.aggregate_measured_tps, snap.total_tokens_today
    ));

    // 6. Cat mood follows the sessions: 192.5 tok/s busy → Hyper; only the unmeasured session busy →
    //    Working; everything finished → Sleeping.
    ensure(
        snap.cat_mood == CatMood::Hyper && snap.cat_mood == compute_cat_mood(&snap.sessions),
        || format!("busy cat mood {:?}", snap.cat_mood),
    )?;
    let mut moods = vec![snap.cat_mood];
    let mut last = snap;
    for (ids, expected) in [
        (&["selftest-events", "selftest-otlp"][..], CatMood::Working),
        (&["selftest-unmeasured"][..], CatMood::Sleeping),
    ] {
        for id in ids {
            let resp = http::post_json(
                addr,
                "/v1/events",
                &json!({"session_id": id, "state": "done"}),
                HTTP_TIMEOUT,
            )
            .await?;
            ensure(resp.status == 200, || {
                format!("finishing {id} → {} {}", resp.status, resp.text())
            })?;
        }
        last = wait_for(handle, "sessions done", |s| {
            ids.iter().all(|id| {
                s.sessions
                    .iter()
                    .any(|r| r.id == *id && r.state == ActivityState::Done)
            })
        })
        .await?;
        ensure(
            last.cat_mood == expected && last.cat_mood == compute_cat_mood(&last.sessions),
            || format!("cat mood {:?}, expected {expected:?}", last.cat_mood),
        )?;
        moods.push(last.cat_mood);
    }
    ensure(last.aggregate_measured_tps.is_none(), || {
        "finished sessions still count toward the measured speed".into()
    })?;
    checks.push(format!("cat mood: {moods:?} as sessions finish"));
    let done = last;

    // 7. Privacy: prompt / completion text never reaches a snapshot (HTTP or in-process).
    let http_snapshot = http::get(addr, "/v1/snapshot", HTTP_TIMEOUT).await?;
    let in_process = serde_json::to_string(&handle.snapshot()).unwrap_or_default();
    ensure(
        http_snapshot.status == 200
            && !http_snapshot.text().contains(SECRET)
            && !http_snapshot.text().contains("completion text")
            && !in_process.contains(SECRET),
        || "content leaked into a snapshot".into(),
    )?;
    let parsed: HubSnapshot = serde_json::from_slice(&http_snapshot.body)
        .map_err(|e| fail(format!("/v1/snapshot is not a HubSnapshot: {e}")))?;
    ensure(parsed.sessions.len() == done.sessions.len(), || {
        "/v1/snapshot disagrees with the hub".into()
    })?;
    checks.push("privacy: prompt/completion content stripped from /v1/snapshot and hub".into());

    // 8. Live updates reached subscribers.
    let mut received = 0;
    while updates.try_recv().is_ok() {
        received += 1;
    }
    ensure(received > 0, || "no snapshot broadcast received".into())?;
    checks.push(format!("subscribe: {received} live snapshots broadcast"));

    // 9. Manual update check is published in the snapshot.
    let info = handle.check_update_now().await?;
    ensure(
        info.update_available
            && handle.snapshot().update.as_ref() == Some(&info)
            && info.current_version == APP_VERSION,
        || format!("update info {info:?}"),
    )?;
    checks.push(format!(
        "check_update_now: {APP_VERSION} → {SELF_TEST_VERSION} published in snapshot (offline client)"
    ));
    Ok(addr)
}

fn session<'a>(snap: &'a HubSnapshot, id: &str) -> Result<&'a SessionRecord, DaemonError> {
    snap.sessions
        .iter()
        .find(|s| s.id == id)
        .ok_or_else(|| fail(format!("session {id} missing")))
}

async fn wait_for(
    handle: &crate::RuntimeHandle,
    what: &str,
    pred: impl Fn(&HubSnapshot) -> bool,
) -> Result<HubSnapshot, DaemonError> {
    let deadline = Instant::now() + WAIT_TIMEOUT;
    loop {
        let snap = handle.snapshot();
        if pred(&snap) {
            return Ok(snap);
        }
        if Instant::now() >= deadline {
            return Err(fail(format!("timed out waiting for {what}")));
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

fn kv(key: &str, value: Value) -> Value {
    let wrapped = match value {
        Value::String(s) => json!({ "stringValue": s }),
        Value::Number(n) if n.is_f64() => json!({ "doubleValue": n }),
        Value::Number(n) => json!({ "intValue": n.to_string() }),
        other => other,
    };
    json!({ "key": key, "value": wrapped })
}

/// Offline update client: always reports [`SELF_TEST_VERSION`].
struct StaticUpdateClient;

#[async_trait]
impl UpdateClient for StaticUpdateClient {
    async fn check(&self, current_version: &str) -> Result<UpdateInfo, UpdateError> {
        Ok(UpdateInfo {
            current_version: current_version.to_owned(),
            latest_version: Some(SELF_TEST_VERSION.to_owned()),
            update_available: true,
            release_url: None,
            asset_name: None,
            download_url: None,
            sha256: None,
            release_notes: None,
            checked_at: Utc::now(),
        })
    }

    async fn download(&self, _: &UpdateInfo, _: &Path) -> Result<PathBuf, UpdateError> {
        Err(UpdateError::NoAsset)
    }
}

/// A fresh directory under the system temp dir, removed on drop.
struct TempDir(PathBuf);

impl TempDir {
    fn new() -> std::io::Result<Self> {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.subsec_nanos())
            .unwrap_or_default();
        let path = std::env::temp_dir().join(format!(
            "tokencat-selftest-{}-{nanos:09}",
            std::process::id()
        ));
        std::fs::create_dir_all(&path)?;
        Ok(Self(path))
    }

    fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[cfg(test)]
mod tests {
    #[tokio::test(flavor = "multi_thread")]
    async fn self_test_passes() {
        let report = super::run_self_test().await.unwrap();
        assert!(report.checks.len() >= 10, "{:#?}", report.checks);
    }
}
