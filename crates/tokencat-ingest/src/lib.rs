//! TokenCat v2's centralized local ingest and hub API server.
//!
//! [`IngestServer`] binds a loopback HTTP server (default `127.0.0.1:16493`) that:
//!
//! - serves the live hub: `GET /v1/health`, `GET /v1/snapshot`, `GET /v1/stream` (SSE);
//! - accepts local pushes on `POST /v1/events` (native [`tokencat_core::IngestEvent`], batches and a
//!   friendly flat shape, see [`events`]);
//! - receives OpenTelemetry OTLP/HTTP JSON on `POST /v1/logs`, `/v1/metrics`, `/v1/traces`, mapping the
//!   GenAI semantic conventions and the Claude Code / Codex / Gemini attribute names (see [`otlp`]).
//!
//! It runs as a [`tokencat_core::Collector`] (events go to the daemon's channel, heartbeats included) or
//! standalone with [`IngestServer::serve`]. Shutdown is a [`tokio_util::sync::CancellationToken`]; open
//! SSE streams end with it.
//!
//! Privacy: only counts, ids, model names and timings are read. Prompt / completion / message content is
//! dropped at attribute-parse time and never logged; the server refuses non-loopback binds and rejects
//! requests with a non-loopback `Host` or a non-local browser `Origin`.
//!
//! ```no_run
//! # async fn demo() -> Result<(), tokencat_ingest::IngestError> {
//! use std::sync::Arc;
//! use tokencat_core::{CentralHub, HubConfig};
//! use tokencat_ingest::{IngestOptions, IngestServer};
//!
//! let config = HubConfig::default();
//! let hub = Arc::new(CentralHub::new(config.clone()));
//! let server = IngestServer::bind(hub, IngestOptions::from_config(&config)?).await?;
//! server.serve(tokio_util::sync::CancellationToken::new()).await
//! # }
//! ```

pub mod events;
pub mod otlp;
mod provider;
mod server;

pub use events::{FlatEvent, NormalizedEvents, UsageMode, normalize_events_payload};
pub use otlp::{OtlpDecoder, OtlpError, OtlpSignal, speed_from};
pub use provider::parse_provider_name;
pub use server::{
    COLLECTOR_NAME, DEFAULT_BODY_LIMIT, DEFAULT_HEARTBEAT_INTERVAL, IngestError, IngestOptions,
    IngestServer,
};
pub use tokencat_core;
