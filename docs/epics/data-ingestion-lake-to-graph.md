Ingesting Lake Data into the Knowledge Graph

## 1. Goal

Build and maintain per-namespace knowledge graphs that accurately reflect the current state of GitLab's SDLC entities (issues, merge requests, etc.). These graphs must be populated from a central data lake, which serves as the source of truth.

## 2. Problem Domain

The system needs to transform data from a **ClickHouse** data lake populated by **Siphon** from **PostgreSQL** into a graph representation for each top-level GitLab namespace.

This involves two main stages:
1.  **Initial Snapshot Ingestion**: A one-time process to build a complete graph for a namespace from scratch.
2.  **Incremental Synchronization**: A continuous process to keep the graph up-to-date with changes from the data lake.

## 3. Requirements

### 3.1. Eventual Consistency
- **Out-of-Order Events**: The ingestion pipeline could end up indexing data for the same namespace from different version out of order. Our system be designed to embrace the chaos and converge on a latest consistent state over time.
- **Data latency**: The graph databases will not be updated in real-time with the primary PostgreSQL database. The system will trigger re-indexing jobs for namespaces that have not been updated after a certain amount of time.

### 3.2. Scalability and Performance
- **Distributed Processing**: The workload of ingesting data for all GitLab namespaces is too large for a single worker. The system must distribute the work across a fleet of ingestion workers.
- **Concurrency**: Multiple workers must be able to operate in parallel on namespaces without interfering with each other. The system should prevent multiple workers from writing to the same namespace graph simultaneously.
- **Efficient Data Handling**: The volume of data for large namespaces requires efficient querying, transport, and processing to avoid creating backpressure on the services.

### 3.3. Reliability and Fault Tolerance
- **Worker Failures**: Ingestion workers may fail or be restarted at any time. The system must be able to recover gracefully, resuming ingestion from the last known-good state ideally without reprocessing data unnecessarily.
- **Idempotency**: All ingestion operations must be idempotent. Re-running an ingestion job for a given change should not result in duplicate data or an incorrect state.

### 3.4. Data Lifecycle Management
- **Deletion Handling**: When records are deleted or anonymized in the source database, these changes must be propagated to the graph. The system needs a clear strategy for handling these deletions (e.g., hard delete vs. soft delete).
- **Schema Evolution**: The schema of the source data may change over time. The ingestion process should be resilient to such changes.

## 4. Proposed Solution

### 4.1. Initial proof of concept and local development

- Build a proof of concept and local development environment to test the solution.
- Build a design document for the solution.

### 4.2. Initial Snapshot Ingestion

- Trigger initial snapshot ingestion for all namespaces that do not have a graph database yet.
- Export the data from ClickHouse into a consumable format (e.g., Parquet files).
- Ingest the data into the graph database.

### 4.3. Incremental Synchronization

- Trigger incremental synchronization for all namespaces that have a graph database and have not been updated since a certain amount of time (e.g., 1 hour).
- Export the data from ClickHouse into a consumable format (e.g., Parquet files).
- Update the graph nodes and relationships from the data lake updates.
