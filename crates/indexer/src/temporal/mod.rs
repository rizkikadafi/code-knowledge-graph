//! Temporal knowledge graph implementation
//!
//! This module provides temporal versioning of the knowledge graph by:
//! - Walking git commits in topological order
//! - Running full analysis per commit to create snapshots
//! - Diffing snapshots to track entity validity intervals
//! - Maintaining temporal metadata in sidecar datasets
//!
//! Key design principles:
//! - Minimal changes to existing analysis pipeline
//! - Re-use existing analyzers, parsers, and writers unchanged
//! - Temporal data stored as sidecar to avoid breaking existing queries
//! - Stable entity identities for reliable diffing across commits

pub mod commit_walker;
pub mod diff;
#[cfg(test)]
pub mod e2e_fixture_tests;
pub mod intervals;
pub mod parquet_writer;
pub mod snapshot;
pub mod temporal_runner;
pub mod types;

pub use temporal_runner::TemporalRunner;
pub use types::*;
