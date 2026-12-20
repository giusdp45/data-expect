//! # Data Expect — Run Great Expectations suites in Rust
//!
//! Load an existing GX Core 1.x JSON suite with [Suite::from_json] or define checks
//! with [Validator]. The Rust engine supports 24 expectation types without Python.
//!
//! ```
//! use data_expect::Validator;
//! let report = Validator::read_csv("id,price\n1,4\n2,-1\n".as_bytes())?
//!     .expect_unique("id")
//!     .expect_positive("price")
//!     .validate()?;
//! assert!(!report.success);
//! assert_eq!(report.results[1].unexpected_rows, [2]);
//! # Ok::<(), data_expect::Error>(())
//! ```
#![forbid(unsafe_code)]

#[cfg(any(feature = "arrow", feature = "polars"))]
mod adapters;
mod drift;
mod evaluate;
mod number;
mod report;
mod suite;
mod table;
mod validator;

pub use drift::Drift;
pub use report::{CheckResult, Report, Statistics};
pub use suite::{Expectation, Suite};
pub use table::Table;
pub use validator::Validator;

/// Input and configuration problems are distinct from a legitimate failed validation.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
    #[error("CSV error: {0}")]
    Csv(#[from] csv::Error),
    #[error("JSON error: {0}")]
    Json(#[from] serde_json::Error),
    #[error("invalid data: {0}")]
    Input(String),
    #[error("invalid suite: {0}")]
    Suite(String),
}

/// Library result type.
pub type Result<T> = std::result::Result<T, Error>;
