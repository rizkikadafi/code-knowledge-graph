# Schema Synchronization Design Details

This document provides a detailed technical breakdown of the schema synchronization architecture for the Knowledge Graph. It expands on the problem statement and proposed solution outlined in the [Schema Synchronization Epic](./epics/schema_synchronization.md).

## 1. Guiding Principles & Precedent

### 1.1. Architectural Precedent: The Data Insights Model

Our schema management strategy is modeled after the proven process used by GitLab's Data Insights team to maintain schema parity between PostgreSQL and ClickHouse. This existing model includes:

*   **Rails Migrations:** Schema changes for ClickHouse are managed via standard Rails migration files.
*   **Generator Tooling:** A Rails generator (`siphon_generator.rb`) bootstraps ClickHouse table definitions from their PostgreSQL counterparts.
*   **CI Enforcement:** A CI job detects schema drift. If a developer modifies a PostgreSQL table replicated by Siphon without creating a corresponding ClickHouse migration, the pipeline fails.
*   **Synchronized Deployments:** Migrations are executed in pre- and post-deployment phases, ensuring the ClickHouse schema is updated in lockstep with the application and PostgreSQL schema.

Our approach will adapt this model for the ClickHouse-to-GraphDB synchronization, leveraging the same principles of CI enforcement and automated code generation.

### 1.2. Core Principle: Flexible Data Population

The architecture must support a spectrum of data population strategies, configurable via the schema manifest. This allows us to balance query performance, storage costs, and indexing complexity. The strategies range from:

*   **Minimalism:** The GraphDB stores only the graph **structure** (nodes, relationships) and essential metadata for traversals and authorization. It is the leanest and fastest model.
*   **Hybrid Model:** A balanced approach where the GraphDB stores structural data plus a subset of frequently filtered or accessed properties.
*   **Full Replica:** The GraphDB stores a near-complete replica of the ingested ClickHouse tables. This provides the most powerful querying capabilities directly within the graph but increases storage and indexing overhead.

The **Data Lake (ClickHouse)** always remains the ultimate source of truth and is responsible for "hydrating" any graph query result with rich content not stored in the graph.

## 2. Detailed Implementation Strategy

The strategy is centered around a declarative manifest, code generation, and CI enforcement to ensure the GraphDB schema never drifts from its source in ClickHouse.

### 2.1. Schema Definition and Drift Detection

Our schema management strategy is a direct adoption of the proven, robust process used by GitLab's Data Insights team. The process is centered on CI enforcement and resilient consumer-side validation.

1.  **Siphon YAML as the Authoritative Scope**: The Siphon YAML configuration files act as an "allow-list," defining the authoritative scope of tables and columns that the Knowledge Graph consumes.

2.  **ClickHouse as the Schema Source of Truth**: The ground truth for the schema of these tables is ClickHouse itself. A CI job (`xtask`) is responsible for detecting schema drift. It connects to ClickHouse with read-only metadata permissions, fetches the current schema for the tables listed in the Siphon config, and compares it against our committed schema definition. If a mismatch is found, the pipeline fails, forcing a developer to update our schema to match.

3.  **Triggering the Automated Schema Sync Job**: The CI pipeline will be configured to automatically trigger a "Schema Sync" job whenever a new schema file is pushed to the bucket. This job performs the following steps:
    a.  It runs the **Schema Drift Check**, comparing the newly discovered schema from the bucket against the schema definition committed to the repository.
    b.  If a mismatch is found, it automatically runs the `xtask` code generation, which updates the necessary schema files and Rust structs.
    c.  Finally, it creates a new Merge Request with these changes and assigns it to the relevant development team for review.

4.  **Consumer-Side Resilience**: While this CI process is happening, the live indexer remains resilient. Before processing any data, it validates incoming batches against its *current, known* graph schema. It will safely ignore any columns that are not yet present in the graph, ensuring that production ingestion is not interrupted by the schema change.

### 2.2. Automated Code Generation

An `xtask` build script will read the manifest and auto-generate the necessary Rust data structures and data-fetching logic. This eliminates manual updates to the schema-related code and prevents inconsistencies.

This approach ensures that our Rust code, which interacts with query results, remains type-safe and aligned with the graph's structure, reducing the risk of runtime errors.

### 2.3. CI Enforcement and Migration Strategy

The CI/CD pipeline is central to enforcing schema synchronization and managing migrations. It automates checks and provides a clear workflow for developers.

#### 2.3.1. Resilient Ingestion and CI Checks

Our ingestion pipeline is designed to be resilient to schema changes, following the Siphon consumer model. When Siphon detects a schema change in PostgreSQL (e.g., an added column), it sends a "Relation" event and packages subsequent messages with the new schema. This process for detecting and handling drift involves the indexer, durable storage, and the CI pipeline working in concert.

1.  **Detection by the Indexer**: As the sole consumer of the NATS stream, the indexer is the first component to be notified of a schema change via a Siphon `Relation` event.

2.  **Persisting the Schema Change**: Upon receiving a new schema, the indexer's primary responsibility is to persist the new schema definition to a versioned file in a durable storage bucket (e.g., GCS or S3). This creates an immutable, auditable log of every schema version observed in production.

3.  **Triggering CI via Bucket Events**: The CI pipeline will be configured to automatically trigger a workflow whenever a new schema file is pushed to this bucket. This workflow then performs the **Schema Drift Check**, comparing the newly discovered schema from the bucket against the schema definition committed to the repository. If a mismatch is found, the build fails, alerting developers that an update is required.

4.  **Consumer-Side Resilience**: While this CI process is happening, the live indexer remains resilient. Before processing any data, it validates incoming batches against its *current, known* graph schema. It will safely ignore any columns that are not yet present in the graph, ensuring that production ingestion is not interrupted by the schema change.

While it's technically possible for the indexer to trigger an update job directly, that approach is discouraged. It would create a tight coupling between the operational service and the development workflow, making it harder to implement our strategy of deferring non-critical updates. The bucket-based approach provides a clean, asynchronous, and auditable communication channel that preserves the flexibility of our migration strategy.

#### 2.3.2. Deferred Updates and Schema Migrations

Our primary migration strategy is a **full, automated re-index** of the graph, but this is a costly operation. Therefore, we will defer this process and use more lightweight solutions for common changes. A re-index will only be triggered by a CI job that runs periodically (e.g., every N days), and only if it detects a schema change that requires it.

Here is how we will handle common scenarios:

**Scenario: Added or Dropped Column**

These changes are low-impact and do not require a re-index.

1.  **Detection & Action:** The automated "Schema Sync" CI job detects the discrepancy, runs the `xtask` to update the schema files and Rust structs, and opens a Merge Request with the changes.
2.  **Execution:** A developer reviews and merges the MR. Upon deployment, the indexer will either start ignoring the dropped column or begin populating the new one on subsequent updates.

**Scenario: Renamed Column**

These changes are handled seamlessly via the deferred update mechanism.

1.  **Detection & Action:** The CI job detects the change (as an add/drop), runs the `xtask`, and opens an MR. The code generator is responsible for updating the internal mapping that maps the new column name to the old property name in the graph.
2.  **Execution:** After the MR is merged and deployed, the indexer can correctly process data from the newly named column without any immediate changes to the graph database itself.

#### 2.3.3. Handling a Full Re-index

For more significant schema changes (e.g., changing a column's data type) that cannot be handled by a simple mapping, a full re-index is necessary.

1.  **Flagging the Change**: When the automated MR is created, the developer reviewing it will add a specific label, such as `re-index-required`.
2.  **Triggering the Re-index**: A post-merge CI job will run on every merge to the main branch. This job will check for the presence of the `re-index-required` label.
3.  **Execution**: If the label is found, this CI job will trigger the full re-indexing process. This could involve invoking a Kubernetes job, calling a secure API on the indexer service, or using another controlled mechanism to begin the re-population of the graph data based on the new schema.

This strategy of deferring updates via code generation ensures that the data ingestion pipeline is resilient to upstream changes and that costly re-indexing operations are performed only when absolutely necessary.

## 4. Proposed Solution

The proposed architecture is modeled on the proven schema management process used by GitLab's Data Insights team. It uses a combination of production event monitoring, CI/CD automation, and code generation to create a closed-loop system.

For a more detailed technical breakdown of this architecture, please see the [Schema Synchronization Design Details](../schema_sync_design.md) document.

```mermaid
flowchart TD
    subgraph "Production: Change Detection"
        siphon["Siphon"] -- "Sends Relation Event" --> nats["NATS Stream"];
        nats --> indexer["Indexer"];
        indexer -- "Persists Schema to Bucket" --> bucket["Durable Storage (GCS/S3)"];
    end

    subgraph "CI/CD: Automated Schema Update"
        bucket -- "Triggers CI Pipeline" --> schemaSyncJob{"CI Job: Schema Sync"};
        schemaSyncJob -- "Compares bucket schema to repo" --> driftCheck{Drift Detected?};
        driftCheck -- "No" --> success["Pipeline Succeeds"];
        driftCheck -- "Yes" --> xtask["Run `xtask` Codegen"];
        xtask -- "Generates schema & code changes" --> createMR["Create Automated MR"];
    end

    subgraph "Developer Action & Deployment"
        createMR --> reviewMR["Developer Reviews & Merges MR"];
        reviewMR --> deploy["Deploy New Version"];
    end

    subgraph "Conditional Re-indexing"
        deploy --> postMergeJob{"Post-Merge CI Job"};
        postMergeJob --> checkFlag{"MR has `re-index-required` label?"};
        checkFlag -- "Yes" --> triggerReindex["Triggers Full Re-index"];
        checkFlag -- "No" --> endReindex["No Re-index Needed"];
    end
```