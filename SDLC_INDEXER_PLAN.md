# SDLC Indexer Plan

## Overview

Jobs are submitted via `POST /jobs` API, which validates the namespace is enabled in the Data Lake and publishes a task to NATS. The indexer worker receives the task with `namespace_id`, `job_type`, and `date`, then indexes all entities in the ontology from the **Data Lake** (source) to the **Graph Database** (destination), following the traversal rules defined in `sdlc.yaml`.

## Architecture

```
┌──────────────┐     ┌─────────────┐     ┌──────────────┐     ┌─────────────────┐     ┌────────────────┐
│  Web API     │────▶│   NATS      │────▶│ Worker Pool  │────▶│  SDLC Indexer   │────▶│ Graph Database │
│  POST /jobs  │     │   Task      │     │ (10 workers) │     │                 │     │ (ClickHouse)   │
└──────┬───────┘     └─────────────┘     └──────────────┘     │  ┌───────────┐  │     └────────────────┘
       │                                                      │  │ Data Lake │  │
       │ validate                                             │  │(ClickHouse)│◀─┤
       └─────────────────────────────────────────────────────▶│  └───────────┘  │
                                                              └─────────────────┘
```

## Key Components

### 1. Connection Management

```go
type SDLCIndexer struct {
    lakePool  *sql.DB  // Data Lake (read-only)
    graphPool *sql.DB  // Graph DB (write)
    config    *SDLCConfig
}
```

**Rationale:**
- Separate connection pools for lake vs graph avoid cross-database deadlocks
- Use `sql.DB` pooling with `SetMaxOpenConns` / `SetMaxIdleConns` to limit concurrent connections
- Each worker gets its own connections from the pool (no shared state)

**Protocol:**
- Use ClickHouse **native protocol** (port 9000) instead of HTTP (port 8123)
- Native protocol is more efficient for bulk reads/writes and streaming
- DSN format: `clickhouse://user:password@host:9000/database`

### 2. Task Payload

```go
type SDLCJobType string

const (
    SDLCJobTypeInitial     SDLCJobType = "initial"
    SDLCJobTypeIncremental SDLCJobType = "incremental"
)

type SDLCPayload struct {
    NamespaceID int64       `json:"namespace_id"`
    JobType     SDLCJobType `json:"type"`
    Date        time.Time   `json:"date"`
}
```

- `initial`: Index all data up until the specified `date` (rendez-vous point)
- `incremental`: Index data between last indexed time and the specified `date`

Both modes use the `date` field as the upper bound timestamp.

### 3. Traversal Path & Organization ID

Every entity in the graph (except junction tables) stores two critical fields for data segregation:

- **`traversal_path`** (`String`): The full hierarchical path from top-level namespace to the entity's parent
- **`organization_id`** (`Int64`): The top-level namespace ID, extracted from `traversal_path`

#### Traversal Path Format

```
traversal_path = "top_level_ns_id/child_ns_id/.../parent_ns_id"
```

**Examples:**
- Namespace `300` under `200` under org `100`: `traversal_path = "100/200/300"`
- Project in namespace `300`: `traversal_path = "100/200/300"`
- Issue in that project: `traversal_path = "100/200/300"`

#### Extracting `organization_id`

The `organization_id` is always the **first segment** of `traversal_path`:

```sql
-- ClickHouse extraction
toInt64(splitByChar('/', traversal_path)[1]) AS organization_id
```

```go
// Go extraction
func extractOrganizationID(traversalPath string) int64 {
    parts := strings.Split(traversalPath, "/")
    orgID, _ := strconv.ParseInt(parts[0], 10, 64)
    return orgID
}
```

#### Purpose

These fields enable:
1. **Data segregation**: Filter all queries by `organization_id` for tenant isolation
2. **Hierarchical queries**: Use `traversal_path LIKE 'org/%'` to scope to a namespace subtree
3. **Fast lookups**: Given any entity, instantly know which organization it belongs to without joins

#### Lookup Mechanism

For entities that don't have `traversal_path` in the source Data Lake, the indexer JOINs through traversal tables defined in `sdlc.yaml`:

| Entity | Join Chain to Get `traversal_path` |
|--------|-----------------------------------|
| `namespaces` | Direct from `namespace_traversal_paths_mv` |
| `projects` | `namespace_id` → `namespace_traversal_paths_mv` |
| `issues` | `project_id` → `project_traversal_paths_mv` |
| `notes` | `project_id` → `project_traversal_paths_mv` |
| `milestones` | `project_id` OR `group_id` → respective traversal MV |
| `merge_requests` | `target_project_id` → `project_traversal_paths_mv` |
| `merge_request_assignees` | `merge_request_id` → `siphon_merge_requests` → `project_traversal_paths_mv` |
| `approvals` | `merge_request_id` → `siphon_merge_requests` → `project_traversal_paths_mv` |
| `issue_assignees` | `issue_id` → `siphon_issues` → `project_traversal_paths_mv` |

### 4. Traversal-Based Query Building

Each entity in `sdlc.yaml` defines how to filter to the namespace scope via a `traversal` path. **All entities are indexed in parallel** - no dependency ordering needed.

```yaml
# sdlc.yaml structure
entities:
  projects:
    traversal:
      - source: namespace      # Use the "namespace" traversal path
        key: namespace_id      # Join on this column

traversal:
  namespace:
    path:
      - table: namespace_traversal_paths_mv
        key: id
        value: traversal_path
```

**Query building from traversal config:**

For an entity with `traversal: [{source: X, key: Y}]`:
1. Look up the traversal path definition for source `X`
2. Build JOIN chain following the path tables
3. Filter by `traversal_path LIKE 'root_namespace/%'`

**Example: `merge_request_assignees`**
```sql
SELECT mra.*
FROM siphon_merge_request_assignees mra
JOIN siphon_merge_requests mr ON mra.merge_request_id = mr.id
JOIN project_traversal_paths_mv ptp ON mr.target_project_id = ptp.id
WHERE ptp.traversal_path LIKE '12345/%'   -- namespace scope
  AND mra._siphon_replicated_at <= ?      -- time bound
```

### 5. Entity Traversal Summary

| Entity | Traversal Source | Join Path |
|--------|-----------------|-----------|
| `users` | (none) | Index all - no filtering |
| `namespaces` | (none) | Direct filter on `traversal_path` |
| `projects` | `namespace` | → `namespace_traversal_paths_mv` |
| `issues` | `project` | → `project_traversal_paths_mv` |
| `merge_requests` | (custom) | MergeRequestTransformer handles |
| `notes` | `project` | → `project_traversal_paths_mv` |
| `milestones` | `project` OR `namespace` | → respective traversal MV |
| `issue_assignees` | `issue` | → (needs `issue` traversal path) |
| `merge_request_assignees` | `merge_request` | → `siphon_merge_requests` → `project_traversal_paths_mv` |
| `approvals` | `merge_request` | → `siphon_merge_requests` → `project_traversal_paths_mv` |

> **Note**: `issue_assignees` references `source: issue` but no `issue` traversal is defined. May need:
> ```yaml
> issue:
>   path:
>     - table: siphon_issues
>       key: id
>       value: project_id
>     - table: project_traversal_paths_mv
>       key: id
>       value: traversal_path
> ```

### 6. Transformer Interface

```go
type Transformer interface {
    Transform(ctx context.Context, row map[string]any) (map[string]any, error)
}

// SimpleTransformer: direct copy + adds traversal_path and organization_id from JOIN
// NamespaceTransformer: computes traversal_path from namespace hierarchy, extracts organization_id, joins siphon_namespace_details for description
// MergeRequestTransformer: joins metrics from multiple sources + traversal fields + joins siphon_merge_request_metrics for metrics
```

### 7. Batch Insert Strategy

```go
func (i *SDLCIndexer) batchInsert(ctx context.Context, table string, rows []map[string]any) error {
    // Use ClickHouse's INSERT ... VALUES with batch
    // ReplacingMergeTree handles deduplication automatically
    // No explicit transactions (ClickHouse doesn't support them for inserts)
}
```

### 8. Deadlock Prevention

- **No cross-table transactions**: Each batch insert is independent
- **Parallel entity processing**: All entities indexed concurrently, no ordering dependencies
- **Connection limits**: `SetMaxOpenConns(5)` per pool to prevent connection exhaustion
- **Read/Write separation**: Lake pool is read-only, Graph pool is write-only
- **Idempotent writes**: `ReplacingMergeTree` allows safe re-indexing

### 9. Error Handling & Retries

```go
type IndexingResult struct {
    Entity       string
    RowsIndexed  int64
    RowsFailed   int64
    Errors       []error
}
```

- Partial failures don't abort the entire task
- Failed batches are logged with row IDs for retry
- Task can be re-submitted to re-index (idempotent)

## File Structure

```
internal/
├── db/clickhouse/
│   ├── config.go            # Graph DB DSN builder (native protocol, CLICKHOUSE_GRAPH_*)
│   └── datalake.go          # Data Lake DSN builder (native protocol, CLICKHOUSE_LAKE_*) ✓
├── indexer/
│   ├── sdlc.go              # Main handler
│   ├── sdlc.yaml            # Config (existing)
│   ├── sdlc_config.go       # YAML config loader
│   ├── sdlc_payload.go      # Payload parsing/validation ✓
│   ├── transformer.go       # Transformer interface + implementations
│   ├── batch_writer.go      # Batch insert logic
│   └── query_builder.go     # Builds SELECT queries from traversal rules
└── webserver/endpoints/
    └── jobs.go              # POST /jobs API endpoint ✓
```

## Execution Flow

```
┌─────────────────────────────────────────────────────────────────────────────┐
│ Web API (POST /jobs)                                                        │
├─────────────────────────────────────────────────────────────────────────────┤
│ 1. Receive job request with type="sdlc" and payload                         │
│ 2. Validate namespace exists in Data Lake (siphon_knowledge_graph_enabled_  │
│    namespaces table)                                                        │
│ 3. Publish task to NATS (gkg.indexing.tasks.sdlc)                          │
│ 4. Return job_id to caller                                                  │
└─────────────────────────────────────────────────────────────────────────────┘
                                    │
                                    ▼
┌─────────────────────────────────────────────────────────────────────────────┐
│ Worker (Indexer)                                                            │
├─────────────────────────────────────────────────────────────────────────────┤
│ 1. Parse payload → extract namespace_id, job_type, date                     │
│ 2. Open lake/graph connections (from pools)                                 │
│ 3. Get namespace scope (root namespace traversal_path for filtering)        │
│ 4. Index ALL entities in parallel (no ordering needed):                     │
│    a. Build SELECT with JOINs from traversal config                         │
│    b. Add time bounds:                                                      │
│       - initial: WHERE _siphon_replicated_at <= date                        │
│       - incremental: WHERE _siphon_replicated_at > last_indexed             │
│                       AND _siphon_replicated_at <= date                     │
│    c. Filter by namespace scope (traversal_path LIKE ?)                     │
│    d. Stream rows in batches from Data Lake                                 │
│    e. Transform each row                                                    │
│    f. Batch INSERT into Graph DB                                            │
│ 5. Return success/failure with metrics                                      │
└─────────────────────────────────────────────────────────────────────────────┘
```

## Prerequisites

- [x] Data Lake ClickHouse connection config (`CLICKHOUSE_LAKE_*` env vars)
- [x] Graph DB ClickHouse connection config (`CLICKHOUSE_GRAPH_*` env vars)
- [x] Web API for job creation (`POST /jobs`)
- [x] NATS publish for task enqueueing
- [x] Payload validation (namespace enabled check)
- [ ] SDLC config loader (parse `sdlc.yaml`)
- [ ] Transformer implementations
- [ ] Batch writer with connection pooling
- [ ] Query builder for traversal rules
