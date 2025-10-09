# Namespace-Level Knowledge Graphs with Delta Lake

## Executive Summary

This document describes the architecture for building **namespace-level knowledge graphs** from GitLab's PostgreSQL tables. The system uses **Delta Lake** as a data lake for staging CDC events, then builds **Kuzu graph databases** per top-level namespace for efficient querying.

## Architecture Overview

```mermaid
flowchart TB
    subgraph "GitLab PostgreSQL"
        PG[(PostgreSQL)]
    end
    
    subgraph "Siphon CDC"
        S[Siphon Producer]
        NATS[NATS JetStream]
    end
    
    subgraph "Knowledge Graph Server"
        SL[Siphon Listener]
        GL[GitLab Lake Module]
        DW[Delta Lake Writer]
        W[Namespace Graph Worker]
        NI[Namespace Indexer]
    end
    
    subgraph "Storage Layer"
        DL[(Delta Lake<br/>Parquet + Transaction Log)]
        KG[(Kuzu Graphs<br/>namespace_9970/)]
    end
    
    PG -->|WAL Replication| S
    S -->|Publish Events| NATS
    NATS -->|Subscribe| SL
    SL -->|Route Events| GL
    GL -->|Transform & Write| DW
    DW -->|MERGE/DELETE| DL
    W -->|Query| DL
    W -->|DataFusion Stream| NI
    NI -->|Parquet Files| KG
    NI -->|COPY FROM| KG
```

## Subscribed Tables

The system now ingests the core namespace entities together with CI/CD and vulnerability-management domains. All tables are captured through Siphon logical replication and materialised as Delta tables.

#### Core Namespace Tables
| Table | Purpose | Primary Key | Delta Table |
|-------|---------|-------------|-------------|
| `users` | User entities | `id` | `users/` |
| `namespaces` | Group/namespace hierarchy | `id` | `namespaces/` |
| `projects` | Project metadata | `id` | `projects/` |
| `issues` | Issues and work items | `id` | `issues/` |
| `merge_requests` | Merge requests | `id` | `merge_requests/` |
| `merge_requests_closing_issues` | MR closes issue links | `id` | `merge_requests_closing_issues/` |
| `issue_links` | Issue-to-issue relationships | `id` | `issue_links/` |
| `notes` | Comments on issues/MRs | `id` | `notes/` |

#### CI/CD Tables
| Table | Purpose | Primary Key | Delta Table |
|-------|---------|-------------|-------------|
| `p_ci_pipelines` | Pipeline snapshots | `(id, partition_id)` | `p_ci_pipelines/` |
| `p_ci_stages` | Stage rows windowed by partition | `(id, partition_id)` | `p_ci_stages/` |
| `p_ci_builds` | CI jobs/builds | `(id, partition_id)` | `p_ci_builds/` |
| `p_ci_pipeline_variables` | Pipeline variables | `(id, partition_id)` | `p_ci_pipeline_variables/` |
| `p_ci_runner_machine_builds` | Job ↔ runner machine joins | `(build_id, runner_machine_id, partition_id)` | `p_ci_runner_machine_builds/` |
| `ci_running_builds` | Active job/runner assignments | `id` | `ci_running_builds/` |
| `ci_runners` | Runner inventory | `id` | `ci_runners/` |
| `ci_runner_machines` | Runner machine instances | `id` | `ci_runner_machines/` |
| `ci_runner_projects` | Runner-to-project scope | `id` | `ci_runner_projects/` |
| `ci_runner_namespaces` | Runner-to-namespace scope | `id` | `ci_runner_namespaces/` |
| `ci_pipeline_metadata` | Pipeline metadata extensions | `(pipeline_id, partition_id)` | `ci_pipeline_metadata/` |

#### Vulnerability Tables
| Table | Purpose | Primary Key | Delta Table |
|-------|---------|-------------|-------------|
| `vulnerabilities` | Vulnerability facts | `id` | `vulnerabilities/` |
| `vulnerability_occurrences` | Scanner findings | `id` | `vulnerability_occurrences/` |
| `vulnerability_scanners` | Scanner dimension | `id` | `vulnerability_scanners/` |
| `vulnerability_identifiers` | Identifier dimension (CVE/CWE, etc.) | `id` | `vulnerability_identifiers/` |
| `vulnerability_feedback` | User feedback (dismiss/issue/MR) | `id` | `vulnerability_feedback/` |
| `vulnerability_merge_request_links` | Vulnerability ↔ MR junction | `id` | `vulnerability_merge_request_links/` |
| `vulnerability_issue_links` | Vulnerability ↔ issue junction | `id` | `vulnerability_issue_links/` |


## Current Implementation

All integer-backed enums exposed by the CI and vulnerability exports are normalised to human-readable strings (for example pipeline status, runner type, vulnerability severity/state/report type, and feedback dismissal reason). This keeps the downstream Kùzu schema legible without requiring lookup tables.

### 1. Event Ingestion and Transformation

The `gitlab_lake` module processes Siphon events and writes them to Delta Lake:

```rust
// http-server-deployed/src/siphon_listener.rs
async fn handle_message(
    subject: &str,
    payload: &[u8],
    namespace_processor: Arc<Mutex<NamespaceGraphProcessor>>,
) -> Result<()> {
    let events: LogicalReplicationEvents = decode_protobuf(payload)?;
    
    match events.table.as_str() {
        "users" | "namespaces" | "projects" | "issues" | "merge_requests" 
        | "merge_requests_closing_issues" | "issue_links" | "notes" => {
            let mut proc = namespace_processor.lock().await;
            proc.process_events(&events).await?;
        }
        _ => {}
    }
    
    Ok(())
}
```

### 2. Delta Lake Storage Structure

Each entity type has its own Delta table at the root level:

```
$DELTA_LAKE_ROOT/
├── users/
│   ├── _delta_log/
│   │   ├── 00000000000000000000.json    # CREATE TABLE
│   │   ├── 00000000000000000001.json    # MERGE operation
│   │   └── 00000000000000000002.json    # DELETE operation
│   └── part-*.snappy.parquet
├── namespaces/
│   ├── _delta_log/
│   └── part-*.snappy.parquet
├── projects/
├── issues/
├── merge_requests/
├── merge_requests_closing_issues/
├── issue_links/
└── notes/
```

### 3. Delta Lake Operations

The current ingestion pipeline feeds each CDC micro-batch directly into `DeltaLakeWriter::apply_changes`, which materialises a single Arrow batch with:

- the primary key columns (`id`, etc.)
- an `op` flag that distinguishes UPSERTs from DELETEs
- nullable payload columns
- boolean `<column>_present` masks so sparse updates and `NULL` assignments remain unambiguous

The writer then issues one Delta `MERGE` per batch:

```rust
DeltaOps(table)
    .merge(source_df, "target.id = source.id")
    .with_source_alias("source")
    .with_target_alias("target")
    .when_matched_delete(|d| d.predicate("source.op = 'DELETE'"))?
    .when_matched_update(|mut u| {
        u = u.predicate("source.op != 'DELETE'");
        for column in spec.columns {
            let expr = format!(
                "CASE WHEN source.{col}_present THEN source.{col} ELSE target.{col} END",
                col = column.name,
            );
            u = u.update(column.name, expr);
        }
        u
    })?
    .when_not_matched_insert(|mut insert| {
        insert = insert.predicate("source.op != 'DELETE'");
        insert = insert.set(spec.primary_key, format!("source.{}", spec.primary_key));
        for column in spec.columns {
            insert = insert.set(column.name, format!("source.{}", column.name));
        }
        insert
    })?
    .await?;
```

A single transaction therefore handles sparse upserts and deletes without rebuilding a secondary “current” table.

### 4. Operation Examples

- **Insert** — an INSERT event arrives with all `<column>_present = true`. The `when_not_matched_insert` clause writes the new row.
- **Sparse update** — an UPDATE that only touches `title` sets `title_present = true` while leaving `description_present = false`. The CASE expression preserves the old description.
- **Delete** — a DELETE event sets `op = 'DELETE'`; the `when_matched_delete` branch removes the record.

### 5. Data Consistency

Delta Lake ensures data consistency through:

1. **No Duplicates**: MERGE operations use primary key matching
2. **Atomic Transactions**: Each operation commits to transaction log atomically
3. **Optimistic Locking**: Concurrent writes retry on conflict
4. **Time Travel**: Can query any historical version
5. **File Lifecycle**: Old files marked for removal, garbage collected later

## Intended Architecture

### Module Organization

The codebase will be organized into three main modules that handle distinct phases of the data pipeline:

```
crates/http-server-deployed/src/
├── gitlab_lake/               # Phase 1: Event ingestion and Delta Lake writes
│   ├── mod.rs
│   ├── events.rs
│   ├── delta_writer.rs
│   └── handlers/
├── namespace_graph/           # Phase 2: Graph building from Delta Lake
│   ├── mod.rs
│   ├── worker.rs
│   ├── indexer/
│   │   ├── ci.rs              # CI/CD extraction
│   │   ├── vulnerabilities.rs # Vulnerability extraction
│   │   ├── ...
│   └── builder.rs
└── siphon_listener.rs         # Event routing
```

The `gitlab_lake` module now covers the extended table set while still funnelling every micro-batch through a uniform MERGE pipeline. The `namespace_graph::indexer` sub-modules (`ci.rs` and `vulnerabilities.rs`) stream the Delta tables with DataFusion, materialise node/edge Parquet files, and expose their outputs through the main `GroupIndexData` manifest so that Kùzu imports can remain schema-driven.

### Architecture Diagram

```mermaid
graph LR
    A[PostgreSQL] -->|WAL| B[Siphon]
    B -->|NATS| C[Siphon Listener]
    C --> D[GitLab Lake]
    D --> E[Delta Lake]
    
    F[Worker] -->|Query| E
    F -->|Build| G[Namespace Indexer]
    G -->|Export| H[Temp Parquet]
    H -->|COPY FROM| I[Kuzu Graph]
    
    J[HTTP API] -->|Read| I
    
    style E fill:#f9f,stroke:#333
    style I fill:#9ff,stroke:#333
```

### Component: GitLab Lake

The **GitLab Lake** module serves as the transformation layer between raw Siphon CDC events and structured Delta Lake storage. When an event arrives from NATS, the lake module routes it to the appropriate table handler based on the table name. Each handler parses the event fields, constructs typed structs (like `IssueEvent` or `MergeRequestEvent`), and converts them to Arrow RecordBatches. The handler then calls the Delta Lake writer with either a batch of records to upsert or a list of IDs to delete.

The Delta Lake writer maintains one Delta table per entity type at the root level. Each handler converts a batch of CDC events into a single `RawChange` batch carrying the operation (`UPSERT`/`DELETE`), the payload columns, and a boolean mask indicating which columns are present. `apply_changes` then issues one Delta `MERGE`, so the table itself is always the latest snapshot—no secondary “current” materialisation is required.

**Event Flow Diagram**:
```mermaid
sequenceDiagram
    participant PG as PostgreSQL
    participant S as Siphon
    participant N as NATS
    participant H as Handler
    participant DW as Delta Writer
    participant DL as Delta Lake
    
    PG->>S: INSERT into issues
    S->>N: Publish event
    N->>H: Subscribe & receive
    H->>H: Parse & build RawChange batch
    H->>DW: apply_changes(batch)
    DW->>DL: MERGE (UPSERT/DELETE)
    DL-->>DW: Transaction committed
```

**Example Event Data**:
```json
{
  "table": "issues",
  "columns": ["id", "title", "namespace_id", "project_id", "state_id"],
  "events": [{
    "operation": "INSERT",
    "columnValues": [
      {"int64Value": 81},
      {"stringValue": "hello"},
      {"int64Value": 6},
      {"int64Value": 24},
      {"int16Value": 1}
    ]
  }]
}
```

This event is parsed into a `RawChange` batch before it reaches the writer:
```rust
RawChange::upsert(81)
    .set("title", Some(ColumnValue::String("hello".into())))
    .set("namespace_id", Some(ColumnValue::Int64(6)))
    .set("project_id", Some(ColumnValue::Int64(24)))
    .set("state_id", Some(ColumnValue::Int64(1)));
```

### Component: Delta Lake Writer

The Delta Lake writer consumes these batches, builds a single Arrow RecordBatch with nullable columns and `<column>_present` masks, and executes the MERGE described earlier. The table is therefore always the latest snapshot—no separate "current" materialisation step is required.

**Delta Lake Directory Structure**:
```
$DELTA_LAKE_ROOT/
├── issues/
│   ├── _delta_log/
│   │   ├── 00000000000000000000.json  (CREATE TABLE)
│   │   ├── 00000000000000000001.json  (MERGE: upsert batch)
│   │   └── 00000000000000000002.json  (MERGE: delete batch)
│   └── part-00001-abc123.snappy.parquet (current data)
```
### Component: Delta Lake Writer

The Delta Lake writer encapsulates all interactions with Delta Lake tables. For upsert operations, it converts the incoming data to Arrow RecordBatches (the native format for Delta Lake), then performs a merge operation using the entity's primary key as the join predicate. The merge has two branches: when a matching row is found, all fields are updated with the new values; when no match is found, a new row is inserted. This ensures the Delta table always contains the latest state of each entity without duplicates.

For delete operations, the writer constructs a predicate that matches the provided IDs and executes a Delta Lake delete operation. This physically removes the rows from the active dataset. Both operations write entries to the Delta transaction log, which provides ACID guarantees and enables features like time travel and concurrent writes.

**Delta Lake Directory Structure**:
```
$DELTA_LAKE_ROOT/
├── issues/
│   ├── _delta_log/
│   │   ├── 00000000000000000000.json  (CREATE TABLE)
│   │   ├── 00000000000000000001.json  (MERGE: insert)
│   │   ├── 00000000000000000002.json  (MERGE: update)
│   │   └── 00000000000000000003.json  (DELETE)
│   └── part-00001-abc123.snappy.parquet (current data)
│
├── merge_requests/
│   ├── _delta_log/
│   └── part-*.parquet
│
└── notes/
    ├── _delta_log/
    └── part-*.parquet
```

**MERGE Operation Visualization**:
```mermaid
graph TD
    A[Incoming Event] --> B{Primary Key Exists?}
    B -->|Yes| C[when_matched_update]
    B -->|No| D[when_not_matched_insert]
    C --> E[Update all fields]
    D --> F[Insert new row]
    E --> G[Write new Parquet file]
    F --> G
    G --> H[Update transaction log]
    H --> I[Mark old file for removal]
```

### Component: Namespace Graph Worker

The **Namespace Graph Worker** runs as a periodic background task that discovers all top-level namespaces and builds a Kuzu graph database for each one. The worker operates on a configurable interval (for example, every hour) and processes namespaces sequentially to avoid resource contention.

At the start of each cycle, the worker queries the Delta Lake `namespaces` table to discover all root namespaces. Root namespaces are identified by checking the `traversal_ids` array field: a namespace is a root if its `id` equals the first element of its `traversal_ids` array. This query uses DataFusion to efficiently scan the Delta table and extract the list of namespace IDs that need processing.

For each discovered namespace, the worker instantiates a Namespace Indexer with the namespace ID and delegates the actual graph building process. The worker logs progress and handles errors gracefully, ensuring that a failure in one namespace doesn't prevent processing of others. After all namespaces are processed, the worker sleeps for the configured interval before starting the next cycle.

**Example: Discovering Root Namespaces**:
```
Delta Lake Query:
  SELECT DISTINCT id FROM namespaces 
  WHERE traversal_ids[1] = id

Example Data in namespaces table:
  id=9970, traversal_ids=[9970]              ← Root (gitlab-org)
  id=1234, traversal_ids=[1234]              ← Root
  id=5678, traversal_ids=[9970, 5678]        ← Child of 9970
  id=9999, traversal_ids=[9970, 5678, 9999]  ← Grandchild

Query Result: [9970, 1234]
```

**Worker Cycle Diagram**:
```mermaid
graph TD
    A[Worker Wakes Up] --> B[Query namespaces table]
    B --> C{Root namespaces found?}
    C -->|Yes| D[For each namespace]
    D --> E[Create Indexer]
    E --> F[Build Graph]
    F --> G{More namespaces?}
    G -->|Yes| D
    G -->|No| H[Sleep for interval]
    H --> A
    C -->|No| H
```

### Component: Namespace Indexer

The **Namespace Indexer** is responsible for building a complete Kuzu graph database for a single top-level namespace. The indexer operates in three distinct phases: querying Delta Lake to extract namespace-scoped data, exporting that data to temporary Parquet files, and loading those files into a new Kuzu database.

**Indexer Pipeline Diagram**:
```mermaid
graph LR
    A[Delta Lake Tables] --> B[DataFusion Queries]
    B --> C[Filter by Namespace]
    C --> D[Stream to Parquet]
    D --> E[Kuzu COPY FROM]
    E --> F[Namespace Graph]
    
    style A fill:#f9f
    style D fill:#ff9
    style F fill:#9ff
```

#### Phase 1: Query Delta Lake with DataFusion

The indexer creates a DataFusion session context and registers all eight Delta tables (users, namespaces, projects, issues, merge_requests, merge_requests_closing_issues, issue_links, notes). DataFusion treats each Delta table as a queryable SQL table, with full support for joins, filters, aggregations, and other SQL operations.

The indexer then executes a series of SQL queries to extract data belonging to the target namespace. For entity tables like issues, the filter is straightforward: select rows where `namespace_id` matches the target. For projects, the query must account for the namespace hierarchy by checking if the project's namespace has the target namespace anywhere in its `traversal_ids` array. For merge requests, the filtering is based on the target project's namespace. For users, the query finds all users who have authored issues or merge requests within the target namespace.

DataFusion executes these queries using a streaming execution model. Rather than loading the entire Delta table into memory, DataFusion reads Parquet files in batches, applies predicates at the Parquet level (predicate pushdown), and streams results incrementally. This approach efficiently handles large namespaces that might have millions of issues or merge requests.

**Example: Filtering Issues by Namespace**:
```sql
-- Extract issues for namespace 9970 (gitlab-org)
SELECT id, title, description, project_id, author_id, state_id
FROM issues
WHERE namespace_id IN (
    SELECT id FROM namespaces 
    WHERE list_contains(traversal_ids, 9970) OR id = 9970
)
```

Given this data in Delta Lake:
```
issues table:
  id=81, title="Fix bug", namespace_id=6 (child of 9970)  ✓ Included
  id=82, title="Add feature", namespace_id=9970          ✓ Included  
  id=99, title="Other", namespace_id=1234                ✗ Excluded

namespaces table:
  id=6, traversal_ids=[9970, 6]     ← Child of 9970
  id=9970, traversal_ids=[9970]     ← Root namespace
  id=1234, traversal_ids=[1234]     ← Different root

Query returns: issues 81 and 82 (both in namespace 9970's hierarchy)
```

#### Phase 2: Export to Parquet Files

Each DataFusion query result (a DataFrame) is written directly to a Parquet file in a temporary directory. DataFusion's Parquet writer streams the data in batches, so even queries that return millions of rows complete without exhausting memory. The schema of each output Parquet file is designed to match the corresponding Kuzu node or relationship table schema exactly.

For node tables, the Parquet files contain all the fields needed to populate the Kuzu node. For relationship tables, the Parquet files contain `source_id` and `target_id` columns (and any relationship properties like `link_type` for issue links). The temporary directory will contain files like `issues.parquet`, `projects.parquet`, `issue_to_project_rel.parquet`, and `mr_closes_issue_rel.parquet`.

Relationship queries use joins across Delta tables to construct the edges. For example, the `MR_CLOSES_ISSUE` relationship query joins the `merge_requests_closing_issues` table with the `issues` table to ensure both the merge request and issue belong to the target namespace. The output is a two-column Parquet file with merge request IDs in the `source_id` column and issue IDs in the `target_id` column.

**Example: Extracting MR Closes Issue Relationships**:
```sql
SELECT 
    mrci.merge_request_id as source_id,
    mrci.issue_id as target_id
FROM merge_requests_closing_issues mrci
JOIN issues i ON mrci.issue_id = i.id
WHERE i.namespace_id = 9970
```

Given Delta Lake data:
```
merge_requests_closing_issues:
  id=1, merge_request_id=500, issue_id=81
  id=2, merge_request_id=501, issue_id=99

issues:
  id=81, namespace_id=9970  ✓
  id=99, namespace_id=1234  ✗

Output Parquet (mr_closes_issue_rel.parquet):
  source_id=500, target_id=81
```

Only relationships where both the MR and issue belong to namespace 9970 are included.

#### Phase 3: Build Kuzu Graph

With all data exported to Parquet files, the indexer creates a new Kuzu database in a temporary location (for example, `namespace_9970.tmp`). The indexer first creates the Kuzu schema by executing DDL statements to define all node tables (User, Namespace, Project, Issue, MergeRequest, Note) and relationship tables (AUTHORED_ISSUE, MR_CLOSES_ISSUE, ISSUE_RELATES_TO, etc.).

Once the schema is defined, the indexer uses Kuzu's `COPY FROM` command to bulk-load each Parquet file. The `COPY FROM` command is extremely efficient because it reads the Parquet files directly and inserts data in bulk transactions. For node tables, the command is simple: `COPY Issue FROM 'issues.parquet'`. For relationship tables, the command specifies which node tables the relationship connects: `COPY MR_CLOSES_ISSUE FROM 'mr_closes_issue_rel.parquet' (FROM=MergeRequest, TO=Issue)`.

After all data is loaded, the indexer closes the Kuzu database connections and performs an atomic rename operation to replace the previous namespace graph. If a graph already exists at the target path, it's moved to a backup location first, then the new graph is renamed into place. If the rename succeeds, the backup is deleted; if it fails, the backup is restored. This ensures queries never see a partially built or corrupted graph.

Finally, the indexer cleans up the temporary Parquet files to free disk space.

**Kuzu Schema Creation**:
```cypher
-- Node tables
CREATE NODE TABLE Issue(
    id INT64,
    title STRING,
    state_id INT16,
    namespace_id INT64,
    PRIMARY KEY(id)
);

CREATE NODE TABLE MergeRequest(
    id INT64,
    title STRING,
    target_project_id INT64,
    PRIMARY KEY(id)
);

-- Relationship tables
CREATE REL TABLE MR_CLOSES_ISSUE(
    FROM MergeRequest TO Issue, 
    MANY_MANY
);
```

**Bulk Loading**:
```cypher
-- Load nodes from Parquet
COPY Issue FROM '/tmp/namespace_9970/issues.parquet';
COPY MergeRequest FROM '/tmp/namespace_9970/merge_requests.parquet';

-- Load relationships with FROM/TO specification
COPY MR_CLOSES_ISSUE FROM '/tmp/namespace_9970/mr_closes_issue_rel.parquet'
    (FROM=MergeRequest, TO=Issue);
```

**Build Process Flow**:
```mermaid
sequenceDiagram
    participant I as Indexer
    participant DF as DataFusion
    participant P as Parquet Files
    participant K as Kuzu DB
    participant FS as Filesystem
    
    I->>DF: Register Delta tables
    I->>DF: Execute SQL queries
    DF->>P: Stream results to Parquet
    I->>K: Create schema (DDL)
    I->>K: COPY FROM Parquet files
    K->>K: Bulk load nodes & relationships
    I->>FS: Atomic rename (tmp → final)
    I->>P: Delete temp files
```

## Data Flow: Issue Lifecycle Example

This example traces a complete issue lifecycle through the system, from creation in PostgreSQL to representation in a namespace Kuzu graph.

### Step 1: Issue Created

When a user creates an issue in GitLab, PostgreSQL inserts a row into the `issues` table with an ID, title, namespace, project, and other metadata. Siphon's logical replication listener detects this insert through PostgreSQL's write-ahead log and publishes an event to the NATS subject `issues`.

The Knowledge Graph HTTP server's Siphon listener receives this event and routes it to the Issues handler in the GitLab Lake module. The handler parses the event fields into an `IssueEvent` struct, capturing the ID (81), title ("hello"), namespace ID (6), and other attributes. The handler converts this struct into an Arrow RecordBatch with the appropriate schema and calls the Delta Lake writer's `write_issues` method.

The Delta Lake writer loads the `issues` Delta table (creating it if it doesn't exist) and performs a MERGE operation. Since no row with `id=81` exists yet, the merge takes the `when_not_matched_insert` branch and creates a new row. This operation writes a transaction log entry recording the MERGE operation and the new Parquet file containing the issue data. At this point, the Delta Lake `issues` table contains exactly one row representing issue 81.

### Step 2: Issue Title Updated

Later, the user updates the issue's title to "hello - 123". PostgreSQL executes an UPDATE statement, which Siphon detects and publishes as an UPDATE event. The GitLab Lake handler processes this event identically to the insert: it parses the fields, creates an `IssueEvent` struct with the new title, converts it to a RecordBatch, and calls `write_issues`.

The Delta Lake writer performs another MERGE operation with the same predicate `target.id = source.id`. This time, a matching row is found (id=81 already exists), so the merge takes the `when_matched_update` branch. All fields in the existing row are updated with values from the source RecordBatch. Delta Lake creates a new Parquet file containing the updated row and marks the old file for removal in the transaction log.

The result is that the `issues` Delta table still contains exactly one row with `id=81`, but now with the updated title "hello - 123". There are no duplicates. The transaction log shows both an `add` entry for the new Parquet file and a `remove` entry for the old one, preserving the complete history of changes.

### Step 3: Note Added to Issue

When a user adds a comment to the issue, PostgreSQL inserts a row into the `notes` table with the comment text, noteable type ("Issue"), and noteable ID (81). Siphon publishes this to the `notes` subject, and the Notes handler in GitLab Lake processes it. The handler checks that the noteable type is "Issue" or "MergeRequest" (filtering out other note types like commit comments), then converts the event to a RecordBatch and writes it to the Delta Lake `notes` table via a MERGE operation. The note is now persisted in Delta Lake alongside the issue data.

### Step 4: Issue Deleted

When the user deletes the issue, PostgreSQL removes the row from the `issues` table. Siphon detects the DELETE operation and publishes an event with only the primary key (id=81) present. The Issues handler recognizes this as a delete operation, extracts the ID, and calls the Delta Lake writer's `delete_issues` method with the ID list.

The Delta Lake writer executes a DELETE operation with the predicate `id IN (81)`. Delta Lake identifies all Parquet files containing rows matching this predicate, creates new files without those rows, and marks the old files for removal. The transaction log records this as a DELETE operation. Now, queries against the `issues` Delta table return zero rows for id=81, as the issue has been physically removed from the active dataset.

### Step 5: Worker Builds Namespace Graph

Periodically (for example, every hour), the Namespace Graph Worker wakes up and begins a build cycle. The worker first queries the Delta Lake `namespaces` table using DataFusion to discover all top-level namespaces. This query looks for namespaces where the `id` field equals the first element of the `traversal_ids` array, indicating a root namespace. Let's say it discovers namespace 9970 (gitlab-org) among others.

For namespace 9970, the worker creates a Namespace Indexer instance and tells it to build the graph. The indexer opens a DataFusion context and registers all eight Delta tables as SQL tables. It then executes a query to find all issues in this namespace: `SELECT * FROM issues WHERE namespace_id IN (...)`. Since issue 81 was deleted in Step 4, this query returns zero rows. The indexer streams this empty result set to a Parquet file `issues.parquet` in a temporary directory.

The indexer runs similar queries for projects, merge requests, users, and other entities in the namespace, as well as relationship queries that join across tables. Each result is streamed to a separate Parquet file. Once all Parquet files are generated, the indexer creates a new Kuzu database in a temporary location (`namespace_9970.tmp`), defines the schema with node and relationship tables, and uses `COPY FROM` commands to bulk-load each Parquet file into Kuzu.

After loading completes, the indexer atomically renames the temporary database to replace the previous version (if one exists). The new Kuzu graph at `~/.gkg/graphs/namespace_9970/` now reflects the current state of Delta Lake, with zero issues since issue 81 was deleted. The HTTP server can immediately start serving queries against this updated graph.

### Data Flow Diagram

```
User Action → PostgreSQL → WAL → Siphon → NATS → GitLab Lake → Delta Lake
                                                                     ↓
                                                              (accumulates changes)
                                                                     ↓
                                         Worker → DataFusion Query → Parquet Export
                                                                     ↓
                                                         Kuzu COPY FROM → Graph DB
                                                                     ↓
                                                              HTTP Query API
```

## Transformation Pipeline

The transformation pipeline has three conceptually distinct stages that convert raw CDC events into queryable graph databases.

### Stage 1: Event Parsing

Each table handler implements an event parsing function that receives a batch of logical replication events from Siphon. The handler iterates through the events and examines the operation type (INSERT, UPDATE, or DELETE). For INSERT and UPDATE operations, the handler extracts field values from the event payload and constructs a typed struct. For DELETE operations, the handler extracts only the primary key since that's all that's needed to identify the row to remove.

The handler maintains two separate collections during processing: one for records to upsert (combining inserts and updates) and one for IDs to delete. Once all events in the batch are processed, the handler makes two calls to the Delta Lake writer: one for upserts if that collection is non-empty, and one for deletes if that collection is non-empty. This batching approach improves efficiency when processing multiple events of the same type.

**Pseudocode**:
```
for each event in batch:
    if operation is DELETE:
        extract primary_key
        add to delete_ids list
    else:  // INSERT or UPDATE
        parse all fields into typed struct
        add to upsert_records list

if upsert_records not empty:
    call writer.write_entities(upsert_records)

if delete_ids not empty:
    call writer.delete_entities(delete_ids)
```

### Stage 2: Arrow Conversion

Before data can be written to Delta Lake, it must be converted to Apache Arrow's RecordBatch format. The Delta Lake writer contains conversion functions for each entity type that take a list of structs and produce a RecordBatch with the appropriate schema.

The conversion process creates a separate Arrow array for each field in the schema. For example, the `id` field becomes an `Int64Array`, the `title` field becomes a `StringArray`, and so on. The arrays are then combined with a schema definition to create the RecordBatch. The schema specifies each column's name, data type, and nullability, ensuring type safety and proper serialization to Parquet format.

**Pseudocode**:
```
function convert_to_record_batch(entities):
    define schema with columns [id: Int64, title: String, ...]
    
    for each field in schema:
        create array from entity list:
            id_array = [entity1.id, entity2.id, ...]
            title_array = [entity1.title, entity2.title, ...]
    
    combine arrays into RecordBatch with schema
    return RecordBatch
```

### Stage 3: Delta Lake Operations

The Delta Lake writer provides two core operations: merge (for upserts) and delete. Both operations interact with Delta Lake's transaction log to ensure ACID properties.

For merge operations, the writer loads the target Delta table (or creates it if it doesn't exist), registers the source RecordBatch with DataFusion, and executes a merge query. The merge predicate matches rows based on the primary key: `target.id = source.id`. When a match is found, all fields are updated with source values. When no match is found, a new row is inserted with all source values. The merge operation atomically creates a new Parquet file and updates the transaction log, ensuring other concurrent readers see either the old state or the new state, never an inconsistent intermediate state.

For delete operations, the writer constructs a predicate listing all IDs to delete (`id IN (81, 82, 83)`) and executes a Delta Lake delete operation. Delta Lake scans existing Parquet files, creates new files excluding the deleted rows, and marks old files for removal in the transaction log. The deleted rows are immediately invisible to all queries, though the old Parquet files remain on disk until garbage collection runs.

**Pseudocode**:
```
function merge_to_delta(record_batch, primary_key):
    table = load_or_create_delta_table(table_path)
    source = register_batch_with_datafusion(record_batch)
    
    execute merge:
        match on: target.{primary_key} = source.{primary_key}
        when matched: update all fields
        when not matched: insert new row
    
    commit transaction log
    
function delete_from_delta(ids, primary_key):
    table = load_delta_table(table_path)
    predicate = "{primary_key} IN ({id_list})"
    
    execute delete with predicate
    commit transaction log
```

## DataFusion Streaming Queries

DataFusion plays a central role in the indexer by enabling efficient SQL queries over Delta Lake tables without loading entire datasets into memory.

### Namespace-Scoped Data Extraction

When the indexer needs to extract issues for a specific namespace, it executes a SQL query through DataFusion that filters the global `issues` Delta table by `namespace_id`. DataFusion reads the underlying Parquet files that make up the Delta table, applies the filter predicate at the Parquet level (predicate pushdown), and returns only the matching rows. This approach is efficient even when the global `issues` table contains 100 million rows, because DataFusion only reads and decodes the Parquet row groups that potentially contain matching data.

For projects, the filtering is more complex because it must account for namespace hierarchies. A project belongs to a namespace if its `namespace_id` is present in the target namespace's `traversal_ids` array or matches the target namespace directly. The DataFusion query uses a subquery to find all relevant namespace IDs, then filters projects by that set.

For merge requests, the filtering is based on the target project's namespace. The query joins the `merge_requests` table with the `projects` table to determine which merge requests target projects in the namespace. For users, the query finds distinct users who have authored any issues or merge requests in the namespace by using UNION queries across both tables.

**SQL Query Example**:
```sql
-- Extract issues for namespace 9970
SELECT id, title, description, project_id, author_id, state_id
FROM issues
WHERE namespace_id IN (
    SELECT id FROM namespaces 
    WHERE list_contains(traversal_ids, 9970) OR id = 9970
)
```

**Streaming Execution**:
```mermaid
graph TD
    A[Delta Table: 100M issues] --> B[Read Parquet Chunk 1]
    B --> C{namespace_id = 9970?}
    C -->|Yes| D[Write to output]
    C -->|No| E[Skip]
    D --> F[Read Parquet Chunk 2]
    E --> F
    F --> G[Continue...]
    
    style A fill:#f9f
    style D fill:#9f9
```

The streaming execution means DataFusion processes this query in batches: read a chunk of Parquet data, apply filters, write matching rows to output, then move to the next chunk. This keeps memory usage constant regardless of how many millions of issues match the filter.

### Relationship Extraction via Joins

Relationship queries join multiple Delta tables to construct the edges that will connect nodes in the Kuzu graph. For example, to build the `MR_CLOSES_ISSUE` relationship, DataFusion joins the `merge_requests_closing_issues` link table with both the `issues` and `merge_requests` tables. The query ensures that both the merge request and the issue belong to the target namespace, then selects the merge request ID as `source_id` and the issue ID as `target_id`.

Issue link relationships are extracted by querying the `issue_links` table and filtering by namespace. The query selects `source_id`, `target_id`, and `link_type`, which distinguishes between "relates_to" (0), "blocks" (1), and "is_blocked_by" (2) relationships.

**Relationship Query Example**:
```sql
-- Extract MR closes issue relationships for namespace 9970
SELECT 
    mrci.merge_request_id as source_id,
    mrci.issue_id as target_id
FROM merge_requests_closing_issues mrci
JOIN issues i ON mrci.issue_id = i.id
WHERE i.namespace_id = 9970
```

**Join Example**:
```
merge_requests_closing_issues table:
  id=1, merge_request_id=500, issue_id=81
  id=2, merge_request_id=501, issue_id=99
  id=3, merge_request_id=502, issue_id=82

issues table:
  id=81, namespace_id=9970  ✓
  id=82, namespace_id=9970  ✓
  id=99, namespace_id=1234  ✗

After JOIN + WHERE filter:
  source_id=500, target_id=81  ✓
  source_id=502, target_id=82  ✓
  (row with issue_id=99 excluded because wrong namespace)
```

### Streaming to Parquet

Each DataFusion query returns a DataFrame that can be streamed directly to a Parquet file using DataFusion's Parquet writer. The writer processes data in batches, so a query that returns 5 million issues will write them in chunks of (for example) 10,000 rows at a time. This streaming approach keeps memory usage constant regardless of result size.

The output Parquet files have schemas designed to match the Kuzu table schemas exactly. Node files contain all the fields for a Kuzu node. Relationship files contain just `source_id` and `target_id` columns (plus any relationship properties). This schema alignment allows Kuzu's `COPY FROM` command to load the files directly without additional transformation.

**Parquet Schema Example**:
```
issues.parquet:
  Schema: 
    - id: Int64 (required)
    - title: Utf8 (required)
    - description: Utf8 (optional)
    - namespace_id: Int64 (required)
    - project_id: Int64 (optional)
    - author_id: Int64 (optional)
    - state_id: Int16 (required)
  
  Data (3 rows):
    [81, "Fix bug", "Description...", 6, 24, 100, 1]
    [82, "Add feature", null, 9970, 25, 101, 1]
    [83, "Update docs", "New docs", 6, 24, 102, 2]

mr_closes_issue_rel.parquet:
  Schema:
    - source_id: Int64 (required)
    - target_id: Int64 (required)
  
  Data (2 rows):
    [500, 81]  # MR 500 closes Issue 81
    [502, 82]  # MR 502 closes Issue 82
```

## Kuzu Graph Construction

### Bulk Loading Pattern

The indexer follows the same bulk loading pattern used by the existing `database` crate for project graphs: create schema, then use `COPY FROM` to load Parquet files. This pattern is 10-100x faster than inserting nodes and relationships individually because Kuzu can parse and load entire Parquet files in bulk transactions.

**Performance Comparison**:
```
Loading 1 million issues:
  Individual INSERTs: ~300 seconds
  COPY FROM Parquet:  ~3 seconds
  
  100x speedup!
```

### Schema Creation and Bulk Loading

Before loading any data, the indexer creates the complete Kuzu schema with DDL statements. This includes six node tables (User, Namespace, Project, Issue, MergeRequest, Note) and relationship tables connecting them (AUTHORED_ISSUE, ISSUE_BELONGS_TO_PROJECT, MR_CLOSES_ISSUE, ISSUE_RELATES_TO, NOTE_ON_ISSUE, etc.). Each node table specifies its primary key, and each relationship table specifies its source and target node types plus cardinality (MANY_MANY, MANY_ONE, etc.).

Once the schema exists, the indexer executes `COPY FROM` commands for each Parquet file. For node tables, the command simply specifies the table name and file path. Kuzu reads the Parquet schema, validates it matches the table schema, and bulk-loads all rows. For relationship tables, the command includes `FROM` and `TO` clauses that tell Kuzu which node tables the relationship connects. Kuzu validates that the source and target IDs reference existing nodes, then creates the relationships.

**Complete Build Sequence**:
```cypher
-- 1. Create schema
CREATE NODE TABLE User(id INT64 PRIMARY KEY, username STRING, name STRING);
CREATE NODE TABLE Issue(id INT64 PRIMARY KEY, title STRING, state_id INT16);
CREATE REL TABLE AUTHORED_ISSUE(FROM User TO Issue, MANY_MANY);

-- 2. Load nodes
COPY User FROM '/tmp/namespace_9970/users.parquet';
COPY Issue FROM '/tmp/namespace_9970/issues.parquet';

-- 3. Load relationships
COPY AUTHORED_ISSUE FROM '/tmp/namespace_9970/authored_issue_rel.parquet' 
    (FROM=User, TO=Issue);
```

**Result**:
```
Kuzu Graph (namespace_9970):
  Nodes:
    User(100) ─┐
    User(101) ─┼─> Issue(81)
    User(102) ─┘   Issue(82)
  
  Relationships:
    User(100) ─[AUTHORED_ISSUE]→ Issue(81)
    User(101) ─[AUTHORED_ISSUE]→ Issue(82)
```

### Atomic Replacement

After all data is loaded, the indexer closes the Kuzu database to flush all writes. The database now exists as a directory tree with various internal files (catalog, node tables, relationship tables). The indexer performs an atomic rename to move this completed database from a temporary location to the final location. If a previous version of the namespace graph exists, it's backed up first, then the new version is renamed into place. On success, the backup is deleted. On failure, the backup is restored. This guarantees that the HTTP server always has access to a complete, consistent graph, never a partially-built one.

**Atomic Rename Flow**:
```mermaid
graph TD
    A[Build in namespace_9970.tmp] --> B{Previous version exists?}
    B -->|Yes| C[Rename to .backup]
    B -->|No| G[Rename tmp to final]
    C --> D[Rename tmp to final]
    D --> E{Rename success?}
    E -->|Yes| F[Delete .backup]
    E -->|No| H[Restore from .backup]
    G --> I[Done]
    F --> I
    H --> J[Rollback complete]
```

### Temporary File Cleanup

The indexer's final step is to delete all temporary Parquet files. These files served as the intermediary format between DataFusion's streaming query results and Kuzu's bulk loader, but once the Kuzu database is built, they're no longer needed. Deleting them frees up disk space, which is important when building graphs for hundreds of namespaces.

### Intermediary Parquet Structure

The temporary directory contains one Parquet file per node or relationship type:

```
/tmp/namespace_9970_build/
├── nodes/
│   ├── users.parquet
│   │   Schema: [id: Int64, username: Utf8, name: Utf8, ...]
│   │
│   ├── namespaces.parquet
│   │   Schema: [id: Int64, name: Utf8, path: Utf8, traversal_ids: List<Int64>, ...]
│   │
│   ├── projects.parquet
│   │   Schema: [id: Int64, name: Utf8, namespace_id: Int64, ...]
│   │
│   ├── issues.parquet
│   │   Schema: [id: Int64, title: Utf8, project_id: Int64, author_id: Int64, ...]
│   │
│   ├── merge_requests.parquet
│   │   Schema: [id: Int64, title: Utf8, target_project_id: Int64, ...]
│   │
│   └── notes.parquet
│       Schema: [id: Int64, note: Utf8, noteable_id: Int64, author_id: Int64, ...]
│
└── relationships/
    ├── authored_issue.parquet
    │   Schema: [source_id: Int64, target_id: Int64]  # User → Issue
    │
    ├── issue_to_project.parquet
    │   Schema: [source_id: Int64, target_id: Int64]  # Issue → Project
    │
    ├── mr_closes_issue.parquet
    │   Schema: [source_id: Int64, target_id: Int64]  # MR → Issue
    │
    ├── issue_links.parquet
    │   Schema: [source_id: Int64, target_id: Int64, link_type: Int16]
    │
    └── note_on_issue.parquet
        Schema: [source_id: Int64, target_id: Int64]  # Note → Issue
```

The temporary Parquet files mirror the structure used by the existing `database` crate: node files contain complete entity data with all fields, while relationship files contain just `source_id` and `target_id` columns (plus any relationship properties). This consistency across both project graphs and namespace graphs simplifies the codebase and makes the pattern easier to understand and maintain.

## Worker Architecture

The Namespace Graph Worker operates as an independent background task that runs continuously, rebuilding namespace graphs on a fixed schedule.

### Periodic Rebuild Cycle

The worker runs an infinite loop where each iteration performs a complete rebuild cycle for all top-level namespaces. At the start of each cycle, the worker queries the Delta Lake `namespaces` table to discover which namespaces are roots. This discovery query looks for namespaces where the `id` field equals the first element of the `traversal_ids` array, which GitLab uses to represent the namespace hierarchy path from root to leaf.

Once the list of root namespaces is obtained (for example, [9970, 1234, 5678]), the worker iterates through them sequentially. For each namespace, it creates a Namespace Indexer instance configured with the namespace ID, the Delta Lake root path, and the output path where the Kuzu graph should be written. The worker then calls the indexer's build method and waits for completion. If the build succeeds, the worker logs success and continues to the next namespace. If it fails, the worker logs the error but continues processing other namespaces rather than aborting the entire cycle.

After all namespaces have been processed, the worker logs the total cycle duration and enters a sleep state for the configured rebuild interval (for example, 1 hour). When the interval elapses, the worker wakes up and starts a new cycle. This pattern ensures all namespace graphs are regularly refreshed with the latest data from Delta Lake.

**Worker Loop (Pseudocode)**:
```
loop forever:
    start_time = now()
    
    namespace_ids = discover_root_namespaces_from_delta_lake()
    log "Found {count} namespaces to process"
    
    for each namespace_id in namespace_ids:
        try:
            indexer = create_namespace_indexer(namespace_id)
            indexer.build_graph()
            log "Success: namespace {id}"
        catch error:
            log "Failed: namespace {id}: {error}"
            continue  // Don't abort entire cycle
    
    elapsed = now() - start_time
    log "Cycle completed in {elapsed}, sleeping {interval}"
    sleep(interval)
```

### On-Demand Rebuild

In addition to periodic rebuilds, the worker can expose an API or handle messages that trigger on-demand rebuilds of specific namespaces. This is useful when a namespace needs immediate refresh (for example, after a large bulk operation) without waiting for the next periodic cycle. The on-demand rebuild follows the same logic as the periodic rebuild but targets only the specified namespace ID.

The temporary Parquet files mirror the structure used by the existing `database` crate: node files contain complete entity data with all fields, while relationship files contain just `source_id` and `target_id` columns (plus any relationship properties). This consistency across both project graphs and namespace graphs simplifies the codebase and makes the pattern easier to understand and maintain.

## Filesystem Output

### Storage Layout

Each top-level namespace gets its own Kuzu graph database stored as a directory on the filesystem. The output root directory contains one subdirectory per namespace, named by the namespace ID (for example, `namespace_9970` for gitlab-org). Inside each namespace directory, Kuzu maintains its internal structure with a catalog database and separate subdirectories for each node and relationship table.

The worker also maintains a metadata directory that stores JSON files recording build information for each namespace. These metadata files capture the timestamp of the last build, the Delta Lake version that was used as the source, node and relationship counts, and the build duration. This metadata is useful for monitoring, debugging, and determining when a namespace was last updated.

```
$OUTPUT_ROOT/
├── namespace_9970/              # gitlab-org graph
│   ├── .kuzu_version
│   ├── catalog.db
│   ├── User/
│   ├── Project/
│   ├── Issue/
│   ├── MergeRequest/
│   └── ...
│
├── namespace_1234/              # Another namespace
│
└── _build_metadata/
    └── namespace_9970.json      # Build info and statistics
```

**Example Metadata File**:
```json
{
  "namespace_id": 9970,
  "namespace_name": "gitlab-org",
  "last_build_timestamp": "2025-10-05T22:30:00Z",
  "build_duration_ms": 15420,
  "delta_versions": {
    "issues": 42,
    "merge_requests": 38,
    "notes": 156
  },
  "node_counts": {
    "User": 450,
    "Project": 1200,
    "Issue": 45000,
    "MergeRequest": 12000,
    "Note": 89000
  },
  "relationship_counts": {
    "AUTHORED_ISSUE": 45000,
    "MR_CLOSES_ISSUE": 8500,
    "ISSUE_RELATES_TO": 2300
  }
}
```

### Atomic Graph Replacement

The indexer builds each namespace graph in a temporary location first (for example, `namespace_9970.tmp`), then performs an atomic rename operation to move it to the final location. This approach ensures that the HTTP server never sees a partially built graph. While the new graph is being constructed, queries continue to use the previous version. Only after the build completes successfully does the indexer swap in the new version.

If a previous graph exists at the target path, the indexer first renames it to a backup location, then renames the new graph into place. If the rename succeeds, the backup is deleted. If the rename fails for any reason, the backup is restored, leaving the system in its previous consistent state. This transactional approach to graph replacement ensures high availability: queries are never blocked by graph builds, and there's no window where a graph is unavailable or corrupt.

**Atomic Replacement (Pseudocode)**:
```
function replace_graph_atomically(temp_graph, final_graph):
    if final_graph exists:
        rename final_graph to backup_graph
        
        try:
            rename temp_graph to final_graph
            delete backup_graph
        catch error:
            rename backup_graph to final_graph  // Rollback
            throw error
    else:
        rename temp_graph to final_graph
```

## Query Serving

### HTTP API Integration

The HTTP server exposes API endpoints that accept a namespace ID and a Cypher query. When a query request arrives, the server constructs the filesystem path to the namespace graph (for example, `~/.gkg/graphs/namespace_9970`), checks that the directory exists, and opens a Kuzu database connection. The server then executes the provided Cypher query and serializes the results to JSON for the HTTP response.

If the requested namespace graph doesn't exist yet (because the worker hasn't built it), the server returns an error indicating the graph is not available. Optionally, the server could trigger an on-demand build and wait for completion, or return a status endpoint where the client can poll for readiness.

### Query Patterns

Namespace graphs enable cross-project queries that weren't possible with project-scoped graphs. For example, finding all issues in a namespace, identifying the most active contributors, tracing MR-to-issue closure relationships, or discovering related issues through issue links. These queries operate entirely within the Kuzu graph without needing to access PostgreSQL or the GitLab API.

**Example Query Pattern**:
```cypher
-- Find issues closed by a specific MR
MATCH (mr:MergeRequest {id: 12345})-[:MR_CLOSES_ISSUE]->(i:Issue)
RETURN i.id, i.title, i.state_id

-- Find all issues blocking a specific issue
MATCH (blocker:Issue)-[:ISSUE_BLOCKS]->(blocked:Issue {id: 81})
RETURN blocker.id, blocker.title

-- Count issues per project in namespace
MATCH (i:Issue)-[:ISSUE_BELONGS_TO_PROJECT]->(p:Project)
RETURN p.id, p.name, count(i) as issue_count
ORDER BY issue_count DESC
```

## Comparison with Existing System

### Two Types of Knowledge Graphs

```mermaid
graph TB
    subgraph Project Graphs
        A[Git Repository] -->|Push Event| B[gitlab-code-parser]
        B --> C[Code Parquet Files]
        C --> D[Project Kuzu Graph]
        D --> E[Query: Find callers of method X]
    end
    
    subgraph Namespace Graphs
        F[PostgreSQL] -->|CDC Events| G[Siphon + Delta Lake]
        G --> H[DataFusion Query]
        H --> I[Metadata Parquet Files]
        I --> J[Namespace Kuzu Graph]
        J --> K[Query: MRs closing issue X]
    end
    
    style D fill:#9f9
    style J fill:#9ff
```

### Project Graphs (Code-Level)

The existing knowledge graph system builds **project graphs** from Git repositories:

| Aspect | Details |
|--------|---------|
| Input | Git repository (via Gitaly) |
| Trigger | Push events (~10/day per project) |
| Nodes | DirectoryNode, FileNode, DefinitionNode, ImportedSymbolNode |
| Relationships | FILE_DEFINES, CALLS, IMPORTS |
| Build Process | Parse code → Parquet → COPY FROM → Kuzu |
| Query Examples | "Find callers of method X", "Show file dependencies" |
| Graph Size | ~10 MB per project |
| Build Time | ~10 seconds |

### Namespace Graphs (Metadata-Level)

The new namespace graph system builds **namespace graphs** from GitLab metadata:

| Aspect | Details |
|--------|---------|
| Input | PostgreSQL tables (via Siphon CDC) |
| Trigger | Periodic worker (~hourly) |
| Nodes | User, Namespace, Project, Issue, MergeRequest, Note |
| Relationships | AUTHORED_ISSUE, MR_CLOSES_ISSUE, ISSUE_RELATES_TO |
| Build Process | CDC events → Delta Lake → DataFusion → Parquet → COPY FROM → Kuzu |
| Query Examples | "Issues closed by MR X", "Active contributors in namespace" |
| Graph Size | ~50 MB per namespace |
| Build Time | ~30 seconds |

### Shared Pattern: Parquet Intermediary

Both systems use the **Parquet intermediary pattern** where data flows through Parquet files before loading into Kuzu:

```
Project Graphs:
  Git → Parser → definitions.parquet → COPY DefinitionNode FROM 'definitions.parquet'

Namespace Graphs:
  PostgreSQL → Siphon → Delta Lake → DataFusion → issues.parquet → COPY Issue FROM 'issues.parquet'
```

This shared pattern provides type safety through Arrow schema validation, efficiency through bulk loading, debugging capability by inspecting Parquet files, and reusability since the same Parquet files can load multiple graph instances.

## Configuration

### Environment Variables

```bash
# Delta Lake storage location
export DELTA_LAKE_ROOT="${HOME}/.gkg/delta"  # or s3://bucket/delta

# Namespace graph output location
export NAMESPACE_GRAPH_ROOT="${HOME}/.gkg/graphs"

# Worker settings
export NAMESPACE_GRAPH_REBUILD_INTERVAL="3600"  # seconds (1 hour)

# Siphon connection
export NATS_URL="nats://localhost:4222"
export SIPHON_SUBJECTS="users,namespaces,projects,issues,merge_requests,merge_requests_closing_issues,issue_links,notes"
```

### Siphon Configuration

```yaml
# siphon/config.yml
table_mapping:
  - table: users
    schema: public
    subject: users
  - table: namespaces
    schema: public
    subject: namespaces
  - table: projects
    schema: public
    subject: projects
  - table: issues
    schema: public
    subject: issues
  - table: merge_requests
    schema: public
    subject: merge_requests
  - table: merge_requests_closing_issues
    schema: public
    subject: merge_requests_closing_issues
  - table: issue_links
    schema: public
    subject: issue_links
  - table: notes
    schema: public
    subject: notes
```

## Scale and Performance

### Data Volume

For a large GitLab instance:

| Metric | Project Graphs | Namespace Graphs |
|--------|---------------|------------------|
| Total graphs | ~50M projects | ~100K namespaces |
| Events/day | ~5M push events | ~400K CDC events |
| Avg graph size | 10 MB | 50 MB |
| Build time | 10 sec | 30 sec |
| Query latency | <10 ms | <50 ms |

### Storage Estimates

**Delta Lake** (per table):
- Issues: ~100M rows × 500 bytes = 50 GB (compressed ~10 GB)
- Merge Requests: ~50M rows × 400 bytes = 20 GB (compressed ~5 GB)
- Notes: ~500M rows × 300 bytes = 150 GB (compressed ~30 GB)
- Total Delta Lake: ~100 GB compressed

**Kuzu Graphs** (per namespace):
- Small namespace (< 10 projects): ~1 MB
- Medium namespace (< 100 projects): ~20 MB
- Large namespace (gitlab-org, 1000+ projects): ~200 MB
- Total for 100K namespaces: ~500 GB

### Performance Characteristics

**Delta Lake Operations**:
- MERGE (upsert): ~10 ms per row
- DELETE: ~5 ms per row
- Query (DataFusion): ~100 ms for 1M rows (with predicates)

**Namespace Build**:
- DataFusion query: ~5-10 seconds (large namespace)
- Parquet export: ~2-5 seconds
- Kuzu COPY FROM: ~5-10 seconds
- Total: ~15-30 seconds per large namespace

**Query Serving**:
- Graph open: ~50 ms (cached after first open)
- Simple query: <10 ms
- Complex traversal: <100 ms

## Delta Lake Transaction Log

### Transaction Log Structure

Each operation (MERGE, DELETE, CREATE TABLE) appends a JSON file to the `_delta_log/` directory with a sequentially numbered filename. These files form an immutable log that records every change to the table. Each log entry contains metadata about the operation (type, timestamp, parameters), metrics (rows inserted/updated/deleted), and file operations (which Parquet files were added or removed).

The transaction log enables several advanced features. First, it provides ACID semantics: readers always see a consistent snapshot of the data because they read the transaction log up to a specific version. Second, it enables time travel: by reading the log up to an earlier version number, queries can see historical states of the data. Third, it enables optimistic concurrency: multiple writers can attempt to append to the log simultaneously, and conflicts are detected and retried automatically.

### Time Travel Capabilities

Delta Lake supports querying data as it existed at any previous version. When loading a Delta table, the caller can specify a version number, and Delta Lake will reconstruct the dataset by reading only the Parquet files that were active at that version. This is useful for debugging (examining data before a problematic update), auditing (tracking who changed what and when), and recovery (rebuilding a graph from a known-good state).

**Time Travel Query (Pseudocode)**:
```
table = open_delta_table("~/.gkg/delta/issues", version=5)
query "SELECT * FROM issues WHERE id = 81"
// Returns issue as it existed at version 5, before recent updates
```

Use cases include investigating when an issue's title was changed, recovering from accidental bulk deletions, or comparing namespace states between two time points to identify what changed.

## Benefits

### Delta Lake as Data Lake

1. **Single Source of Truth**: All CDC events stored in one place
2. **Schema Evolution**: Add columns without breaking existing queries
3. **ACID Transactions**: Guaranteed consistency across operations
4. **Time Travel**: Query historical data at any version
5. **Efficient Storage**: Parquet compression reduces storage by 80%
6. **SQL Interface**: Query with standard SQL via DataFusion

### Decoupled Architecture

1. **GitLab Lake**: Event ingestion and Delta Lake writes (real-time)
2. **Worker**: Graph building (batch, periodic)
3. **HTTP Server**: Query serving (read-only, low latency)

Benefits:
- Event ingestion never blocks on graph building
- Graph building can run on different machines
- Query serving isolated from data processing
- Can replay events from Delta Lake transaction log

### Comparison with Direct Writes

**Alternative**: Write directly to Kuzu from Siphon events

```rust
// Direct approach (not used)
async fn handle_issue_event(&self, event: IssueEvent) -> Result<()> {
    let graph_path = format!("namespace_{}", event.namespace_id);
    let db = Database::new(&graph_path)?;
    let conn = Connection::new(&db)?;
    
    conn.query(&format!(
        "MERGE (i:Issue {{id: {}}}) SET i.title = '{}'",
        event.id, event.title
    ))?;
    
    Ok(())
}
```

**Problems with direct writes**:
- No historical data (can't query "what was the title yesterday?")
- No batch processing (inefficient for high event volume)
- No schema evolution (adding fields requires graph rebuild)
- No cross-namespace analytics (each graph isolated)
- Lock contention (multiple events updating same graph)

**Delta Lake approach solves all of these**:
- Full history via transaction log
- Efficient batch processing via MERGE
- Schema evolution via Parquet metadata
- Cross-namespace queries via DataFusion
- Optimistic locking handles concurrent writes

## Future Enhancements

### 1. Incremental Updates

Instead of rebuilding the entire namespace graph, the system could detect which entities changed since the last build and apply only those changes to the existing Kuzu graph. The metadata file would track the Delta Lake version used for the last build, and the indexer would query Delta Lake for changes between that version and the current version. Changed nodes would be updated with MERGE statements, and deleted nodes would be removed with DELETE statements. This incremental approach would reduce build times from 30 seconds to under 5 seconds for namespaces with few changes.

### 2. Partitioning Strategy

For very large namespaces or to improve query performance, Delta tables could be partitioned by namespace ID. Each partition would be stored in a separate subdirectory, and DataFusion would automatically prune partitions when executing queries. This means querying for namespace 9970's issues would only read files in the `namespace_id=9970/` directory, ignoring all other partitions. Partitioning also enables parallel builds: multiple workers could process different namespace partitions simultaneously.

**Partitioned Layout**:
```
delta/issues/
├── _delta_log/
├── namespace_id=9970/part-*.parquet
├── namespace_id=1234/part-*.parquet
└── namespace_id=5678/part-*.parquet
```

### 3. Materialized Views

Frequently-used aggregations (like issue counts per project or MR merge rates) could be precomputed and stored as separate Delta tables. The worker would refresh these materialized views periodically by running the aggregation queries and overwriting the view tables. Downstream consumers (dashboards, reports) could then query these views directly without recomputing aggregations, improving performance from seconds to milliseconds.

### 4. Cross-Namespace Relationships

When a merge request originates from a forked project in a different namespace but targets a project in the current namespace, the relationship crosses namespace boundaries. The system could handle this by storing the MR node in both namespace graphs (marked with an `external` flag in one of them) or by creating a special cross-namespace relationship type. Queries could then traverse these relationships to discover activity from external contributors.

## Summary

The namespace graph architecture provides:

1. **Durable Data Lake**: Delta Lake stores all CDC events with ACID guarantees
2. **Efficient Transformation**: DataFusion streams large result sets to Parquet
3. **Fast Graph Building**: Kuzu COPY FROM loads millions of rows in seconds
4. **Decoupled Processing**: Event ingestion, graph building, and query serving are independent
5. **Historical Queries**: Delta Lake transaction log enables time travel
6. **Scalable Storage**: Separate graph per namespace, 100K+ namespaces supported

**Key Pattern**: `CDC → Delta Lake → DataFusion → Parquet → COPY FROM → Kuzu → Query API`

This mirrors the existing project graph pattern while adding the data lake layer for metadata aggregation.
