//! Self-update for TokenCat v2, compatible with the v0.x release contract.
//!
//! - [`client`]: [`GithubUpdateClient`] implements [`tokencat_core::UpdateClient`] against
//!   `GET https://api.github.com/repos/seuput-inc/TokenCat/releases/latest` and downloads the platform asset with
//!   mandatory SHA-256 verification.
//! - [`apply`]: zip-slip-safe extraction, layout and bundle checks, and the in-place swap with backup, rollback and
//!   relaunch (`--updated-from <old>`), plus the v0.x `--after-update <pid>` handshake and cleanup.
//! - [`migrate`]: one-time, read-only import of v0.x settings into [`tokencat_core::HubConfig`].
//! - [`collector`]: [`UpdateCollector`] runs periodic checks as a [`tokencat_core::Collector`].
//!
//! Compatibility both ways: v2 releases keep the tag (`v<semver>`), asset names (`TokenCat-Windows.zip`,
//! `TokenCat-macOS.zip`, legacy `TokenCat.zip`) and zip layouts every v0.x updater expects, and v2 updates the
//! same files (`TokenCat.exe.old`, `TokenCat.update\`) a v0.x updater leaves behind.

pub mod apply;
pub mod client;
pub mod collector;
pub mod migrate;
pub mod release;
pub mod version;

pub use apply::{
    ApplyMode, ApplyPlan, ApplyRequest, CleanupReport, ExtractedPayload, UpdateLaunch,
    apply_update, check_installable, cleanup_after_update, execute_plan, extract_release_zip,
    stage_update, validate_payload,
};
pub use client::{ClientConfig, GithubUpdateClient, sha256_file, verify_file};
pub use collector::{CheckSchedule, UpdateCollector};
pub use migrate::{LegacySettings, MigrationOutcome, legacy_settings_paths, migrate_config_file};
pub use release::{Platform, Release, ReleaseAsset};
pub use version::{Version, is_newer};

pub use tokencat_core;
