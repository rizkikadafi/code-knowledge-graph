# Epic 1: Data Ingestion (Lake to Graph)

## 1. Summary

The Knowledge Graph must maintain per-namespace graph databases that accurately reflect the current state of GitLab's SDLC entities (namespaces, projects, issues, merge requests, and their relationships). The source of truth is a ClickHouse data lake populated from PostgreSQL via Siphon.

This document outlines the architecture for:
1. **Distributed ingestion** across multiple workers using lease-based coordination
2. **Initial population** of namespace graphs from ClickHouse snapshots
3. **Incremental synchronization** to detect and apply changes (inserts, updates, deletes)
4. **Deletion handling** strategy (soft vs. hard delete)

The ingestion system must handle out-of-order events, support concurrent processing of independent namespaces and provide fault tolerance.

## 2. Architectural Context

### 2.1. Architecture Overview

Our data ingestion pipeline is built on the following components:

*   **ClickHouse Data Lake:** The source of truth containing tables `siphon_namespaces`, `siphon_projects`, `siphon_issues`, `siphon_merge_requests`, `siphon_events`, etc. Changes are streamed from PostgreSQL through Siphon CDC into ClickHouse tables.
*   **GraphDB (Graph Database):** One graph database per top-level namespace. The specific graph database technology is TBD, but it must be suited for OLAP types of queries using openCypher and namespace isolation.
*   **NATS JetStream KV:** Provides distributed coordination for workers, last processed timestamp, and all the information necessary to distribute the work.

### 2.2. Core Principles

The architecture must respect the following principles:  

- **Namespace Isolation**: Each top-level namespace (`parent_id IS NULL`) gets its own GraphDB. For GitLab.com this will be done by logical separation.
- **Eventual consistency**: The system is to achieves eventual consistency by using conditional updates based on `_siphon_replicated_at` timestamps from ClickHouse, ensuring correct handling of out-of-order events, safe event replay and consistency during worker failover.
- **Deletion Strategy as a First-Class Concern**: Deletions or anonymization in the source database must be reflected in the graph. 

## 3. Ingestion Architecture

### 3.1. System Overview

```mermaid
flowchart TB
    subgraph Source[Data Lake]
        CH[(ClickHouse)]
        Tables[Tables: namespaces,<br/>projects, issues, MRs, etc.]
    end
    
    subgraph Orchestration[NATS JetStream KV]
        Leases[Namespace Leases<br/>kg/lease/namespace_id]
    end
    
    subgraph Workers[Ingestion Workers]
        W1[Worker 1<br/>Namespace 1]
        W2[Worker 2<br/>Namespace 2]
        WN[Worker N<br/>Namespace N]
    end
    
    subgraph Graph[Graph Databases]
        NS1[(Namespace 1<br/>GraphDB)]
        NS2[(Namespace 2<br/>GraphDB)]
        NSN[(Namespace N<br/>GraphDB)]
    end
    
    Cronjob[Cronjob:<br/>Get all namespaces to index] --> CH
    CH --> Tables
    Tables -->|Parquet files| W1 & W2 & WN
    
    W1 & W2 & WN <--> Leases
    
    W1 -->|MERGE| NS1
    W2 -->|MERGE| NS2
    WN -->|MERGE| NSN
```

### 3.2. Distributed Worker Assignment

The ingestion system uses a **lease-based coordination** to distribute work across workers while preventing concurrent writes to the same namespace.

#### Cronjob Triggers
A periodic cronjob queries ClickHouse for all top-level namespaces:

**All top-level namespaces:**
```sql
SELECT id FROM siphon_namespaces WHERE parent_id IS NULL
```

- **Requires initial snapshot ingestion:** A namespace requires initial snapshot ingestion if it does not have an entry in the GraphDB.
- **Requires incremental synchronization:** A namespace requires incremental synchronization if it has an entry in the GraphDB and it has not been updated since a certain amount of time.

#### Lease Acquisition
Each worker continuously attempts to acquire leases for namespaces assigned to it:

**NATS KV Key:** `kg/lease/<namespace_id>`  
**Value Structure:**
```json
{
  "worker_id": "worker-3",
  "started_at": "2025-10-29T10:00:00Z",
  "updated_at": "2025-10-29T10:05:23Z",
}
```
**TTL:** To vary based on the expected workload and the capacity of the worker.

Workers will use **atomic** operations to acquire and refresh the lease:
1. Attempt `KV.create()` for new leases (succeeds only if key doesn't exist)
2. Refresh via `KV.update()` with the last updated timestamp to indicate that the worker is still alive and processing the namespace.
3. If the lease is not refreshed within the TTL, another worker can claim the lease.

### 3.3. Initial Snapshot Ingestion

The initial population phase queries ClickHouse for a complete snapshot of all entities within a namespace and builds the graph from scratch.

#### Phase 1: Query & export to Parquet files
- Worker queries ClickHouse for all entities belonging to the assigned namespace
- Example queries:
  ```sql
  SELECT id, name, namespace_id, created_at, updated_at 
  FROM siphon_projects 
  WHERE namespace_id IN (SELECT id FROM namespaces WHERE top_level_namespace_id = ?)
  INTO OUTFILE '/namespace_<namespace_id>/projects.parquet'
  FORMAT Parquet;
  ```
- Transforms relational rows into graph primitives (nodes, edges)
- Exports to intermediate Parquet files for large datasets using OUTFILE directive.

#### Phase 2: Graph Construction
For each entity type, the worker generates Cypher statements:

**Example: Projects**
```cypher
MERGE (p:Project {id: $project_id})
ON CREATE SET
  p.name = $name,
  p.namespace_id = $namespace_id,
  p.created_at = $created_at,
  p.updated_at = $updated_at
```

**Example: Relationships (MR closes Issue)**
```cypher
MATCH (mr:MergeRequest {id: $mr_id})
MATCH (issue:Issue {id: $issue_id})
MERGE (mr)-[:CLOSES]->(issue)
```

#### Phase 3: Completion
After completing the indexing job for a namespace, the worker:
- Updates the namespace entity in the graph with the latest `updated_at` timestamp
- Clears the lease in NATS KV

### 3.4. Incremental Synchronization

After initial load, workers enter a continuous synchronization loop to apply changes from ClickHouse.

#### Reading Incremental Changes
Workers query ClickHouse for entities that changed since the last checkpoint:

**Timestamp-based incremental query:**
```sql
SELECT id, name, namespace_id, created_at, _siphon_replicated_at, _siphon_deleted
FROM siphon_projects
WHERE namespace_id IN (SELECT id FROM namespaces WHERE top_level_namespace_id = ?)
  AND _siphon_replicated_at > ?
ORDER BY _siphon_replicated_at ASC
INTO OUTFILE '/namespace_<namespace_id>/projects_incremental.parquet'
FORMAT Parquet;
```

**Deletion detection:**
Follow the soft deletion flag in ClickHouse (`_siphon_deleted = 1`) which set for all siphon tables.

#### Diff Algorithm
The worker processes incremental changes:

1. **New entities** (in ClickHouse, not in graph): Execute `MERGE` to insert
2. **Updated entities** (different `updated_at`): Conditional `MERGE` with timestamp guard
3. **Deleted entities** (flagged or missing): Apply deletion strategy (see Section 3.5)

**Idempotent MERGE with timestamp Guard:**
```cypher
MERGE (p:Project {id: $project_id})
ON CREATE SET
  p.name = $name,
  p.updated_at = $updated_at
ON MATCH SET
  p.name = CASE WHEN $updated_at > p.updated_at THEN $name ELSE p.name END,
  p.updated_at = CASE WHEN $updated_at > p.updated_at THEN $updated_at ELSE p.updated_at END
```

This ensures out-of-order events don't overwrite newer data with stale values.

### 3.5. Deletion Handling Strategy

**Critical Decision Point:** The system must define how deletions propagate from ClickHouse to the graph database.

#### Option 1: Soft Delete

**Mechanism:**  
Entities are marked with a `status = 'deleted'` property and optionally a `deleted_at` timestamp. Nodes and edges remain in the graph but are filtered from most queries.

**Implementation:**
```cypher
MATCH (p:Project {id: $project_id})
SET p.status = 'deleted', p.deleted_at = $deleted_at
```

**Query Pattern:**
```cypher
MATCH (p:Project)
WHERE p.status IS NULL OR p.status <> 'deleted'
RETURN p
```

**Pros:**
- Preserves complete data lineage and history
- Supports audit trails and compliance requirements
- Allows "undelete" operations

**Cons:**
- Graph database grows indefinitely
- All queries must filter by status (performance and complexity overhead)
- Storage costs increase over time

#### Option 2: Hard Delete

**Mechanism:**  
Entities are permanently removed from the graph using `DETACH DELETE`, which also removes all connected edges.

**Implementation:**
```cypher
MATCH (p:Project {id: $project_id})
DETACH DELETE p
```

**Pros:**
- Lean and production-optimized graph without cruft
- Simpler queries (no status filtering)
- Better query performance

**Cons:**
- No historical record
- Cannot restore accidentally deleted data

#### Recommendation

Use **hard delete** as the default for most entities. Since the Knowledge Grapf is going to be built for eventual consistency, if deleted entities are re-created, they can be re-created from the source data lake.