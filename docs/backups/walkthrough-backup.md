## 4. Scenario Walkthroughs

This section demonstrates how the ingestion system handles common operational scenarios.

### 4.1. Scenario: Initial Deployment and Bootstrap

**Context:**  
A new top-level namespace (ID: `42`) is created in GitLab. The cronjob detects it in the next run.

**Flow:**

1. **Cronjob Execution (T=0):**
   - Query: `SELECT id FROM namespaces WHERE parent_id IS NULL`
   - Result includes `namespace_id = 42`
   - Calculates: `42 % 8 = 2` → Worker 2 is responsible

2. **Worker 2 Attempts Lease (T=5s):**
   - Executes: `KV.create("kg/lease/42", {worker: "worker-2", ...})`
   - Success → Worker 2 owns the lease
   - Sets `last_processed_timestamp = null` (no prior checkpoint)

3. **Initial Snapshot Ingest (T=10s - T=5min):**
   - Worker 2 queries ClickHouse for all entities in namespace 42
   - Transforms rows → Cypher `MERGE` statements
   - Executes batches against GraphDB instance for namespace 42
   - Creates nodes: `Namespace`, `Project`, `Issue`, `MergeRequest`
   - Creates edges: `BELONGS_TO`, `CLOSES`, `RELATED`

4. **Checkpoint (T=5min):**
   - Updates: `last_processed_timestamp = 2025-10-29T10:05:00Z` (max updated_at from processed rows)
   - Updates: `heartbeat = 2025-10-29T10:05:00Z`
   - Records: `graph_db_size_bytes = 524288000` (500 MB)

5. **Continuous Sync:**
   - Worker 2 enters polling loop
   - Every 30-60 seconds: queries ClickHouse for changes since last_processed_timestamp, applies changes, checkpoints, refreshes heartbeat

---

### 4.2. Scenario: Worker Failure and Lease Takeover

**Context:**  
Worker 2 crashes while processing namespace 42. The lease has TTL=120 seconds.

**Flow:**

1. **Worker 2 Crashes (T=0):**
   - Last heartbeat: `2025-10-29T10:05:00Z`
   - Lease TTL expires at: `2025-10-29T10:07:00Z` (120 seconds later)

2. **Lease Expiration (T=2min):**
   - NATS KV automatically removes the expired lease key
   - Namespace 42 is now unassigned

3. **Worker 6 Detects Opportunity (T=2min 10s):**
   - Worker 6 is also responsible for `namespace_id % 8 = 2` (assuming multi-instance deployment)
   - Or Worker 2 restarts and reclaims its assignments
   - Executes: `KV.create("kg/lease/42", {worker: "worker-6", ...})`
   - Success → Worker 6 owns the lease

4. **Resume from Checkpoint (T=2min 15s):**
   - Worker 6 reads prior checkpoint: `last_processed_timestamp = 2025-10-29T10:05:00Z`
   - Resumes processing: queries ClickHouse for `updated_at > 2025-10-29T10:05:00Z`
   - No data loss; all events up to that timestamp were already applied

5. **Idempotency Ensures Safety:**
   - If Worker 2 partially processed some rows before crashing, re-applying them is safe
   - Cypher `MERGE` with timestamp guards prevents data corruption

---

### 4.3. Scenario: Handling Out-of-Order Events

**Context:**  
Events arrive out of order due to Siphon CDC processing multiple tables asynchronously. A project update (version 203) arrives before the namespace update (version 201).

**Flow:**

1. **Version 203 Arrives First (T=0):**
   ```json
   {
     "table": "projects",
     "operation": "update",
     "id": 789,
     "name": "New Project Name",
     "updated_at": "2025-10-29T11:00:00Z"
   }
   ```

2. **Worker Applies Update:**
   ```cypher
   MERGE (p:Project {id: 789})
   ON CREATE SET p.name = "New Project Name", p.updated_at = "2025-10-29T11:00:00Z"
   ON MATCH SET
     p.name = CASE WHEN "2025-10-29T11:00:00Z" > p.updated_at THEN "New Project Name" ELSE p.name END,
     p.updated_at = CASE WHEN "2025-10-29T11:00:00Z" > p.updated_at THEN "2025-10-29T11:00:00Z" ELSE p.updated_at END
   ```

3. **Version 201 Arrives Later (T=30s):**
   ```json
   {
     "table": "projects",
     "operation": "update",
     "id": 789,
     "name": "Old Project Name",
     "updated_at": "2025-10-29T10:55:00Z"
   }
   ```

4. **Conditional MERGE Rejects Stale Data:**
   - The `CASE WHEN "2025-10-29T10:55:00Z" > p.updated_at` evaluates to `false`
   - The project name remains "New Project Name"
   - No corruption occurs

---

### 4.4. Scenario: Deletion Propagation (Hard Delete Example)

**Context:**  
A project (ID: 123) is deleted in GitLab. Siphon propagates this to ClickHouse as a `DELETE` or soft delete flag.

**Flow:**

1. **ClickHouse Event (T=0):**
   ```json
   {
     "operation": "delete",
     "table": "projects",
     "id": 123,
     "deleted_at": "2025-10-29T11:00:00Z"
   }
   ```
   Or the row is marked with `is_deleted = 1` in ClickHouse.

2. **Worker Detects Deletion (T=10s):**
   - Queries ClickHouse: `SELECT id FROM projects WHERE is_deleted = 1 AND deleted_at > ?`
   - Or diffs against previous snapshot: `Project 123` exists in graph but not in current ClickHouse active set

3. **Execute Hard Delete (T=15s):**
   ```cypher
   MATCH (p:Project {id: 123})
   DETACH DELETE p
   ```
   - GraphDB removes the `Project` node
   - All relationships (`:BELONGS_TO`, `:CLOSES`, etc.) are also deleted via `DETACH`

4. **Handle Orphaned Edges (T=20s):**
   - If an `Issue` or `MergeRequest` referenced `Project 123`, those edges are already removed
   - If those entities no longer have valid projects, they may need cleanup
   - Option: Implement cascade rules (e.g., "delete issues when project deleted")
   - Option: Leave issues intact but mark as orphaned (requires soft delete hybrid)

---

### 4.5. Scenario: Rebalancing Workers Due to Capacity

**Context:**  
Namespace 42 grows from 500 MB to 50 GB. Worker 2's disk is 80% full. The system needs to rebalance.

**Flow:**

1. **Capacity Monitoring (T=0):**
   - Worker 2 reports: `graph_db_size_bytes = 53687091200` (50 GB)
   - Monitoring system detects: Worker 2 disk utilization > 80%

2. **Admin Triggers Rebalance (T=1min):**
   - Option A: Provision additional disk for Worker 2
   - Option B: Migrate namespace 42 to Worker 10 (which has capacity)

3. **Migration Process (Option B):**
   - Stop Worker 2's lease refresh for namespace 42 (TTL expires)
   - Backup/export GraphDB instance for namespace 42
   - Restore GraphDB instance on Worker 10's storage
   - Worker 10 acquires lease: `KV.create("kg/lease/42", {worker: "worker-10", ...})`
   - Worker 10 resumes from `last_processed_timestamp`

4. **Resume Processing (T=10min):**
   - Worker 10 picks up where Worker 2 left off
   - No data loss; checkpoint was preserved in NATS KV

