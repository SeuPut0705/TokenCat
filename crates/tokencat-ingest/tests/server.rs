//! End-to-end tests against a real server bound to `127.0.0.1:0`.

use std::io::Write;
use std::sync::Arc;
use std::time::Duration;

use reqwest::StatusCode;
use serde_json::{Value, json};
use tokencat_core::{
    ActivityState, CentralHub, Collector, CollectorContext, CollectorError, HubConfig, HubSnapshot,
    ProviderKind, SessionRecord, SourceKind,
};
use tokencat_ingest::{COLLECTOR_NAME, IngestOptions, IngestServer};
use tokio::sync::mpsc;
use tokio::task::JoinHandle;
use tokio_util::sync::CancellationToken;

struct Running {
    hub: Arc<CentralHub>,
    server: Arc<IngestServer>,
    client: reqwest::Client,
    base: String,
    shutdown: CancellationToken,
    task: JoinHandle<Result<(), CollectorError>>,
}

impl Running {
    fn url(&self, path: &str) -> String {
        format!("{}{path}", self.base)
    }

    async fn post(&self, path: &str, body: Value) -> reqwest::Response {
        self.client
            .post(self.url(path))
            .json(&body)
            .send()
            .await
            .expect("request")
    }

    async fn stop(self) {
        self.shutdown.cancel();
        let result = tokio::time::timeout(Duration::from_secs(5), self.task)
            .await
            .expect("server stops promptly")
            .expect("task joins");
        result.expect("clean shutdown");
    }
}

fn client() -> reqwest::Client {
    reqwest::Client::builder().no_proxy().build().unwrap()
}

/// Runs the server the way the daemon does: as a `Collector` whose channel is forwarded into the hub.
async fn start() -> Running {
    let hub = Arc::new(CentralHub::new(HubConfig::default()));
    let options = IngestOptions {
        heartbeat_interval: Duration::from_millis(200),
        ..IngestOptions::ephemeral()
    };
    let server = Arc::new(IngestServer::bind(hub.clone(), options).await.unwrap());
    assert_ne!(server.local_addr().port(), 0, "ephemeral port resolved");
    let (tx, mut rx) = mpsc::channel(256);
    let forward_hub = hub.clone();
    tokio::spawn(async move {
        while let Some(event) = rx.recv().await {
            forward_hub.ingest(event);
        }
    });
    let shutdown = CancellationToken::new();
    let ctx = CollectorContext {
        events: tx,
        shutdown: shutdown.clone(),
        config: Arc::new(HubConfig::default()),
    };
    let collector: Arc<dyn Collector> = server.clone();
    let task = tokio::spawn(async move { collector.run(ctx).await });
    Running {
        base: server.base_url(),
        hub,
        server,
        client: client(),
        shutdown,
        task,
    }
}

async fn wait_for(
    hub: &CentralHub,
    what: &str,
    pred: impl Fn(&HubSnapshot) -> bool,
) -> HubSnapshot {
    for _ in 0..250 {
        let snap = hub.snapshot();
        if pred(&snap) {
            return snap;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    panic!("timed out waiting for {what}: {:#?}", hub.snapshot());
}

async fn wait_session(
    hub: &CentralHub,
    id: &str,
    pred: impl Fn(&SessionRecord) -> bool,
) -> SessionRecord {
    let snap = wait_for(hub, id, |s| {
        s.sessions.iter().any(|r| r.id == id && pred(r))
    })
    .await;
    snap.sessions.into_iter().find(|r| r.id == id).unwrap()
}

fn kv(key: &str, value: Value) -> Value {
    let wrapped = match value {
        Value::String(s) => json!({ "stringValue": s }),
        Value::Bool(b) => json!({ "boolValue": b }),
        Value::Number(n) if n.is_f64() => json!({ "doubleValue": n }),
        Value::Number(n) => json!({ "intValue": n.to_string() }),
        other => other,
    };
    json!({ "key": key, "value": wrapped })
}

fn logs(service: &str, records: Vec<Value>) -> Value {
    json!({"resourceLogs": [{
        "resource": {"attributes": [kv("service.name", json!(service))]},
        "scopeLogs": [{"scope": {"name": "test"}, "logRecords": records}]
    }]})
}

// ---------------------------------------------------------------------------------------------------------

#[tokio::test(flavor = "multi_thread")]
async fn health_reports_status_and_bind_addr() {
    let rt = start().await;
    let resp = rt.client.get(rt.url("/v1/health")).send().await.unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let body: Value = resp.json().await.unwrap();
    assert_eq!(body["ok"], true);
    assert_eq!(body["version"], tokencat_core::APP_VERSION);
    assert_eq!(body["active_sessions"], 0);
    assert_eq!(body["bind_addr"], rt.server.local_addr().to_string());
    rt.stop().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn collector_heartbeat_reaches_the_hub() {
    let rt = start().await;
    let snap = wait_for(&rt.hub, "heartbeat", |s| {
        s.collectors
            .iter()
            .any(|c| c.name == COLLECTOR_NAME && c.healthy)
    })
    .await;
    let health = snap
        .collectors
        .iter()
        .find(|c| c.name == COLLECTOR_NAME)
        .unwrap();
    assert!(
        health
            .detail
            .as_deref()
            .unwrap()
            .contains(&rt.server.local_addr().to_string())
    );
    rt.stop().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn events_native_single_is_restamped_as_local_push() {
    let rt = start().await;
    let resp = rt
        .post(
            "/v1/events",
            json!({
                "type": "session_upsert",
                "source": "log_parser",
                "session_id": "native-1",
                "provider": "codex",
                "label": "my project",
                "state": "working",
                "usage": {"input_tokens": 10, "output_tokens": 5}
            }),
        )
        .await;
    assert_eq!(resp.status(), StatusCode::OK);
    let body: Value = resp.json().await.unwrap();
    assert_eq!(body["accepted"], 1);
    let rec = wait_session(&rt.hub, "native-1", |_| true).await;
    assert_eq!(rec.provider, ProviderKind::Codex);
    assert_eq!(rec.label, "my project");
    assert_eq!(rec.state, ActivityState::Working);
    assert_eq!(rec.usage.unwrap().output_tokens, 5);
    assert!(rec.sources.contains(&SourceKind::LocalEventPush));
    assert!(
        !rec.sources.contains(&SourceKind::LogParser),
        "pushes cannot claim a higher source"
    );
    rt.stop().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn events_batch_object_and_array() {
    let rt = start().await;
    let resp = rt
        .post(
            "/v1/events",
            json!({"events": [
                {"type": "session_upsert", "session_id": "b1", "provider": "omp"},
                {"type": "usage_delta", "session_id": "b1", "delta": {"output_tokens": 7}},
                {"type": "collector_heartbeat", "name": "spoof", "enabled": true, "healthy": true}
            ]}),
        )
        .await;
    assert_eq!(resp.status(), StatusCode::OK);
    let body: Value = resp.json().await.unwrap();
    assert_eq!(body["accepted"], 2);
    assert_eq!(body["rejected"][0]["index"], 2);
    let rec = wait_session(&rt.hub, "b1", |r| r.usage.is_some()).await;
    assert_eq!(rec.usage.unwrap().output_tokens, 7);

    let resp = rt
        .post(
            "/v1/events",
            json!([
                {"session_id": "a1", "state": "thinking"},
                {"session_id": "a2", "state": "waiting"}
            ]),
        )
        .await;
    assert_eq!(resp.status(), StatusCode::OK);
    wait_session(&rt.hub, "a1", |r| r.state == ActivityState::Thinking).await;
    wait_session(&rt.hub, "a2", |r| r.state == ActivityState::Waiting).await;
    assert!(
        !rt.hub
            .snapshot()
            .collectors
            .iter()
            .any(|c| c.name == "spoof"),
        "reserved event types are rejected"
    );
    rt.stop().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn events_friendly_flat_shape() {
    let rt = start().await;
    let resp = rt
        .post(
            "/v1/events",
            json!({
                "session_id": "flat-1",
                "label": "nightly script",
                "provider": "my-agent",
                "model": "gpt-5",
                "state": "running",
                "input_tokens": 1200,
                "output_tokens": 300,
                "output_tps": 42.5,
                "workspace": "C:/work/repo",
                "prompt": "this field is ignored"
            }),
        )
        .await;
    assert_eq!(resp.status(), StatusCode::OK);
    let rec = wait_session(&rt.hub, "flat-1", |_| true).await;
    assert_eq!(rec.provider, ProviderKind::Custom("my-agent".into()));
    assert_eq!(rec.label, "nightly script");
    assert_eq!(rec.model.as_deref(), Some("gpt-5"));
    assert_eq!(rec.state, ActivityState::Working);
    assert_eq!(rec.workspace.as_deref(), Some("C:/work/repo"));
    let usage = rec.usage.unwrap();
    assert_eq!((usage.input_tokens, usage.output_tokens), (1200, 300));
    assert_eq!(rec.speed.output_tps(), Some(42.5));
    assert!(rec.speed.is_measured());
    let snapshot_json = serde_json::to_string(&rt.hub.snapshot()).unwrap();
    assert!(!snapshot_json.contains("this field is ignored"));

    // Cumulative mode is idempotent: resending the same totals does not double count.
    rt.post(
        "/v1/events",
        json!({"session_id": "flat-1", "input_tokens": 1200, "output_tokens": 300}),
    )
    .await;
    tokio::time::sleep(Duration::from_millis(100)).await;
    assert_eq!(
        rt.hub
            .session("flat-1")
            .unwrap()
            .usage
            .unwrap()
            .output_tokens,
        300
    );

    // Done ends the session.
    rt.post(
        "/v1/events",
        json!({"session_id": "flat-1", "state": "done"}),
    )
    .await;
    wait_session(&rt.hub, "flat-1", |r| r.state == ActivityState::Done).await;

    // Everything rejected → 400 with reasons.
    let resp = rt
        .post("/v1/events", json!({"session_id": "x", "state": "dancing"}))
        .await;
    assert_eq!(resp.status(), StatusCode::BAD_REQUEST);
    let body: Value = resp.json().await.unwrap();
    assert_eq!(body["accepted"], 0);
    assert!(
        body["rejected"][0]["error"]
            .as_str()
            .unwrap()
            .contains("state")
    );
    rt.stop().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn otlp_logs_claude_api_request_with_honest_speed() {
    let rt = start().await;
    let body = logs(
        "claude-code",
        vec![json!({
            "timeUnixNano": "0",
            "attributes": [
                kv("event.name", json!("claude_code.api_request")),
                kv("session.id", json!("claude-s1")),
                kv("request_id", json!("req-1")),
                kv("model", json!("claude-sonnet-4-5")),
                kv("input_tokens", json!(100)),
                kv("output_tokens", json!(400)),
                kv("cache_read_tokens", json!(1000)),
                kv("cache_creation_tokens", json!(50)),
                kv("cost_usd", json!(0.0123)),
                kv("duration_ms", json!(4000)),
            ]
        })],
    );
    let resp = rt.post("/v1/logs", body.clone()).await;
    assert_eq!(resp.status(), StatusCode::OK);
    assert_eq!(resp.json::<Value>().await.unwrap(), json!({}));
    let rec = wait_session(&rt.hub, "claude-s1", |r| r.usage.is_some()).await;
    assert_eq!(rec.provider, ProviderKind::ClaudeCode);
    assert_eq!(rec.model.as_deref(), Some("claude-sonnet-4-5"));
    let u = rec.usage.unwrap();
    assert_eq!(
        (
            u.input_tokens,
            u.output_tokens,
            u.cache_read_tokens,
            u.cache_write_tokens
        ),
        (100, 400, 1000, 50)
    );
    assert_eq!(rec.speed.output_tps(), Some(100.0), "400 tokens / 4 s");
    assert!(rec.sources.contains(&SourceKind::Otlp));

    // The same request re-exported is counted once.
    rt.post("/v1/logs", body).await;
    tokio::time::sleep(Duration::from_millis(100)).await;
    assert_eq!(
        rt.hub
            .session("claude-s1")
            .unwrap()
            .usage
            .unwrap()
            .output_tokens,
        400
    );
    rt.stop().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn otlp_speed_is_unmeasured_without_duration_or_output() {
    let rt = start().await;
    let body = logs(
        "my-service",
        vec![
            json!({"attributes": [
                kv("gen_ai.conversation.id", json!("no-duration")),
                kv("gen_ai.usage.output_tokens", json!(50)),
            ]}),
            json!({"attributes": [
                kv("gen_ai.conversation.id", json!("zero-duration")),
                kv("gen_ai.usage.output_tokens", json!(50)),
                kv("gen_ai.client.operation.duration", json!(0.0)),
            ]}),
            json!({"attributes": [
                kv("gen_ai.conversation.id", json!("no-output")),
                kv("gen_ai.usage.input_tokens", json!(50)),
                kv("gen_ai.usage.output_tokens", json!(0)),
                kv("gen_ai.client.operation.duration", json!(2.5)),
            ]}),
            json!({"attributes": [
                kv("gen_ai.conversation.id", json!("measured")),
                kv("gen_ai.usage.output_tokens", json!(50)),
                kv("gen_ai.client.operation.duration", json!(2.5)),
            ]}),
        ],
    );
    assert_eq!(rt.post("/v1/logs", body).await.status(), StatusCode::OK);
    let measured = wait_session(&rt.hub, "measured", |_| true).await;
    assert_eq!(measured.speed.output_tps(), Some(20.0));
    assert_eq!(measured.speed.sample_window_ms(), Some(2500));
    for id in ["no-duration", "zero-duration", "no-output"] {
        let rec = wait_session(&rt.hub, id, |_| true).await;
        assert!(!rec.speed.is_measured(), "{id}");
        assert_eq!(rec.speed.output_tps(), None, "{id}");
    }
    assert!(
        rt.hub
            .snapshot()
            .sessions
            .iter()
            .all(|s| s.provider == ProviderKind::Custom("my-service".into()))
    );
    rt.stop().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn otlp_traces_genai_span() {
    let rt = start().await;
    // A recent span: replayed history would count toward its own day but stay off the live list.
    let start_ns: i64 = (chrono::Utc::now() - chrono::Duration::seconds(5))
        .timestamp_nanos_opt()
        .unwrap();
    let body = json!({"resourceSpans": [{
        "resource": {"attributes": [kv("service.name", json!("opencode"))]},
        "scopeSpans": [{"spans": [
            {
                "name": "chat gpt-5",
                "startTimeUnixNano": start_ns.to_string(),
                "endTimeUnixNano": (start_ns + 2_000_000_000).to_string(),
                "attributes": [
                    kv("gen_ai.operation.name", json!("chat")),
                    kv("gen_ai.system", json!("openai")),
                    kv("gen_ai.request.model", json!("gpt-5")),
                    kv("gen_ai.response.model", json!("gpt-5-2025")),
                    kv("gen_ai.conversation.id", json!("trace-s1")),
                    kv("gen_ai.usage.input_tokens", json!(1000)),
                    kv("gen_ai.usage.cache_read.input_tokens", json!(800)),
                    kv("gen_ai.usage.output_tokens", json!(300)),
                ],
                "status": {"code": 1}
            },
            {
                "name": "invoke_agent build",
                "startTimeUnixNano": start_ns.to_string(),
                "endTimeUnixNano": (start_ns + 3_000_000_000_i64).to_string(),
                "attributes": [
                    kv("gen_ai.operation.name", json!("invoke_agent")),
                    kv("gen_ai.conversation.id", json!("trace-s1")),
                    kv("gen_ai.usage.input_tokens", json!(1000)),
                    kv("gen_ai.usage.output_tokens", json!(300)),
                ]
            }
        ]}]
    }]});
    let resp = rt.post("/v1/traces", body).await;
    assert_eq!(resp.status(), StatusCode::OK);
    assert_eq!(resp.json::<Value>().await.unwrap(), json!({}));
    let rec = wait_session(&rt.hub, "trace-s1", |r| r.usage.is_some()).await;
    assert_eq!(rec.provider, ProviderKind::OpenCode);
    assert_eq!(
        rec.model.as_deref(),
        Some("gpt-5-2025"),
        "response model wins"
    );
    let u = rec.usage.unwrap();
    assert_eq!(
        (u.input_tokens, u.cache_read_tokens, u.output_tokens),
        (200, 800, 300),
        "cached input split out; agent span not double counted"
    );
    assert_eq!(rec.speed.output_tps(), Some(150.0), "300 tokens / 2 s span");
    rt.stop().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn otlp_metrics_genai_and_claude() {
    let rt = start().await;
    let metrics = |input: i64, output: i64, seconds: f64, temporality: i64| {
        json!({"resourceMetrics": [{
            "resource": {"attributes": [
                kv("service.name", json!("lab-agent")),
                kv("session.id", json!("metric-s1")),
            ]},
            "scopeMetrics": [{"metrics": [
                {
                    "name": "gen_ai.client.token.usage",
                    "unit": "{token}",
                    "histogram": {"aggregationTemporality": temporality, "dataPoints": [
                        {"startTimeUnixNano": "1", "count": "1", "sum": input,
                         "attributes": [kv("gen_ai.token.type", json!("input")), kv("gen_ai.request.model", json!("llama3"))]},
                        {"startTimeUnixNano": "1", "count": "1", "sum": output,
                         "attributes": [kv("gen_ai.token.type", json!("output")), kv("gen_ai.request.model", json!("llama3"))]}
                    ]}
                },
                {
                    "name": "gen_ai.client.operation.duration",
                    "unit": "s",
                    "histogram": {"aggregationTemporality": temporality, "dataPoints": [
                        {"startTimeUnixNano": "1", "count": "1", "sum": seconds,
                         "attributes": [kv("gen_ai.request.model", json!("llama3"))]}
                    ]}
                }
            ]}]
        }]})
    };
    // Cumulative temporality: the second export repeats totals and must only add the increase.
    assert_eq!(
        rt.post("/v1/metrics", metrics(100, 200, 4.0, 2))
            .await
            .status(),
        StatusCode::OK
    );
    let rec = wait_session(&rt.hub, "metric-s1", |r| r.usage.is_some()).await;
    assert_eq!(rec.usage.unwrap().output_tokens, 200);
    assert_eq!(rec.speed.output_tps(), Some(50.0));
    rt.post("/v1/metrics", metrics(100, 200, 4.0, 2)).await;
    rt.post("/v1/metrics", metrics(150, 260, 5.0, 2)).await;
    let rec = wait_session(&rt.hub, "metric-s1", |r| {
        r.usage.is_some_and(|u| u.input_tokens == 150)
    })
    .await;
    let u = rec.usage.unwrap();
    assert_eq!((u.input_tokens, u.output_tokens), (150, 260));
    assert_eq!(
        rec.speed.output_tps(),
        Some(60.0),
        "60 new tokens over 1 new second"
    );

    // Claude Code delta counters with session ids.
    let claude = json!({"resourceMetrics": [{
        "resource": {"attributes": [kv("service.name", json!("claude-code"))]},
        "scopeMetrics": [{"metrics": [
            {"name": "claude_code.token.usage", "unit": "tokens", "sum": {"aggregationTemporality": 1, "isMonotonic": true, "dataPoints": [
                {"asDouble": 10.0, "attributes": [kv("type", json!("input")), kv("session.id", json!("cm-1")), kv("model", json!("claude-opus-4"))]},
                {"asDouble": 90.0, "attributes": [kv("type", json!("output")), kv("session.id", json!("cm-1")), kv("model", json!("claude-opus-4"))]},
                {"asDouble": 500.0, "attributes": [kv("type", json!("cacheRead")), kv("session.id", json!("cm-1")), kv("model", json!("claude-opus-4"))]}
            ]}},
            {"name": "claude_code.cost.usage", "unit": "USD", "sum": {"aggregationTemporality": 1, "dataPoints": [
                {"asDouble": 0.25, "attributes": [kv("session.id", json!("cm-1")), kv("model", json!("claude-opus-4"))]}
            ]}}
        ]}]
    }]});
    rt.post("/v1/metrics", claude.clone()).await;
    rt.post("/v1/metrics", claude).await;
    let rec = wait_session(&rt.hub, "cm-1", |r| {
        r.usage.is_some_and(|u| u.output_tokens == 180)
    })
    .await;
    let u = rec.usage.unwrap();
    assert_eq!(
        (u.input_tokens, u.cache_read_tokens),
        (20, 1000),
        "delta counters add up"
    );
    assert!((u.cost_usd.unwrap() - 0.5).abs() < 1e-9);
    assert_eq!(rec.provider, ProviderKind::ClaudeCode);
    assert!(!rec.speed.is_measured(), "no duration metric → no speed");
    rt.stop().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn otlp_privacy_content_is_dropped() {
    let rt = start().await;
    const SECRET: &str = "SECRET-PROMPT-7f3a";
    let body = logs(
        "claude-code",
        vec![json!({
            "body": {"stringValue": format!("{SECRET} please refactor")},
            "attributes": [
                kv("event.name", json!("claude_code.api_request")),
                kv("session.id", json!("private-1")),
                kv("output_tokens", json!(10)),
                kv("prompt", json!(SECRET)),
                kv("gen_ai.prompt", json!(SECRET)),
                kv("gen_ai.prompt.0.content", json!(SECRET)),
                kv("gen_ai.completion.0.content", json!(SECRET)),
                kv("gen_ai.content.completion", json!(SECRET)),
                kv("gen_ai.input.messages", json!(SECRET)),
                kv("user.email", json!(SECRET)),
            ]
        })],
    );
    assert_eq!(rt.post("/v1/logs", body).await.status(), StatusCode::OK);
    let traces = json!({"resourceSpans": [{
        "resource": {"attributes": [kv("service.name", json!("x"))]},
        "scopeSpans": [{"spans": [{
            "name": "chat",
            "attributes": [
                kv("gen_ai.conversation.id", json!("private-2")),
                kv("gen_ai.usage.output_tokens", json!(5)),
                kv("gen_ai.completion", json!(SECRET)),
            ],
            "events": [{"name": "gen_ai.content.prompt", "attributes": [kv("gen_ai.prompt", json!(SECRET))]}]
        }]}]
    }]});
    assert_eq!(rt.post("/v1/traces", traces).await.status(), StatusCode::OK);
    wait_session(&rt.hub, "private-1", |r| r.usage.is_some()).await;
    wait_session(&rt.hub, "private-2", |r| r.usage.is_some()).await;
    let snapshot = rt
        .client
        .get(rt.url("/v1/snapshot"))
        .send()
        .await
        .unwrap()
        .text()
        .await
        .unwrap();
    assert!(
        !snapshot.contains(SECRET),
        "content must never reach a snapshot"
    );
    assert!(!snapshot.contains("refactor"));
    rt.stop().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn snapshot_endpoint_serves_live_hub() {
    let rt = start().await;
    rt.post(
        "/v1/events",
        json!({"session_id": "snap-1", "state": "working"}),
    )
    .await;
    wait_session(&rt.hub, "snap-1", |_| true).await;
    let snap: HubSnapshot = rt
        .client
        .get(rt.url("/v1/snapshot"))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(snap.schema_version, tokencat_core::SNAPSHOT_SCHEMA_VERSION);
    assert!(snap.sessions.iter().any(|s| s.id == "snap-1"));
    assert_eq!(snap.active_session_count, 1);
    rt.stop().await;
}

async fn read_until(resp: &mut reqwest::Response, buf: &mut String, needle: &str) {
    tokio::time::timeout(Duration::from_secs(5), async {
        while !buf.contains(needle) {
            let chunk = resp
                .chunk()
                .await
                .expect("stream chunk")
                .expect("stream open");
            buf.push_str(&String::from_utf8_lossy(&chunk));
        }
    })
    .await
    .unwrap_or_else(|_| panic!("timed out waiting for {needle:?} in SSE stream: {buf}"));
}

#[tokio::test(flavor = "multi_thread")]
async fn stream_pushes_initial_and_live_snapshots_and_ends_on_shutdown() {
    let rt = start().await;
    let mut resp = rt.client.get(rt.url("/v1/stream")).send().await.unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    assert!(
        resp.headers()["content-type"]
            .to_str()
            .unwrap()
            .starts_with("text/event-stream")
    );
    let mut buf = String::new();
    read_until(&mut resp, &mut buf, "\n\n").await;
    assert!(buf.starts_with("event: snapshot\ndata: {"), "{buf}");
    let first_data = buf.lines().find_map(|l| l.strip_prefix("data: ")).unwrap();
    let first: HubSnapshot = serde_json::from_str(first_data).unwrap();
    assert_eq!(first.schema_version, tokencat_core::SNAPSHOT_SCHEMA_VERSION);

    rt.post(
        "/v1/events",
        json!({"session_id": "sse-live-1", "state": "working"}),
    )
    .await;
    read_until(&mut resp, &mut buf, "sse-live-1").await;

    // Shutdown completes even with the stream still open, and the stream ends.
    rt.stop().await;
    let ended = tokio::time::timeout(Duration::from_secs(5), async {
        while let Ok(Some(_)) = resp.chunk().await {}
    })
    .await;
    assert!(ended.is_ok(), "SSE stream closes on shutdown");
}

#[tokio::test(flavor = "multi_thread")]
async fn request_guards_limits_and_encodings() {
    let rt = start().await;

    // Body larger than 2 MiB.
    let big = format!(
        "{{\"session_id\":\"big\",\"label\":\"{}\"}}",
        "x".repeat(3 * 1024 * 1024)
    );
    let resp = rt
        .client
        .post(rt.url("/v1/events"))
        .header("content-type", "application/json")
        .body(big)
        .send()
        .await;
    if let Ok(resp) = resp {
        assert_eq!(resp.status(), StatusCode::PAYLOAD_TOO_LARGE);
    } // A reset while uploading the rest of the body is also a rejection.
    assert!(rt.hub.session("big").is_none());

    // gzip-compressed OTLP JSON is accepted.
    let body = serde_json::to_vec(&logs(
        "codex_exec",
        vec![json!({"attributes": [
            kv("event.name", json!("codex.sse_event")),
            kv("event.kind", json!("response.completed")),
            kv("conversation.id", json!("codex-gz")),
            kv("input_token_count", json!(1000)),
            kv("cached_token_count", json!(400)),
            kv("output_token_count", json!(120)),
            kv("reasoning_token_count", json!(80)),
            kv("duration_ms", json!(5)),
        ]})],
    ))
    .unwrap();
    let mut gz = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
    gz.write_all(&body).unwrap();
    let resp = rt
        .client
        .post(rt.url("/v1/logs"))
        .header("content-type", "application/json")
        .header("content-encoding", "gzip")
        .body(gz.finish().unwrap())
        .send()
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let rec = wait_session(&rt.hub, "codex-gz", |r| r.usage.is_some()).await;
    assert_eq!(rec.provider, ProviderKind::Codex);
    let u = rec.usage.unwrap();
    assert_eq!(
        (
            u.input_tokens,
            u.cache_read_tokens,
            u.output_tokens,
            u.reasoning_tokens
        ),
        (600, 400, 120, 80)
    );
    assert!(
        !rec.speed.is_measured(),
        "Codex SSE event durations are not generation time"
    );

    // Protobuf is refused with a hint, not misparsed.
    let resp = rt
        .client
        .post(rt.url("/v1/traces"))
        .header("content-type", "application/x-protobuf")
        .body(vec![0x0a, 0x00])
        .send()
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::UNSUPPORTED_MEDIA_TYPE);

    // Malformed JSON and wrong OTLP shapes are 400.
    let resp = rt
        .client
        .post(rt.url("/v1/metrics"))
        .header("content-type", "application/json")
        .body("{not json")
        .send()
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::BAD_REQUEST);
    assert_eq!(
        rt.post("/v1/logs", json!({"resourceLogs": "x"}))
            .await
            .status(),
        StatusCode::BAD_REQUEST
    );
    assert_eq!(
        rt.post("/v1/logs", json!({})).await.status(),
        StatusCode::OK
    );

    // DNS rebinding and cross-site browser requests are refused.
    let resp = rt
        .client
        .get(rt.url("/v1/snapshot"))
        .header("host", "evil.example:16493")
        .send()
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::FORBIDDEN);
    let resp = rt
        .client
        .post(rt.url("/v1/events"))
        .header("origin", "https://evil.example")
        .json(&json!({"session_id": "csrf"}))
        .send()
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::FORBIDDEN);
    let resp = rt
        .client
        .get(rt.url("/v1/health"))
        .header("origin", "http://localhost:1420")
        .send()
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    assert_eq!(
        resp.headers()["access-control-allow-origin"],
        "http://localhost:1420"
    );
    assert!(rt.hub.session("csrf").is_none());
    rt.stop().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn standalone_serve_ingests_directly_and_stops() {
    let hub = Arc::new(CentralHub::new(HubConfig::default()));
    let server = Arc::new(
        IngestServer::bind(hub.clone(), IngestOptions::ephemeral())
            .await
            .unwrap(),
    );
    let shutdown = CancellationToken::new();
    let task = tokio::spawn({
        let server = server.clone();
        let shutdown = shutdown.clone();
        async move { server.serve(shutdown).await }
    });
    let resp = client()
        .post(format!("{}/v1/events", server.base_url()))
        .json(&json!({"session_id": "standalone-1", "provider": "cline", "state": "working"}))
        .send()
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let rec = hub
        .session("standalone-1")
        .expect("ingested before the response");
    assert_eq!(rec.provider, ProviderKind::Cline);
    assert_eq!(server.events_ingested(), 1);
    shutdown.cancel();
    tokio::time::timeout(Duration::from_secs(5), task)
        .await
        .unwrap()
        .unwrap()
        .unwrap();
}
