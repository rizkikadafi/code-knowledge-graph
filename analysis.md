# Knowledge Graph CDC Pipeline – Problem Summary

## Current Goal

We need a reliable way to ingest GitLabs PostgreSQL CDC stream, store the data in Delta Lake, and continuously maintain a current snapshot per table that downstream systems (DataFusion, Kczu namespace builders, etc.) can query safely.

## What We Have Implemented

* Every CDC event is appended to a "raw" Delta table (append only, sparse updates allowed).
* A compaction step (`materialize_current`) rebuilds a "current" table by replaying raw events and keeping the latest values per primary key.
* GitLabLakeProcessor batches CDC events and decides when to trigger compaction (row-count or time thresholds).
* Tests cover insert/update/delete flows (including sparse updates) and ensure the current tables match expectations.

## Remaining Issues / Questions

1. **Compaction strategy:** Today `materialize_current` reads *all* raw Parquet files and reduces them in-memory. This works for small test data, but it wont scale for large tables or continuous operation. We need a streaming or incremental approach that does not require loading the entire dataset at once.

2. **Multi-writer coordination:** Multiple ingest nodes may append to the same raw Delta tables. Append-only writes are OK, but compaction (which overwrites the "current" table) needs coordination to avoid conflicts or version churn. We currently assume one compactor, but in a distributed setting we need either distributed locking or a dedicated worker protocol.

3. **Library support:** We hand-rolled the sparse-update detection and compaction logic. We should investigate whether existing libraries (delta-rs, DataFusion features, Arrow tooling, other CDC/Delta compaction projects) provide similar functionality. Ideally we could re-use or adapt an existing streaming compaction library rather than maintaining this custom implementation.

4. **Change Data Feed vs. full rebuilds:** If Deltas CDF or another incremental log makes replay cheaper, we might replace "rebuild everything" with "apply changes since last version". That still needs application logic and possibly library support.

5. **Namespace isolation:** Later we plan to partition the data by top-level namespace/Kczu worker. That will require lookups and derived fields (e.g., namespace traversal IDs) during ingestion, potentially complicating the compaction step.

## Research Questions for an Agent

1. Does Delta Lake (Spark or delta-rs) expose built-in patterns or utilities for maintaining an "up-to-date" table from raw CDC when updates are sparse? Any reference designs?
2. Are there open-source projects that implement streaming/bounded-memory compaction for Delta Lake or other lakehouse formats (e.g., Iceberg, Hudi) that we can adopt or port?
3. Can DataFusion or another Rust query engine materialize the current view directly (e.g., SQL with window functions) in a streaming fashion while writing back to Delta, so we dont have to manage row maps manually?
4. What is the recommended approach for coordinating Delta table compaction when multiple ingest nodes are active? Are there patterns or existing components (e.g., Spark structured streaming, Delta Live Tables, Debezium connectors) we can mirror?
5. For S3/GCS/ADLS storage, what locking/lease mechanisms are used in practice for parallel writers plus a single compactor?

The agent should gather references, libraries, or best practices that address these points, so we can evaluate replacing or augmenting the current custom implementation.
