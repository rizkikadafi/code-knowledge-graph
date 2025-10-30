# GKG Second Iteration - Synchronizing the ClickHouse schema with GraphDB

# Problem to Solve

For the SDLC data that GKG is required to index, ClickHouse is both our source of truth, schema wise, and our data source for our graph database. This means that any changes to the schema of the tables that GKG continuously indexes must be reflected in the schema of the GraphDB.

Thus, the goal of encapusulated by this epic is that of building a robust and automated system for synchronizing the Knowledge Graph's schema with its upstream data source, ClickHouse. This system must ensure data integrity, prevent schema drift, and handle schema evolution gracefully with minimal manual intervention and without disrupting production data ingestion.

## Prior Art - The Data Insights Model

GitLab's Data Insights team ingests data into a ClickHouse data lake that mirrors a subset of the primary PostgreSQL database via Siphon. However, Siphon only propagates row-level data changes and does not handle schema migrations (`ALTER TABLE`), creating a schema drift problem.

The current solution is a manual, developer-driven process tied to the deployment cycle. When a schema change occurs, Siphon consumers are resilient by ignoring new, unrecognized columns, which prevents ingestion failures but results in temporary data loss for those columns. To permanently resolve the drift, a CI job detects the PostgreSQL migration, fails, and provides the developer with the corresponding ClickHouse DDL. The developer must then manually copy this DDL into a migration file, get it reviewed, and ensure it is deployed *before* the source PostgreSQL migration is applied. This coordinated process ensures the ClickHouse tables are ready for the new schema before the data arrives, but it relies entirely on manual intervention.

---

Our solution must therefore be able to:
*   Consume `Relation` events from the Siphon NATS stream, which signal real-time schema changes in the source PostgreSQL database.
*   Parse these events to extract the new, authoritative schema for any given table, including column names and data types.
*   Automatically compare the incoming schema against the service's current, compiled-in schema definition to detect drift.
*   Trigger an automated workflow to generate the required code and configuration changes, creating a merge request to bring the service's schema back in sync.

## 3. Solution Requirements

#### 3.1. Automated Drift Detection and Enforcement
The system must automatically detect any mismatch between the schema defined in ClickHouse and the schema expected by the Knowledge Graph service. This detection is enforced by the automated Merge Request and review process, which prevents out-of-sync code from being deployed.

#### 3.2. Resilient and Uninterrupted Ingestion
The live data ingestion pipeline must be resilient to schema changes. It should not fail or stop when it encounters data with a new, unexpected schema. The indexer should safely ignore new or unknown columns until the service is explicitly updated to handle them.

#### 3.3. Automated Code Generation and Type Safety
To minimize manual effort and ensure correctness, changes in the data schema should automatically generate corresponding code changes (e.g., Rust structs, data access logic). This ensures that the application code remains type-safe and aligned with the actual data structures.

#### 3.4. Flexible and Cost-Effective Migration Strategies
The system must support different types of schema changes with appropriate migration strategies. Simple changes (e.g., adding a nullable column) should be handled with lightweight, zero-downtime updates. More complex, breaking changes (e.g., changing a data type) may require a full data re-index, but this must be a deliberate, controlled, and infrequent process.

#### 3.5. Clear and Auditable Change Management
The process for updating the schema must be transparent and auditable. Changes should be captured in version control (e.g., via automated Merge Requests) and reviewed by developers. There must be a clear record of when schema versions change in the production environment.

#### 4.1. Production Change Detection
1.  **Detection**: The indexer, as the primary consumer of the Siphon data stream, is the first point of detection for schema changes via Siphon's `Relation` events.
2.  **Persistence**: Upon detecting a new schema, the indexer's sole responsibility is to persist the new schema definition to a versioned file in a durable storage bucket (e.g., GCS/S3). This creates an immutable, auditable log of every schema version observed in production.

#### 4.2. Cron-Driven Schema Synchronization and Code Generation
1.  **Trigger**: A periodic cron job runs a "Schema Sync" task.
2.  **Drift Check**: The job fetches the latest schema from the storage bucket and compares it against the schema definition committed in the repository. The Siphon YAML configuration files act as an "allow-list" defining the authoritative scope of tables to check.
3.  **Code Generation**: If drift is detected, the job executes an `xtask` script to automatically generate updated Rust structs and other code.
4.  **Automated Merge Request**: The job commits the generated code to a new branch and opens a Merge Request. This allows a developer to review and approve the changes before they are merged and deployed, ensuring the indexer's structs are updated safely and explicitly.
5.  **Data Migration**: Any subsequent data migration or backfilling tasks should only run *after* this merge request is deployed, ensuring that the application code is always prepared for the data's schema.

#### 4.3. Resilient Ingestion during Synchronization
While the MR process is underway, the live production indexer continues to operate without interruption. It validates all incoming data against its *current*, compiled-in schema and safely ignores any new columns it doesn't recognize, preventing ingestion failures. This decouples production operations from the development workflow.

#### 4.4. Managing Migrations and Re-indexing
The system defers costly re-indexing operations and handles most changes gracefully through code generation.
*   **Low-Impact Changes (Add/Drop/Rename Column)**: These are handled seamlessly. The automated MR updates the code, and upon deployment, the new indexer version starts handling the change. Column renames are handled by updating the mapping within the generated code. These changes **do not** require a re-index.
*   **High-Impact Changes (e.g., Type Change)**: For changes that require a data backfill, the developer reviewing the automated MR adds a specific label (e.g., `re-index-required`). Post-merge automation detects this label and triggers a full re-indexing job, ensuring the graph is repopulated according to the new, breaking schema. This makes costly operations an explicit, developer-initiated action.
