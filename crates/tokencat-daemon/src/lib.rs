//! TokenCat v2 background daemon: owns the [`CentralHub`] and runs every enabled collector.
//!
//! Stub crate: collector wiring lands once ingest, detectors, parsers and updater are implemented.

pub use tokencat_core::{CentralHub, HubConfig};
pub use {
    tokencat_detectors as detectors, tokencat_ingest as ingest, tokencat_parsers as parsers,
    tokencat_updater as updater,
};

/// Builds the hub the daemon serves from.
pub fn build_hub(config: HubConfig) -> CentralHub {
    CentralHub::new(config)
}
