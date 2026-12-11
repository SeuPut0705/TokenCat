//! Shared core of TokenCat v2.
//!
//! Every other crate in the workspace depends on this one:
//!
//! - [`model`]: serde-serializable domain types (sessions, usage, speed, events, snapshots, config).
//! - [`hub`]: the thread-safe [`CentralHub`] that fuses events from every source into one session list.
//! - [`pricing`]: list-price cost estimates, `None` for unknown or local models.
//! - [`traits`]: the plug-in contracts for collectors, agent log parsers and the update client.
//!
//! Product guarantees this crate encodes:
//!
//! 1. **Local-only privacy.** Session models carry counts, states, labels and host names only. There is no
//!    field for prompt or response text, and endpoints are reduced to a bare host
//!    ([`model::sanitize_endpoint`]) so URL paths, queries and credentials never reach a snapshot.
//! 2. **Honest measurement.** [`model::SpeedMeasurement`] can only hold a speed when it was genuinely
//!    measured (streaming, OTLP or telemetry timing). Nothing in this crate derives speed from log
//!    timestamps, and OS-only sessions have `usage: None`.
//! 3. **Cat mood.** [`model::ActivityState`] and [`model::CatMood`] drive the pixel-cat tray icon; the hub
//!    computes the aggregate mood in every [`model::HubSnapshot`].

pub mod error;
pub mod feed;
pub mod hub;
pub mod model;
pub mod pricing;
pub mod traits;

pub use error::CoreError;
pub use feed::{SNAPSHOT_MIN_INTERVAL, SnapshotFeed};
pub use hub::CentralHub;
pub use model::*;
pub use traits::{
    AgentParser, Collector, CollectorContext, CollectorError, FileParser, ParseError, ParserEnv,
    UpdateClient, UpdateError,
};

/// Version of the TokenCat v2 workspace this core was built with.
pub const APP_VERSION: &str = env!("CARGO_PKG_VERSION");

/// Version of the [`HubSnapshot`] wire shape. Bump on any breaking change to snapshot serialization.
pub const SNAPSHOT_SCHEMA_VERSION: u32 = 1;
