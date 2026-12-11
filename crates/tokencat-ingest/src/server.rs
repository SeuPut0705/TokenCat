//! The local HTTP/SSE server: hub API, `/v1/events` push and the OTLP/HTTP JSON receiver.

use std::convert::Infallible;
use std::io::Read;
use std::net::{Ipv4Addr, Ipv6Addr, SocketAddr};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use async_trait::async_trait;
use axum::Router;
use axum::body::Bytes;
use axum::extract::{DefaultBodyLimit, Request, State};
use axum::http::header::{
    ACCESS_CONTROL_ALLOW_HEADERS, ACCESS_CONTROL_ALLOW_METHODS, ACCESS_CONTROL_ALLOW_ORIGIN,
    CONTENT_ENCODING, CONTENT_TYPE, HOST, ORIGIN, VARY,
};
use axum::http::{HeaderMap, HeaderValue, Method, StatusCode};
use axum::middleware::{self, Next};
use axum::response::sse::{Event, KeepAlive, Sse};
use axum::response::{IntoResponse, Json, Response};
use axum::routing::{get, post};
use chrono::Utc;
use futures_util::Stream;
use serde_json::{Value, json};
use thiserror::Error;
use tokencat_core::{
    APP_VERSION, CentralHub, Collector, CollectorContext, CollectorError, CollectorHealth,
    DEFAULT_BIND_ADDR, HubConfig, HubSnapshot, IngestEvent, SourceKind,
};
use tokio::net::TcpListener;
use tokio::sync::{broadcast, mpsc};
use tokio_util::sync::CancellationToken;

use crate::events::normalize_events_payload;
use crate::otlp::{OtlpDecoder, OtlpSignal};

/// Default maximum request body size (after decompression).
pub const DEFAULT_BODY_LIMIT: usize = 2 * 1024 * 1024;
/// Default interval between [`IngestEvent::CollectorHeartbeat`]s.
pub const DEFAULT_HEARTBEAT_INTERVAL: Duration = Duration::from_secs(15);
/// [`CollectorHealth::name`] of the ingest server.
pub const COLLECTOR_NAME: &str = "ingest";

/// Server settings.
#[derive(Debug, Clone, PartialEq)]
pub struct IngestOptions {
    /// Loopback socket address; port `0` picks an ephemeral port (see [`IngestServer::local_addr`]).
    pub bind_addr: SocketAddr,
    /// Maximum request body size in bytes, enforced before and after gzip decompression.
    pub body_limit: usize,
    pub heartbeat_interval: Duration,
    /// When false the OTLP endpoints still answer `{}` (so exporters do not retry) but drop the data.
    pub enable_otlp: bool,
}

impl Default for IngestOptions {
    fn default() -> Self {
        Self {
            bind_addr: DEFAULT_BIND_ADDR
                .parse()
                .unwrap_or_else(|_| SocketAddr::from(([127, 0, 0, 1], 16493))),
            body_limit: DEFAULT_BODY_LIMIT,
            heartbeat_interval: DEFAULT_HEARTBEAT_INTERVAL,
            enable_otlp: true,
        }
    }
}

impl IngestOptions {
    /// Options from the hub config (`bind_addr`, `enable_otlp`).
    pub fn from_config(config: &HubConfig) -> Result<Self, IngestError> {
        let bind_addr = config
            .bind_addr
            .trim()
            .parse()
            .map_err(|_| IngestError::InvalidBindAddr(config.bind_addr.clone()))?;
        Ok(Self {
            bind_addr,
            enable_otlp: config.enable_otlp,
            ..Self::default()
        })
    }

    /// `127.0.0.1:0`: an ephemeral loopback port, for tests.
    pub fn ephemeral() -> Self {
        Self {
            bind_addr: SocketAddr::from(([127, 0, 0, 1], 0)),
            ..Self::default()
        }
    }
}

/// Errors starting or running the server.
#[derive(Debug, Error)]
pub enum IngestError {
    #[error("invalid bind address `{0}`")]
    InvalidBindAddr(String),
    #[error("refusing to bind non-loopback address {0}: TokenCat data never leaves this machine")]
    NonLoopback(SocketAddr),
    #[error("event channel closed")]
    ChannelClosed,
    #[error("i/o error: {0}")]
    Io(#[from] std::io::Error),
}

impl From<IngestError> for CollectorError {
    fn from(e: IngestError) -> Self {
        match e {
            IngestError::ChannelClosed => CollectorError::ChannelClosed,
            IngestError::Io(io) => CollectorError::Io(io),
            other => CollectorError::Other(other.to_string()),
        }
    }
}

/// Where accepted events go.
#[derive(Clone)]
enum Sink {
    /// Standalone: straight into the hub.
    Hub(Arc<CentralHub>),
    /// As a [`Collector`]: into the daemon's channel, which forwards to the hub.
    Channel(mpsc::Sender<IngestEvent>),
}

impl Sink {
    async fn emit(&self, event: IngestEvent) -> Result<(), IngestError> {
        match self {
            Sink::Hub(hub) => {
                hub.ingest(event);
                Ok(())
            }
            Sink::Channel(tx) => tx.send(event).await.map_err(|_| IngestError::ChannelClosed),
        }
    }
}

#[derive(Debug, Default)]
struct Stats {
    events_ingested: AtomicU64,
}

/// TokenCat's local ingest and hub API server.
///
/// Routes (all on loopback only):
///
/// | Route | Purpose |
/// |---|---|
/// | `GET /v1/health` | `{ok, version, active_sessions, bind_addr, otlp_enabled, events_ingested}` |
/// | `GET /v1/snapshot` | the live [`HubSnapshot`] |
/// | `GET /v1/stream` | SSE: `event: snapshot` immediately, then after every hub change |
/// | `POST /v1/events` | native [`IngestEvent`], batch or friendly flat events |
/// | `POST /v1/logs`, `/v1/metrics`, `/v1/traces` | OTLP/HTTP JSON (optionally gzip), answers `{}` |
///
/// Run it either as a [`Collector`] (events go to the daemon's channel) or standalone with
/// [`IngestServer::serve`] (events go straight into the hub). Either way `/v1/snapshot` and `/v1/stream`
/// read the shared [`CentralHub`].
pub struct IngestServer {
    hub: Arc<CentralHub>,
    options: IngestOptions,
    local_addr: SocketAddr,
    listener: Mutex<Option<TcpListener>>,
    decoder: Arc<OtlpDecoder>,
    stats: Arc<Stats>,
}

impl std::fmt::Debug for IngestServer {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("IngestServer")
            .field("local_addr", &self.local_addr)
            .field("options", &self.options)
            .finish_non_exhaustive()
    }
}

impl IngestServer {
    /// Binds the listener now, so [`IngestServer::local_addr`] is known (also for port `0`) and a busy port
    /// fails at startup. Non-loopback addresses are refused.
    pub async fn bind(hub: Arc<CentralHub>, options: IngestOptions) -> Result<Self, IngestError> {
        if !options.bind_addr.ip().is_loopback() {
            return Err(IngestError::NonLoopback(options.bind_addr));
        }
        let listener = TcpListener::bind(options.bind_addr).await?;
        let local_addr = listener.local_addr()?;
        Ok(Self {
            hub,
            options,
            local_addr,
            listener: Mutex::new(Some(listener)),
            decoder: Arc::new(OtlpDecoder::new()),
            stats: Arc::new(Stats::default()),
        })
    }

    /// The bound address (with the real port when bound to port `0`).
    pub fn local_addr(&self) -> SocketAddr {
        self.local_addr
    }

    /// `http://<local_addr>`.
    pub fn base_url(&self) -> String {
        format!("http://{}", self.local_addr)
    }

    pub fn hub(&self) -> &Arc<CentralHub> {
        &self.hub
    }

    pub fn options(&self) -> &IngestOptions {
        &self.options
    }

    /// Events accepted through the HTTP endpoints since startup.
    pub fn events_ingested(&self) -> u64 {
        self.stats.events_ingested.load(Ordering::Relaxed)
    }

    /// Serves standalone, ingesting accepted events straight into the hub, until `shutdown` fires.
    pub async fn serve(&self, shutdown: CancellationToken) -> Result<(), IngestError> {
        self.run_with(Sink::Hub(self.hub.clone()), shutdown).await
    }

    async fn take_listener(&self) -> Result<TcpListener, IngestError> {
        let existing = self
            .listener
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .take();
        match existing {
            Some(listener) => Ok(listener),
            // A restart after a previous run: rebind the same (already resolved) address.
            None => Ok(TcpListener::bind(self.local_addr).await?),
        }
    }

    fn heartbeat(&self, healthy: bool, detail: &str) -> IngestEvent {
        IngestEvent::CollectorHeartbeat(CollectorHealth {
            name: COLLECTOR_NAME.to_owned(),
            enabled: true,
            healthy,
            last_heartbeat: Some(Utc::now()),
            detail: Some(detail.to_owned()),
            events_ingested: self.events_ingested(),
        })
    }

    async fn run_with(&self, sink: Sink, shutdown: CancellationToken) -> Result<(), IngestError> {
        let listener = self.take_listener().await?;
        let token = shutdown.child_token();
        let state = AppState {
            hub: self.hub.clone(),
            sink: sink.clone(),
            decoder: self.decoder.clone(),
            stats: self.stats.clone(),
            local_addr: self.local_addr,
            body_limit: self.options.body_limit,
            enable_otlp: self.options.enable_otlp,
            shutdown: token.clone(),
        };
        tracing::info!(addr = %self.local_addr, "ingest server listening");

        let serve = async {
            let result = axum::serve(listener, router(state))
                .with_graceful_shutdown(token.clone().cancelled_owned())
                .await;
            token.cancel();
            result
        };
        let detail = format!("listening on http://{}", self.local_addr);
        let beat = async {
            let mut interval = tokio::time::interval(self.options.heartbeat_interval);
            interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
            loop {
                tokio::select! {
                    () = token.cancelled() => return Ok(()),
                    _ = interval.tick() => {
                        if let Err(e) = sink.emit(self.heartbeat(true, &detail)).await {
                            token.cancel();
                            return Err(e);
                        }
                    }
                }
            }
        };
        let (served, beat) = tokio::join!(serve, beat);
        if let Sink::Channel(tx) = &sink {
            // Best effort: the daemon may already have stopped listening.
            let _ = tx.try_send(self.heartbeat(false, "stopped"));
        }
        tracing::info!(addr = %self.local_addr, "ingest server stopped");
        served?;
        beat
    }
}

#[async_trait]
impl Collector for IngestServer {
    fn name(&self) -> &str {
        COLLECTOR_NAME
    }

    fn source_kind(&self) -> SourceKind {
        SourceKind::Otlp
    }

    async fn run(&self, ctx: CollectorContext) -> Result<(), CollectorError> {
        self.run_with(Sink::Channel(ctx.events.clone()), ctx.shutdown.clone())
            .await
            .map_err(CollectorError::from)
    }
}

// ---------------------------------------------------------------------------------------------------------
// Router and handlers
// ---------------------------------------------------------------------------------------------------------

#[derive(Clone)]
struct AppState {
    hub: Arc<CentralHub>,
    sink: Sink,
    decoder: Arc<OtlpDecoder>,
    stats: Arc<Stats>,
    local_addr: SocketAddr,
    body_limit: usize,
    enable_otlp: bool,
    shutdown: CancellationToken,
}

impl AppState {
    async fn emit_all(&self, events: Vec<IngestEvent>) -> Result<usize, IngestError> {
        let n = events.len();
        for event in events {
            self.sink.emit(event).await?;
            self.stats.events_ingested.fetch_add(1, Ordering::Relaxed);
        }
        Ok(n)
    }
}

fn router(state: AppState) -> Router {
    let body_limit = state.body_limit;
    Router::new()
        .route("/v1/health", get(health))
        .route("/v1/snapshot", get(snapshot))
        .route("/v1/stream", get(stream))
        .route("/v1/events", post(post_events))
        .route("/v1/logs", post(otlp_logs))
        .route("/v1/metrics", post(otlp_metrics))
        .route("/v1/traces", post(otlp_traces))
        .fallback(|| async { error(StatusCode::NOT_FOUND, "not found") })
        .layer(DefaultBodyLimit::max(body_limit))
        .layer(middleware::from_fn(local_only))
        .with_state(state)
}

fn error(status: StatusCode, message: &str) -> Response {
    (status, Json(json!({ "error": message }))).into_response()
}

async fn health(State(st): State<AppState>) -> Json<Value> {
    let snap = st.hub.snapshot();
    Json(json!({
        "ok": true,
        "version": APP_VERSION,
        "active_sessions": snap.active_session_count,
        "bind_addr": st.local_addr.to_string(),
        "otlp_enabled": st.enable_otlp,
        "events_ingested": st.stats.events_ingested.load(Ordering::Relaxed),
    }))
}

async fn snapshot(State(st): State<AppState>) -> Json<HubSnapshot> {
    Json(st.hub.snapshot())
}

fn snapshot_event(snapshot: &HubSnapshot) -> Event {
    Event::default()
        .event("snapshot")
        .data(serde_json::to_string(snapshot).unwrap_or_else(|_| "{}".to_owned()))
}

async fn stream(State(st): State<AppState>) -> Sse<impl Stream<Item = Result<Event, Infallible>>> {
    // Subscribe before taking the initial snapshot so no change in between is lost.
    let rx = st.hub.subscribe();
    let initial = st.hub.snapshot();
    let events = futures_util::stream::unfold(
        (Some(initial), rx, st.hub.clone(), st.shutdown.clone()),
        |(pending, mut rx, hub, shutdown)| async move {
            if let Some(snapshot) = pending {
                return Some((Ok(snapshot_event(&snapshot)), (None, rx, hub, shutdown)));
            }
            let next = tokio::select! {
                () = shutdown.cancelled() => return None,
                next = rx.recv() => next,
            };
            let snapshot = match next {
                Ok(snapshot) => snapshot,
                // Slow client: skip straight to the current state.
                Err(broadcast::error::RecvError::Lagged(_)) => hub.snapshot(),
                Err(broadcast::error::RecvError::Closed) => return None,
            };
            Some((Ok(snapshot_event(&snapshot)), (None, rx, hub, shutdown)))
        },
    );
    Sse::new(events).keep_alive(KeepAlive::default())
}

/// Reads the body, inflating `Content-Encoding: gzip` with the same size limit.
fn decode_body(headers: &HeaderMap, body: Bytes, limit: usize) -> Result<Bytes, Response> {
    let encoding = headers
        .get(CONTENT_ENCODING)
        .and_then(|v| v.to_str().ok())
        .map(|v| v.trim().to_ascii_lowercase());
    match encoding.as_deref() {
        None | Some("" | "identity") => Ok(body),
        Some("gzip" | "x-gzip") => {
            let mut out = Vec::new();
            flate2::read::GzDecoder::new(&body[..])
                .take(limit as u64 + 1)
                .read_to_end(&mut out)
                .map_err(|_| error(StatusCode::BAD_REQUEST, "invalid gzip body"))?;
            if out.len() > limit {
                return Err(error(
                    StatusCode::PAYLOAD_TOO_LARGE,
                    "decompressed body exceeds the size limit",
                ));
            }
            Ok(Bytes::from(out))
        }
        Some(_) => Err(error(
            StatusCode::UNSUPPORTED_MEDIA_TYPE,
            "unsupported Content-Encoding (use gzip or none)",
        )),
    }
}

fn parse_json(headers: &HeaderMap, body: Bytes, limit: usize) -> Result<Value, Response> {
    let content_type = headers
        .get(CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("")
        .to_ascii_lowercase();
    if content_type.contains("protobuf") {
        return Err(error(
            StatusCode::UNSUPPORTED_MEDIA_TYPE,
            "only JSON is supported; set OTEL_EXPORTER_OTLP_PROTOCOL=http/json",
        ));
    }
    let body = decode_body(headers, body, limit)?;
    // serde_json syntax errors carry only a position, never the offending text.
    serde_json::from_slice(&body)
        .map_err(|e| error(StatusCode::BAD_REQUEST, &format!("invalid JSON: {e}")))
}

async fn post_events(State(st): State<AppState>, headers: HeaderMap, body: Bytes) -> Response {
    let payload = match parse_json(&headers, body, st.body_limit) {
        Ok(v) => v,
        Err(resp) => return resp,
    };
    let normalized = match normalize_events_payload(payload, Utc::now()) {
        Ok(n) => n,
        Err(msg) => return error(StatusCode::BAD_REQUEST, &msg),
    };
    let rejected: Vec<Value> = normalized
        .rejected
        .iter()
        .map(|(index, reason)| json!({ "index": index, "error": reason }))
        .collect();
    let accepted = normalized.accepted;
    let ingested = match st.emit_all(normalized.events).await {
        Ok(n) => n,
        Err(_) => return error(StatusCode::SERVICE_UNAVAILABLE, "hub is shutting down"),
    };
    let status = if accepted == 0 && !rejected.is_empty() {
        StatusCode::BAD_REQUEST
    } else {
        StatusCode::OK
    };
    (
        status,
        Json(json!({ "accepted": accepted, "events": ingested, "rejected": rejected })),
    )
        .into_response()
}

async fn otlp(st: AppState, signal: OtlpSignal, headers: HeaderMap, body: Bytes) -> Response {
    let payload = match parse_json(&headers, body, st.body_limit) {
        Ok(v) => v,
        Err(resp) => return resp,
    };
    let events = match st.decoder.decode(signal, &payload, Utc::now()) {
        Ok(events) => events,
        Err(e) => return error(StatusCode::BAD_REQUEST, &e.to_string()),
    };
    if st.enable_otlp {
        tracing::debug!(path = signal.path(), events = events.len(), "otlp batch");
        if st.emit_all(events).await.is_err() {
            return error(StatusCode::SERVICE_UNAVAILABLE, "hub is shutting down");
        }
    }
    Json(json!({})).into_response()
}

async fn otlp_logs(State(st): State<AppState>, headers: HeaderMap, body: Bytes) -> Response {
    otlp(st, OtlpSignal::Logs, headers, body).await
}

async fn otlp_metrics(State(st): State<AppState>, headers: HeaderMap, body: Bytes) -> Response {
    otlp(st, OtlpSignal::Metrics, headers, body).await
}

async fn otlp_traces(State(st): State<AppState>, headers: HeaderMap, body: Bytes) -> Response {
    otlp(st, OtlpSignal::Traces, headers, body).await
}

// ---------------------------------------------------------------------------------------------------------
// Local-only guard (DNS rebinding and cross-site requests)
// ---------------------------------------------------------------------------------------------------------

/// True for `localhost`, `*.localhost` and loopback IPs, with or without a port.
fn is_loopback_host(host: &str) -> bool {
    fn valid_port(port: &str) -> bool {
        port.bytes().all(|b| b.is_ascii_digit()) && port.parse::<u16>().is_ok()
    }
    if let Some(bracketed) = host.strip_prefix('[') {
        return bracketed.split_once(']').is_some_and(|(ip, suffix)| {
            ip.parse::<Ipv6Addr>().is_ok_and(|ip| ip.is_loopback())
                && (suffix.is_empty() || suffix.strip_prefix(':').is_some_and(valid_port))
        });
    }
    let name = match host.split_once(':') {
        Some((name, port)) if valid_port(port) => name,
        Some(_) => return false,
        None => host,
    };
    let name = name.strip_suffix('.').unwrap_or(name);
    if let Ok(ip) = name.parse::<Ipv4Addr>() {
        return ip.is_loopback();
    }
    name.len() <= 253
        && name
            .rsplit('.')
            .next()
            .is_some_and(|last| last.eq_ignore_ascii_case("localhost"))
        && name.split('.').all(|label| {
            (1..=63).contains(&label.len())
                && !label.starts_with('-')
                && !label.ends_with('-')
                && label
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b == b'-')
        })
}

/// Browser origins allowed to call the API: loopback pages and the Tauri webview.
fn is_allowed_origin(origin: &str) -> bool {
    if origin.eq_ignore_ascii_case("tauri://localhost") {
        return true;
    }
    match origin.split_once("://") {
        Some((scheme, host))
            if scheme.eq_ignore_ascii_case("http") || scheme.eq_ignore_ascii_case("https") =>
        {
            is_loopback_host(host)
        }
        _ => false,
    }
}

fn local_origin(headers: &HeaderMap) -> Result<Option<HeaderValue>, &'static str> {
    let mut hosts = headers.get_all(HOST).iter();
    if !hosts
        .next()
        .is_some_and(|host| host.to_str().is_ok_and(is_loopback_host))
        || hosts.next().is_some()
    {
        return Err("exactly one loopback Host header is required");
    }
    let mut origins = headers.get_all(ORIGIN).iter();
    match (origins.next(), origins.next()) {
        (None, _) => Ok(None),
        (Some(origin), None) if origin.to_str().is_ok_and(is_allowed_origin) => {
            Ok(Some(origin.clone()))
        }
        _ => Err("cross-origin requests are not allowed"),
    }
}

/// Enforces the local Host and Origin policy and answers CORS for allowed local origins.
async fn local_only(req: Request, next: Next) -> Response {
    let origin = match local_origin(req.headers()) {
        Ok(origin) => origin,
        Err(reason) => return error(StatusCode::FORBIDDEN, reason),
    };
    let preflight = req.method() == Method::OPTIONS;
    let mut response = if preflight && origin.is_some() {
        StatusCode::NO_CONTENT.into_response()
    } else {
        next.run(req).await
    };
    if let Some(origin) = origin {
        let h = response.headers_mut();
        h.insert(ACCESS_CONTROL_ALLOW_ORIGIN, origin);
        h.insert(VARY, HeaderValue::from_static("Origin"));
        if preflight {
            h.insert(
                ACCESS_CONTROL_ALLOW_METHODS,
                HeaderValue::from_static("GET, POST, OPTIONS"),
            );
            h.insert(
                ACCESS_CONTROL_ALLOW_HEADERS,
                HeaderValue::from_static("content-type, content-encoding"),
            );
        }
    }
    response
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn host_and_origin_checks() {
        for host in [
            "127.0.0.1:16493",
            "localhost",
            "[::1]:80",
            "tauri.localhost",
            "127.5.0.1",
            "Web.LocalHost.:65535",
            "[0:0:0:0:0:0:0:1]",
        ] {
            assert!(is_loopback_host(host), "{host}");
        }
        for host in [
            "evil.example:16493",
            "192.168.0.2",
            "localhost.evil.com",
            "[::1].evil.com",
            "[::1",
            "::1",
            "[::1]:65536",
            "localhost:pass@evil.com",
            ".localhost",
            "a..localhost",
            "localhost..",
            "a-.localhost",
            "localhost:",
            "localhost:+1",
            "localhost:65536",
            "x@y.localhost",
            "localhost/path",
            "localhost?x",
            "localhost#fragment",
            "localhost:80:80",
        ] {
            assert!(!is_loopback_host(host), "{host}");
            assert!(!is_allowed_origin(&format!("https://{host}")), "{host}");
        }
        assert!(is_allowed_origin("http://localhost:1420"));
        assert!(is_allowed_origin("tauri://localhost"));
        assert!(is_allowed_origin("https://tauri.localhost"));
        assert!(!is_allowed_origin("https://evil.example"));
        assert!(!is_allowed_origin("null"));
    }

    #[test]
    fn requires_one_host_and_at_most_one_origin() {
        let mut headers = HeaderMap::new();
        assert!(local_origin(&headers).is_err());
        headers.append(HOST, HeaderValue::from_static("localhost:16493"));
        assert_eq!(local_origin(&headers), Ok(None));
        let origin = HeaderValue::from_static("tauri://localhost");
        headers.append(ORIGIN, origin.clone());
        assert_eq!(local_origin(&headers), Ok(Some(origin.clone())));
        headers.append(ORIGIN, origin);
        assert!(local_origin(&headers).is_err());
        headers.remove(ORIGIN);
        headers.append(HOST, HeaderValue::from_static("localhost"));
        assert!(local_origin(&headers).is_err());
    }

    #[test]
    fn options_from_config_and_loopback_only() {
        let opts = IngestOptions::from_config(&HubConfig::default()).unwrap();
        assert_eq!(opts.bind_addr.to_string(), "127.0.0.1:16493");
        let bad = HubConfig {
            bind_addr: "nope".into(),
            ..HubConfig::default()
        };
        assert!(IngestOptions::from_config(&bad).is_err());
    }

    #[tokio::test]
    async fn refuses_public_bind() {
        let hub = Arc::new(CentralHub::new(HubConfig::default()));
        let opts = IngestOptions {
            bind_addr: "0.0.0.0:0".parse().unwrap(),
            ..IngestOptions::default()
        };
        assert!(matches!(
            IngestServer::bind(hub, opts).await,
            Err(IngestError::NonLoopback(_))
        ));
    }
}
