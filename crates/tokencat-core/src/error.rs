//! Errors shared across the core crate.

use thiserror::Error;

/// Errors raised by core validation.
#[derive(Debug, Error, Clone, PartialEq)]
pub enum CoreError {
    /// A speed was offered as measured but is not a finite, non-negative number.
    #[error("invalid measured speed: {0}")]
    InvalidSpeed(String),
    /// A config value failed validation.
    #[error("invalid config `{field}`: {reason}")]
    InvalidConfig { field: &'static str, reason: String },
}
