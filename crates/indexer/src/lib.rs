pub mod analysis;
pub mod deployed;
pub mod execution;
pub mod indexer;
pub mod mutation;
pub mod parsing;
pub mod project;
pub mod stats;
pub mod temporal;
pub mod writer;

#[cfg(test)]
mod tests;

// e2e temporal tests live under `temporal::e2e_fixture_tests`
