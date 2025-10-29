# Epic 2: Data Model Architecture

## 1. Problem Statement

The Knowledge Graph's data model must be robust and adaptable to schema changes in the upstream GitLab database. The source of truth for the GraphDB is a ClickHouse data lake, which is populated from PostgreSQL via Siphon. The Siphon CDC process does not propagate schema migration events, only row-level changes. Therefore, the graph indexing service is responsible for detecting and handling schema evolution as it appears in ClickHouse.

This document outlines the architecture for managing and synchronizing the schema between the ClickHouse data lake and our downstream GraphDB.

## 2. Guiding Principles & Precedent

### 2.1. Architectural Precedent: The Data Insights Model

Our proposed schema management strategy is modeled after the process used by the Data Insights team to maintain schema parity between PostgreSQL and ClickHouse. This existing, proven model includes:
*   **Rails Migrations:** Schema changes for ClickHouse are managed via standard Rails migration files.
*   **Generator Tooling:** A Rails generator (`siphon_generator.rb`) bootstraps ClickHouse table definitions from their PostgreSQL counterparts.
*   **CI Enforcement:** A CI job detects schema drift. If a developer modifies a PostgreSQL table replicated by Siphon without creating a corresponding ClickHouse migration, the pipeline fails.
*   **Synchronized Deployments:** Migrations are executed in pre- and post-deployment phases, ensuring the ClickHouse schema is updated in lockstep with the application and PostgreSQL schema.

Our approach will adapt this model for the ClickHouse-to-GraphDB synchronization.

### 2.2. Core Principle: Flexible Data Population

The architecture must support a spectrum of data population strategies, configurable via the schema manifest. This allows us to balance query performance, storage costs, and indexing complexity. The strategies range from:
*   **Minimalism:** The GraphDB stores only the graph **structure** (nodes, relationships) and essential metadata for traversals and authorization. It is the leanest and fastest model.
*   **Hybrid Model:** A balanced approach where the GraphDB stores structural data plus a subset of frequently filtered or accessed properties.
*   **Full Replica:** The GraphDB stores a near-complete replica of the ingested ClickHouse tables. This provides the most powerful querying capabilities directly within the graph but increases storage and indexing overhead.

The **Data Lake (ClickHouse)** always remains the ultimate source of truth and is responsible for "hydrating" any graph query result with rich content not stored in the graph.

## 3. Schema Synchronization Architecture

The strategy is centered around a declarative manifest, code generation, and CI enforcement to ensure the GraphDB schema never drifts from its source in ClickHouse.

```mermaid
flowchart TD
    upstreamChange["Upstream Change in ClickHouse Schema"] --> driftCheck{"CI Job: Schema Drift Check"};
    driftCheck -->|Mismatch| failDrift["Fail Build: Manifest is out of date"];
    driftCheck -->|Match| passDrift["Build Passes"];

    subgraph "Developer Workflow for Schema Update"
        updateManifest["Update schema.yml manifest"] --> runCodegen["Run cargo xtask generate-schema"];
        runCodegen --> commitChanges["Commit schema.yml + generated_schema.rs"];
    end

    commitChanges --> codegenCheck{"CI Job: Codegen Verification"};
    codegenCheck -->|Mismatch| failCodegen["Fail Build: Generated code is stale"];
    codegenCheck -->|Match| merge["Merge & Deploy"];
    
    merge --> detectNewSchema["Indexer detects new schema version"];
    detectNewSchema --> triggerReindex["Triggers Full Re-index of GraphDB"];
```

### 3.1. Declarative Manifest

A YAML manifest will define the subset of the ClickHouse schema that the Knowledge Graph consumes. This file is the single source of truth for which tables and columns are ingested and how they map to the graph model.

### 3.2. Automated Code Generation

An `xtask` build script will read the manifest and auto-generate the necessary Rust data structures and data-fetching logic. This eliminates manual updates to the schema-related code and prevents inconsistencies.

### 3.3. CI Enforcement

CI pipelines will enforce the schema synchronization workflow:
1.  **Schema Drift Check:** The CI will compare the manifest against the actual schema of the ClickHouse database. Any mismatch will fail the build, forcing the developer to update the manifest.
2.  **Codegen Verification:** The CI will verify that the generated Rust code is in sync with the manifest via a checksum, ensuring the `xtask` was run before committing.

### 3.4. Handling Schema Migrations

The primary migration strategy is a **full, automated re-index** of the affected graphs upon detection of a schema change. Here is how common scenarios are handled:

#### Scenario: Added Column
1.  **Detection:** The "Schema Drift Check" CI job fails because a new column exists in ClickHouse that is not in the manifest.
2.  **Action:** The developer updates the manifest to include the new column. They also decide, based on the chosen data population strategy, whether this column should be a property in the GraphDB.
3.  **Execution:** After the developer runs the `xtask` and commits the changes, the deployment proceeds. The indexer, now aware of the new column, will include it in subsequent batch exports. A full re-index will populate this new property in the GraphDB (with `null` values for historical data until a backfill is performed, if necessary).

#### Scenario: Dropped Column
1.  **Detection:** A CI check (or monitoring) detects that a column in the manifest no longer exists in ClickHouse.
2.  **Action:** The developer removes the column from the manifest.
3.  **Execution:** The `xtask` regenerates the code without the column. Upon deployment, a full re-index of the GraphDBs will remove the corresponding property from all nodes and edges.

#### Scenario: Renamed Column
1.  **Detection:** This appears as a simultaneous "dropped column" and "added column". GitLab's safe migration practice is to add the new column, backfill it, and then drop the old one in a later release.
2.  **Action:** The manifest will be updated to support both column names temporarily, potentially with a directive: `rename: { from: old_name, to: new_name }`.
3.  **Execution:** The `xtask` generates code that can coalesce data from both the old and new columns during a transition period. The indexer logic populates the GraphDB with the new property name. After the backfill is complete and the old column is dropped upstream, the `rename` directive and old column name are removed from the manifest in a subsequent change. A re-index finalizes the transition.
