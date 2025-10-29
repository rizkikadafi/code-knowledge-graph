# Epic 2: Schema Synchronization

## 1. Goal

The goal is to build a robust and automated system for synchronizing the Knowledge Graph's schema with its upstream data source, ClickHouse. This system must ensure data integrity, prevent schema drift, and handle schema evolution gracefully with minimal manual intervention and without disrupting production data ingestion.

## 2. Problem Domain

The Knowledge Graph ingests data from a ClickHouse data lake, which mirrors a subset of GitLab's PostgreSQL database via a CDC tool called Siphon. Siphon propagates row-level data changes but **does not** propagate schema migrations (e.g., `ALTER TABLE`).

This creates a key challenge: the schema of the source tables in ClickHouse can change independently, and the downstream Knowledge Graph indexer has no direct notification of these changes. If unhandled, this schema drift can lead to data corruption, ingestion failures, and runtime errors in the query service.

The system must therefore be able to:
*   Detect schema changes in ClickHouse.
*   Validate and adapt to these changes in a controlled manner.
*   Manage the lifecycle of these changes, from detection to deployment and potential data backfilling.

## 3. Requirements

#### 3.1. Automated Drift Detection and Enforcement
The system must automatically detect any mismatch between the schema defined in ClickHouse and the schema expected by the Knowledge Graph service. This detection must be enforced via CI/CD pipelines to prevent code that is out-of-sync with the live schema from being deployed.

#### 3.2. Resilient and Uninterrupted Ingestion
The live data ingestion pipeline must be resilient to schema changes. It should not fail or stop when it encounters data with a new, unexpected schema. The indexer should safely ignore new or unknown columns until the service is explicitly updated to handle them.

#### 3.3. Automated Code Generation and Type Safety
To minimize manual effort and ensure correctness, changes in the data schema should automatically generate corresponding code changes (e.g., Rust structs, data access logic). This ensures that the application code remains type-safe and aligned with the actual data structures.

#### 3.4. Flexible and Cost-Effective Migration Strategies
The system must support different types of schema changes with appropriate migration strategies. Simple changes (e.g., adding a nullable column) should be handled with lightweight, zero-downtime updates. More complex, breaking changes (e.g., changing a data type) may require a full data re-index, but this must be a deliberate, controlled, and infrequent process.

#### 3.5. Clear and Auditable Change Management
The process for updating the schema must be transparent and auditable. Changes should be captured in version control (e.g., via automated Merge Requests) and reviewed by developers. There must be a clear record of when schema versions change in the production environment.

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

#### 4.1. Production Change Detection
1.  **Detection**: The indexer, as the primary consumer of the Siphon data stream, is the first point of detection for schema changes via Siphon's `Relation` events.
2.  **Persistence**: Upon detecting a new schema, the indexer's sole responsibility is to persist the new schema definition to a versioned file in a durable storage bucket (e.g., GCS/S3). This creates an immutable, auditable log of every schema version observed in production.

#### 4.2. CI-Driven Schema Synchronization and Code Generation
1.  **Trigger**: The CI/CD pipeline is automatically triggered whenever a new schema file is written to the storage bucket.
2.  **Drift Check**: A "Schema Sync" job in the CI pipeline fetches the new schema from the bucket and compares it against the schema definition committed in the repository. The Siphon YAML configuration files act as an "allow-list" defining the authoritative scope of tables to check.
3.  **Code Generation**: If drift is detected, the CI job executes an `xtask` script. This script reads the new schema and automatically generates updated Rust structs and other necessary code.
4.  **Automated Merge Request**: The CI job then commits the generated changes to a new branch and creates a Merge Request, assigning it to the development team. This brings the schema change into the standard code review and deployment workflow.

#### 4.3. Resilient Ingestion during Synchronization
While the CI and MR process is underway, the live production indexer continues to operate without interruption. It validates all incoming data against its *current*, compiled-in schema and safely ignores any new columns it doesn't recognize, preventing ingestion failures. This decouples production operations from the development workflow.

#### 4.4. Managing Migrations and Re-indexing
The system defers costly re-indexing operations and handles most changes gracefully through code generation.
*   **Low-Impact Changes (Add/Drop/Rename Column)**: These are handled seamlessly. The automated MR updates the code, and upon deployment, the new indexer version starts handling the change. Column renames are handled by updating the mapping within the generated code. These changes **do not** require a re-index.
*   **High-Impact Changes (e.g., Type Change)**: For changes that require a data backfill, the developer reviewing the automated MR adds a specific label (e.g., `re-index-required`). A post-merge CI job detects this label and triggers a full re-indexing job, ensuring the graph is repopulated according to the new, breaking schema. This makes costly operations an explicit, developer-initiated action.
