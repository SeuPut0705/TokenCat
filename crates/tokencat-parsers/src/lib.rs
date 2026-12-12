//! Local session metadata and usage collectors for the TokenCat daemon.
//! Register [`FileWatcherCollector::default()`] and [`MomoCollector::default()`] as collectors.

pub mod antigravity;
pub mod claude;
pub mod codex;
mod common;
pub mod momo;
pub mod omp;
pub mod watcher;

pub use momo::{CommandRunner, MomoCollector};
pub use tokencat_core;
pub use watcher::{FileWatcherCollector, ScanLimits};

#[cfg(test)]
mod tests;

use tokencat_core::AgentParser;

/// File-backed providers. Momo has its own CLI collector.
pub fn default_parsers() -> Vec<Box<dyn AgentParser>> {
    vec![
        Box::new(claude::ClaudeParser::default()),
        Box::new(codex::CodexParser),
        Box::new(omp::OmpParser::default()),
        Box::new(antigravity::AntigravityParser::default()),
    ]
}
