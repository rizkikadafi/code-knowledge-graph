//! GitLab Knowledge Graph Indexer
//!
//! High-performance indexer for building knowledge graphs from source code.

pub mod analysis;
pub mod deployed;
pub mod execution;
pub mod indexer;
pub mod mutation;
pub mod parsing;
pub mod project;
pub mod stats;
pub mod writer;

#[cfg(test)]
mod tests;
