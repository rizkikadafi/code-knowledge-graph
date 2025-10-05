# Namespace-Level Knowledge Graphs with Delta Lake Staging

## Executive Summary

This document outlines how to extend the Siphon-based Knowledge Graph architecture to support **namespace-level graphs** that aggregate data from issues, merge requests, commits, and other resources. Uses Delta Lake (delta-rs) as a staging layer before building namespace Kuzu databases.

## Research Findings

### 1. Siphon Event Streaming for Issues/MRs

#### Database Table Structures

**Issues Table**:
```sql
CREATE TABLE issues (
    id bigint NOT NULL,
    title character varying,
    author_id bigint,
    project_id bigint,          -- Links to project
    created_at timestamp without time zone,
    updated_at timestamp without time zone,
    description text,
    milestone_id bigint,
    iid integer,
    state_id smallint,
    ...
);
```

**Merge Requests Table**:
```sql
CREATE TABLE merge_requests (
    id bigint NOT NULL,
    target_branch character varying NOT NULL,
    source_branch character varying NOT NULL,
    source_project_id bigint,
    target_project_id bigint NOT NULL,  -- Links to project
    author_id bigint,
    assignee_id bigint,
    title character varying,
    created_at timestamp without time zone,
    updated_at timestamp without time zone,
    state_id smallint,
    ...
);
```

#### Siphon Configuration

To stream these tables, add to Siphon config:

```yaml
# siphon/config.yml
table_mapping:
  - table: projects
    schema: public
    subject: projects
  
  - table: namespaces
    schema: public
    subject: namespaces
  
  - table: issues
    schema: public
    subject: issues
  
  - table: merge_requests
    schema: public
    subject: merge_requests
  
  - table: push_event_payloads
    schema: public
    subject: push_event_payloads
```

Grant permissions:
```sql
GRANT SELECT ON public.issues TO siphon;
GRANT SELECT ON public.merge_requests TO siphon;

ALTER PUBLICATION siphon_publication_main_1 
  ADD TABLE public.issues,
  ADD TABLE public.merge_requests;
```

**Event Flow**:
```
1. User creates issue in project gitlab-org/gitlab
2. INSERT INTO issues (project_id=123, ...)
3. PostgreSQL WAL → Siphon Producer
4. Siphon publishes to NATS: gkg_siphon_stream.issues
5. Indexer receives event, extracts project_id
6. Looks up namespace hierarchy
7. Stages data in Delta Lake
8. Rebuilds namespace graph
```

### 2. Looking Up Top-Level Namespace

#### The Hierarchy Problem

Issues and MRs only have `project_id`, not `namespace_id` directly. Need to traverse:

```
Issue (id: 999)
  └─ project_id: 123
      └─ Project (id: 123)
          └─ namespace_id: 456 (project namespace)
              └─ Namespace (id: 456, parent_id: 789)
                  └─ Namespace (id: 789, parent_id: NULL) ← ROOT
```

#### Solution 1: Using Existing Siphon Tables

We already subscribe to `projects` and `namespaces` tables. Cache this hierarchy:

```rust
pub struct NamespaceHierarchyCache {
    kv: jetstream::kv::Store,
}

impl NamespaceHierarchyCache {
    // Called when we receive a 'projects' Siphon event
    async fn handle_project_event(&self, event: ProjectEvent) -> Result<()> {
        let project_id = event.id;
        let namespace_id = event.namespace_id;
        
        // Look up namespace in our cache
        let root_namespace_id = self.get_root_namespace(namespace_id).await?;
        
        // Store mapping in KV
        self.kv.put(
            format!("project_to_root.{}", project_id),
            root_namespace_id.to_string().into()
        ).await?;
        
        Ok(())
    }
    
    // Called when we receive a 'namespaces' Siphon event
    async fn handle_namespace_event(&self, event: NamespaceEvent) -> Result<()> {
        let namespace_id = event.id;
        let traversal_ids = event.traversal_ids; // Array like [123, 456, 789]
        
        // Root namespace is first element in traversal_ids
        let root_namespace_id = traversal_ids.first().unwrap_or(&namespace_id);
        
        // Store in KV
        self.kv.put(
            format!("namespace_root.{}", namespace_id),
            root_namespace_id.to_string().into()
        ).await?;
        
        Ok(())
    }
    
    // Look up root namespace for a project
    pub async fn get_root_for_project(&self, project_id: u64) -> Result<u64> {
        let entry = self.kv.get(format!("project_to_root.{}", project_id)).await?;
        let root_id = String::from_utf8(entry.value.to_vec())?.parse()?;
        Ok(root_id)
    }
}
```

#### Solution 2: Query GitLab API

For events without cached hierarchy:

```rust
async fn get_root_namespace_from_gitlab(
    &self,
    project_id: u64
) -> Result<u64> {
    let url = format!(
        "{}/api/v4/projects/{}",
        self.gitlab_base_url,
        project_id
    );
    
    let response: ProjectResponse = self.http_client
        .get(&url)
        .header("Authorization", format!("Bearer {}", self.api_token))
        .send()
        .await?
        .json()
        .await?;
    
    // API returns namespace with traversal_ids
    Ok(response.namespace.root_ancestor_id)
}
```

#### Solution 3: Denormalized Column (Best for Scale)

Add `root_namespace_id` to Siphon tables in ClickHouse:

```sql
CREATE TABLE siphon_issues (
    id Int64,
    project_id Int64,
    root_namespace_id Int64,  -- Denormalized for fast lookup
    title String,
    author_id Nullable(Int64),
    created_at DateTime64(6, 'UTC'),
    ...
)
```

This would require a database migration in GitLab to add the column, but then Siphon automatically includes it in events.

**Recommended**: Solution 1 (cache from existing Siphon streams) for initial implementation.

### 3. Delta Lake as Staging Layer

#### Why Delta Lake?

Before building a namespace graph, we want to:
1. **Collect events over time** (e.g., batch 1 hour of changes)
2. **Handle updates** (issue state changes, MR merges)
3. **Maintain history** (time-travel queries)
4. **Schema evolution** (add columns without breaking)
5. **Atomic commits** (all-or-nothing updates)

Delta Lake provides all of this with Parquet files + transaction log.

#### delta-rs Integration

Add to `Cargo.toml`:
```toml
[dependencies]
deltalake = { version = "0.17", features = ["datafusion"] }
parquet = "51.0"
arrow = "51.0"
```

#### Architecture

```rust
use deltalake::{DeltaTable, DeltaOps, DeltaTableBuilder};
use deltalake::operations::create::CreateBuilder;
use arrow::record_batch::RecordBatch;
use arrow::array::{Int64Array, StringArray};

pub struct NamespaceGraphStaging {
    delta_root: PathBuf,  // /data/delta_staging
    kv: jetstream::kv::Store,
}

impl NamespaceGraphStaging {
    pub async fn handle_issue_event(&self, event: IssueEvent) -> Result<()> {
        // Step 1: Get root namespace
        let root_ns_id = self.hierarchy_cache.get_root_for_project(event.project_id).await?;
        
        // Step 2: Append to Delta table for this namespace
        let delta_path = self.delta_root.join(format!("namespace_{}", root_ns_id));
        
        let table = DeltaTableBuilder::from_uri(&delta_path)
            .load()
            .await
            .or_else(|_| self.create_namespace_delta_table(&delta_path, root_ns_id).await)?;
        
        // Step 3: Create Arrow RecordBatch
        let batch = self.issue_to_record_batch(&event)?;
        
        // Step 4: Append to Delta table
        DeltaOps(table)
            .write(vec![batch])
            .await?;
        
        // Step 5: Check if we should rebuild graph
        self.check_rebuild_threshold(root_ns_id).await?;
        
        Ok(())
    }
    
    async fn create_namespace_delta_table(
        &self,
        path: &Path,
        namespace_id: u64
    ) -> Result<DeltaTable> {
        // Create Delta table with schema
        let table = CreateBuilder::new()
            .with_location(path.to_string_lossy())
            .with_columns(vec![
                // Issue columns
                ColumnBuilder::new("issue_id", "bigint").build()?,
                ColumnBuilder::new("issue_title", "string").build()?,
                ColumnBuilder::new("issue_author_id", "bigint").nullable(true).build()?,
                ColumnBuilder::new("issue_state", "string").build()?,
                ColumnBuilder::new("issue_created_at", "timestamp").build()?,
                
                // MR columns
                ColumnBuilder::new("mr_id", "bigint").nullable(true).build()?,
                ColumnBuilder::new("mr_title", "string").nullable(true).build()?,
                ColumnBuilder::new("mr_source_branch", "string").nullable(true).build()?,
                ColumnBuilder::new("mr_target_branch", "string").nullable(true).build()?,
                ColumnBuilder::new("mr_state", "string").nullable(true).build()?,
                
                // Metadata
                ColumnBuilder::new("project_id", "bigint").build()?,
                ColumnBuilder::new("root_namespace_id", "bigint").build()?,
                ColumnBuilder::new("event_type", "string").build()?,  // "issue", "mr", "commit"
                ColumnBuilder::new("event_timestamp", "timestamp").build()?,
            ])
            .await?;
        
        Ok(table)
    }
    
    fn issue_to_record_batch(&self, event: &IssueEvent) -> Result<RecordBatch> {
        let schema = self.get_schema();
        
        let issue_ids = Int64Array::from(vec![event.id as i64]);
        let titles = StringArray::from(vec![event.title.as_str()]);
        let author_ids = Int64Array::from(vec![event.author_id.map(|id| id as i64)]);
        // ... more columns ...
        
        RecordBatch::try_new(
            schema,
            vec![
                Arc::new(issue_ids),
                Arc::new(titles),
                Arc::new(author_ids),
                // ... more arrays ...
            ]
        )
    }
    
    async fn check_rebuild_threshold(&self, namespace_id: u64) -> Result<()> {
        // Check if enough changes accumulated to rebuild graph
        let key = format!("namespace_staging.{}.event_count", namespace_id);
        
        let current_count: i64 = match self.kv.get(&key).await {
            Ok(entry) => String::from_utf8(entry.value.to_vec())?.parse()?,
            Err(_) => 0,
        };
        
        let new_count = current_count + 1;
        self.kv.put(key.clone(), new_count.to_string().into()).await?;
        
        // Rebuild graph every 100 events OR every 1 hour
        let last_rebuild_key = format!("namespace_staging.{}.last_rebuild", namespace_id);
        let last_rebuild: i64 = match self.kv.get(&last_rebuild_key).await {
            Ok(entry) => String::from_utf8(entry.value.to_vec())?.parse()?,
            Err(_) => 0,
        };
        
        let now = chrono::Utc::now().timestamp();
        let age_seconds = now - last_rebuild;
        
        if new_count >= 100 || age_seconds >= 3600 {
            info!("Triggering namespace graph rebuild for {}", namespace_id);
            self.rebuild_namespace_graph(namespace_id).await?;
            
            // Reset counters
            self.kv.put(key, "0".into()).await?;
            self.kv.put(last_rebuild_key, now.to_string().into()).await?;
        }
        
        Ok(())
    }
}
```

#### Building Namespace Graph from Delta Table

```rust
async fn rebuild_namespace_graph(&self, namespace_id: u64) -> Result<()> {
    info!("Rebuilding namespace graph for {}", namespace_id);
    
    // Step 1: Read from Delta table
    let delta_path = self.delta_root.join(format!("namespace_{}", namespace_id));
    let table = DeltaTableBuilder::from_uri(&delta_path).load().await?;
    
    // Step 2: Query with DataFusion
    let ctx = SessionContext::new();
    ctx.register_table("events", Arc::new(table))?;
    
    let issues_df = ctx.sql(
        "SELECT issue_id, issue_title, issue_author_id, project_id, issue_created_at 
         FROM events 
         WHERE event_type = 'issue' AND issue_id IS NOT NULL"
    ).await?;
    
    let mrs_df = ctx.sql(
        "SELECT mr_id, mr_title, mr_source_branch, mr_target_branch, project_id
         FROM events
         WHERE event_type = 'mr' AND mr_id IS NOT NULL"
    ).await?;
    
    // Step 3: Build graph in temporary location
    let temp_graph_path = self.data_root.join(format!("namespace_{}_temp", namespace_id));
    let kuzu_db = kuzudb::Database::new(&temp_graph_path, kuzudb::SystemConfig::default())?;
    let conn = kuzudb::Connection::new(&kuzu_db)?;
    
    // Create schema
    conn.query("CREATE NODE TABLE Issue(id INT64, title STRING, author_id INT64, project_id INT64, PRIMARY KEY(id))")?;
    conn.query("CREATE NODE TABLE MergeRequest(id INT64, title STRING, source_branch STRING, PRIMARY KEY(id))")?;
    conn.query("CREATE REL TABLE CLOSES(FROM MergeRequest TO Issue)")?;
    
    // Step 4: Insert data from Arrow batches
    let issues = issues_df.collect().await?;
    for batch in issues {
        self.insert_issues_batch(&conn, batch)?;
    }
    
    let mrs = mrs_df.collect().await?;
    for batch in mrs {
        self.insert_mrs_batch(&conn, batch)?;
    }
    
    // Step 5: Atomically replace old graph
    drop(conn);
    drop(kuzu_db);
    
    let final_path = self.data_root.join(format!("namespace_{}", namespace_id));
    if final_path.exists() {
        tokio::fs::remove_dir_all(&final_path).await?;
    }
    tokio::fs::rename(&temp_graph_path, &final_path).await?;
    
    info!("Namespace graph {} rebuilt successfully", namespace_id);
    Ok(())
}
```

### 4. Complete Architecture

```mermaid
graph TB
    subgraph "GitLab PostgreSQL"
        ISSUES[issues table]
        MRS[merge_requests table]
        PROJECTS[projects table]
        NAMESPACES[namespaces table]
    end
    
    subgraph "Siphon CDC"
        Siphon[Siphon Producer]
        NATS[NATS JetStream]
    end
    
    subgraph "KG Indexer Pod"
        Consumer[NATS Consumer]
        HierarchyCache[Namespace Cache]
        DeltaWriter[Delta Lake Writer]
        GraphBuilder[Kuzu Graph Builder]
    end
    
    subgraph "Storage"
        DeltaLake[(Delta Lake<br/>Parquet Files)]
        KuzuDB[(Kuzu DB<br/>namespace_123/)]
    end
    
    ISSUES -->|WAL| Siphon
    MRS -->|WAL| Siphon
    PROJECTS -->|WAL| Siphon
    NAMESPACES -->|WAL| Siphon
    
    Siphon --> NATS
    NATS -->|issues, mrs| Consumer
    NATS -->|projects| HierarchyCache
    NATS -->|namespaces| HierarchyCache
    
    Consumer -->|project_id| HierarchyCache
    HierarchyCache -->|root_namespace_id| DeltaWriter
    
    DeltaWriter -->|Append events| DeltaLake
    
    DeltaWriter -.->|Every 100 events or 1hr| GraphBuilder
    GraphBuilder -->|Read Parquet| DeltaLake
    GraphBuilder -->|Build graph| KuzuDB
```

## Implementation Plan

### Phase 1: Hierarchy Cache (Week 1)

Build the namespace hierarchy cache from existing Siphon streams:

```rust
pub struct NamespaceHierarchyCache {
    kv: jetstream::kv::Store,
    projects: Arc<RwLock<HashMap<u64, u64>>>,      // project_id → root_namespace_id
    namespaces: Arc<RwLock<HashMap<u64, u64>>>,    // namespace_id → root_namespace_id
}

impl NamespaceHierarchyCache {
    pub async fn start_sync(&self) -> Result<()> {
        let nats = async_nats::connect(&self.nats_url).await?;
        
        // Subscribe to projects and namespaces tables
        tokio::spawn(self.clone().sync_projects(nats.clone()));
        tokio::spawn(self.clone().sync_namespaces(nats.clone()));
        
        Ok(())
    }
    
    async fn sync_projects(&self, client: Client) {
        let mut sub = client.subscribe("gkg_siphon_stream.projects").await.unwrap();
        
        while let Some(msg) = sub.next().await {
            let events = self.decode_siphon_message(&msg.payload).unwrap();
            
            for event in events.events {
                let project_id = extract_field(&event, "id", &events.columns);
                let namespace_id = extract_field(&event, "namespace_id", &events.columns);
                
                // Look up root namespace
                let root_ns_id = self.get_root_namespace(namespace_id).await.unwrap();
                
                // Cache it
                self.projects.write().await.insert(project_id, root_ns_id);
                
                // Store in KV for persistence
                self.kv.put(
                    format!("project_to_root.{}", project_id),
                    root_ns_id.to_string().into()
                ).await.unwrap();
            }
        }
    }
    
    async fn sync_namespaces(&self, client: Client) {
        let mut sub = client.subscribe("gkg_siphon_stream.namespaces").await.unwrap();
        
        while let Some(msg) = sub.next().await {
            let events = self.decode_siphon_message(&msg.payload).unwrap();
            
            for event in events.events {
                let namespace_id = extract_field(&event, "id", &events.columns);
                let traversal_ids_str = extract_field(&event, "traversal_ids", &events.columns);
                
                // traversal_ids is array like "{123,456,789}"
                // First element is root
                let root_ns_id = parse_pg_array(&traversal_ids_str)
                    .first()
                    .copied()
                    .unwrap_or(namespace_id);
                
                // Cache it
                self.namespaces.write().await.insert(namespace_id, root_ns_id);
                
                // Store in KV
                self.kv.put(
                    format!("namespace_root.{}", namespace_id),
                    root_ns_id.to_string().into()
                ).await.unwrap();
            }
        }
    }
    
    pub async fn get_root_for_project(&self, project_id: u64) -> Result<u64> {
        // Try in-memory cache first
        if let Some(root_id) = self.projects.read().await.get(&project_id) {
            return Ok(*root_id);
        }
        
        // Fall back to KV
        let entry = self.kv.get(format!("project_to_root.{}", project_id)).await?;
        let root_id = String::from_utf8(entry.value.to_vec())?.parse()?;
        
        // Update cache
        self.projects.write().await.insert(project_id, root_id);
        
        Ok(root_id)
    }
}
```

### Phase 2: Delta Lake Staging (Week 2-3)

```rust
pub struct DeltaLakeStaging {
    delta_root: PathBuf,
    hierarchy_cache: Arc<NamespaceHierarchyCache>,
}

impl DeltaLakeStaging {
    pub async fn handle_issue_event(&self, event: IssueEvent) -> Result<()> {
        let root_ns_id = self.hierarchy_cache.get_root_for_project(event.project_id).await?;
        
        let delta_path = self.delta_root.join(format!("namespace_{}", root_ns_id)).join("issues");
        
        // Initialize or load table
        let table = match DeltaTableBuilder::from_uri(&delta_path).load().await {
            Ok(t) => t,
            Err(_) => self.create_issues_table(&delta_path).await?,
        };
        
        // Convert to Arrow RecordBatch
        let batch = RecordBatch::try_from_iter(vec![
            ("id", Arc::new(Int64Array::from(vec![event.id as i64])) as ArrayRef),
            ("title", Arc::new(StringArray::from(vec![event.title.as_str()])) as ArrayRef),
            ("author_id", Arc::new(Int64Array::from(vec![event.author_id.map(|i| i as i64)])) as ArrayRef),
            ("project_id", Arc::new(Int64Array::from(vec![event.project_id as i64])) as ArrayRef),
            ("state", Arc::new(StringArray::from(vec![event.state.as_str()])) as ArrayRef),
            ("created_at", Arc::new(TimestampArray::from(vec![event.created_at])) as ArrayRef),
            ("updated_at", Arc::new(TimestampArray::from(vec![event.updated_at])) as ArrayRef),
        ])?;
        
        // Write to Delta Lake (handles UPSERT via merge)
        DeltaOps(table)
            .write(vec![batch])
            .with_save_mode(SaveMode::Append)
            .await?;
        
        Ok(())
    }
    
    pub async fn handle_mr_event(&self, event: MergeRequestEvent) -> Result<()> {
        let root_ns_id = self.hierarchy_cache
            .get_root_for_project(event.target_project_id)
            .await?;
        
        let delta_path = self.delta_root
            .join(format!("namespace_{}", root_ns_id))
            .join("merge_requests");
        
        // Similar to issues...
        let table = self.get_or_create_mrs_table(&delta_path).await?;
        let batch = self.mr_to_record_batch(&event)?;
        
        DeltaOps(table)
            .write(vec![batch])
            .with_save_mode(SaveMode::Append)
            .await?;
        
        Ok(())
    }
}
```

### Phase 3: Graph Rebuilding (Week 4)

```rust
pub struct NamespaceGraphBuilder {
    delta_staging: Arc<DeltaLakeStaging>,
    data_root: PathBuf,
}

impl NamespaceGraphBuilder {
    pub async fn rebuild_namespace_graph(&self, namespace_id: u64) -> Result<()> {
        info!("Building namespace graph for {}", namespace_id);
        
        // Step 1: Query Delta Lake with DataFusion
        let ctx = SessionContext::new();
        
        let issues_path = self.delta_staging.delta_root
            .join(format!("namespace_{}", namespace_id))
            .join("issues");
        let issues_table = deltalake::open_table(&issues_path).await?;
        ctx.register_table("issues", Arc::new(issues_table))?;
        
        let mrs_path = self.delta_staging.delta_root
            .join(format!("namespace_{}", namespace_id))
            .join("merge_requests");
        let mrs_table = deltalake::open_table(&mrs_path).await?;
        ctx.register_table("merge_requests", Arc::new(mrs_table))?;
        
        // Step 2: Run analytical queries
        let issue_stats = ctx.sql(
            "SELECT project_id, COUNT(*) as issue_count 
             FROM issues 
             WHERE state = 'opened' 
             GROUP BY project_id"
        ).await?;
        
        let mr_stats = ctx.sql(
            "SELECT target_project_id as project_id, COUNT(*) as mr_count
             FROM merge_requests
             WHERE state = 'opened'
             GROUP BY target_project_id"
        ).await?;
        
        // Step 3: Build Kuzu graph
        let temp_graph = self.data_root.join(format!("namespace_{}_temp", namespace_id));
        let db = kuzudb::Database::new(&temp_graph, Default::default())?;
        let conn = kuzudb::Connection::new(&db)?;
        
        // Create schema
        conn.query("CREATE NODE TABLE Project(id INT64, issue_count INT64, mr_count INT64, PRIMARY KEY(id))")?;
        conn.query("CREATE NODE TABLE Issue(id INT64, title STRING, author_id INT64, state STRING, PRIMARY KEY(id))")?;
        conn.query("CREATE NODE TABLE MergeRequest(id INT64, title STRING, state STRING, PRIMARY KEY(id))")?;
        conn.query("CREATE REL TABLE BELONGS_TO(FROM Issue TO Project)")?;
        conn.query("CREATE REL TABLE TARGETS(FROM MergeRequest TO Project)")?;
        conn.query("CREATE REL TABLE CLOSES(FROM MergeRequest TO Issue)")?;
        
        // Step 4: Insert data
        let issues = issue_stats.collect().await?;
        for batch in issues {
            self.insert_projects_from_issues(&conn, batch)?;
        }
        
        // ... more insertions ...
        
        // Step 5: Atomically replace
        drop(conn);
        drop(db);
        
        let final_path = self.data_root.join(format!("namespace_{}", namespace_id));
        if final_path.exists() {
            tokio::fs::remove_dir_all(&final_path).await?;
        }
        tokio::fs::rename(&temp_graph, &final_path).await?;
        
        info!("Namespace graph {} ready", namespace_id);
        Ok(())
    }
}
```

## Data Flow

```
1. User creates issue #123 in project gitlab-org/gitlab
   ↓
2. INSERT INTO issues (id=123, project_id=278964, ...)
   ↓
3. Siphon CDC → NATS: gkg_siphon_stream.issues
   ↓
4. Indexer receives event (via consumer group)
   ↓
5. Lookup: project 278964 → namespace 9970 → root_namespace 9970
   ↓
6. Append to Delta Lake: /data/delta_staging/namespace_9970/issues/
   ↓
7. Check threshold: 87 events accumulated (< 100, wait)
   ↓
   ... 13 more issue events ...
   ↓
8. Threshold reached: 100 events
   ↓
9. Rebuild graph:
   a. Query Delta Lake (SQL over Parquet)
   b. Build Kuzu graph in temp location
   c. Atomically replace old graph
   ↓
10. Webserver now serves queries with new data
```

## Benefits of Delta Lake Staging

1. **Incremental Updates**: Append-only writes, no need to rewrite entire table
2. **ACID Guarantees**: Transaction log ensures consistency
3. **Time Travel**: Can query historical state: `table.load_version(42)`
4. **Schema Evolution**: Add columns without breaking
5. **Efficient Queries**: SQL over Parquet (DataFusion) for analytics
6. **Compression**: Parquet files are compact
7. **Batch Processing**: Accumulate events, build graph once per hour

## Comparison: Project vs Namespace Graphs

| Aspect | Project Graphs | Namespace Graphs |
|--------|---------------|------------------|
| **Trigger** | Push events (code changes) | Issues/MRs/commits (metadata changes) |
| **Update Frequency** | Every push (~10/day per project) | Batched (every 100 events or 1hr) |
| **Data Source** | Gitaly (Git repository) | Delta Lake (CDC events) |
| **Size** | ~10MB for gitlab/gitlab | ~50MB for gitlab-org namespace |
| **Rebuild Time** | 10 seconds (parser) | 30 seconds (DataFusion + Kuzu) |
| **Storage Pattern** | One DB per project | One DB per root namespace |
| **Query Pattern** | Code navigation | Cross-project analytics |

## Storage Estimation

**Namespace-level graphs** (for gitlab-org with 100 projects):
- Delta Lake staging: ~1GB Parquet files (compressed)
- Kuzu DB: ~50MB graph database
- Total per namespace: ~1.05GB

**For 1000 root namespaces**: ~1TB storage

## Configuration

```yaml
# Environment variables
DELTA_LAKE_ROOT=/data/delta_staging
NAMESPACE_GRAPH_REBUILD_THRESHOLD=100
NAMESPACE_GRAPH_REBUILD_INTERVAL=3600  # 1 hour

# Siphon config additions
table_mapping:
  - table: issues
    schema: public
    subject: issues
  - table: merge_requests
    schema: public
    subject: merge_requests
```

## Delta Lake Persistence Across Pods

### Can Delta Lake Be Shared?

**Yes!** Delta Lake is just files on disk:
- **Parquet files**: Data files in columnar format
- **Transaction log**: `_delta_log/` directory with JSON commit files

These can be stored on any persistent storage accessible to multiple pods.

### Storage Options

#### Option 1: Per-Pod Local Storage (Current Design)

Each pod has its own PVC:

```yaml
volumeClaimTemplates:
  - metadata:
      name: data
    spec:
      accessModes: ["ReadWriteOnce"]  # Single pod access
      resources:
        requests:
          storage: 100Gi
```

**Delta Lake location**: `/data/delta_staging/namespace_{id}/`

**Pros**:
- Fast local disk access (NVMe SSD)
- No coordination needed
- Each pod independently stages events

**Cons**:
- If namespace_123 events go to Pod 1 and Pod 2, they maintain separate Delta tables
- Need to merge or consolidate somehow

#### Option 2: Shared Storage (ReadWriteMany)

Use shared filesystem (NFS, EFS, CephFS):

```yaml
apiVersion: v1
kind: PersistentVolumeClaim
metadata:
  name: kg-shared-delta
spec:
  accessModes: ["ReadWriteMany"]  # Multiple pods can mount
  storageClassName: efs-sc
  resources:
    requests:
      storage: 1Ti
```

**Delta Lake location**: `/shared/delta_staging/namespace_{id}/`

**Pros**:
- All pods write to same Delta table
- Delta Lake handles concurrent writes via optimistic locking
- Single source of truth

**Cons**:
- Network filesystem latency (~5-10ms vs <1ms for local)
- Need proper locking configuration
- Potential bottleneck at scale

#### Option 3: S3-Compatible Object Storage (Recommended for Scale)

Use MinIO or S3 as Delta Lake backend:

```yaml
env:
- name: AWS_ACCESS_KEY_ID
  value: "minio"
- name: AWS_SECRET_ACCESS_KEY
  valueFrom:
    secretKeyRef:
      name: minio-credentials
      key: secret
- name: AWS_ENDPOINT_URL
  value: "http://minio:9000"
- name: AWS_REGION
  value: "us-east-1"
- name: DELTA_LAKE_ROOT
  value: "s3://knowledge-graph-delta/staging/"
```

**Delta Lake location**: `s3://bucket/namespace_{id}/`

**Pros**:
- Scales horizontally (object storage)
- All pods access same Delta tables
- Built-in replication and durability
- Delta Lake designed for S3 (originally Databricks on AWS)

**Cons**:
- Requires S3-compatible service
- Slightly higher latency than local disk
- Additional infrastructure

### Concurrent Write Handling

Delta Lake supports concurrent writes via **optimistic concurrency control**:

```rust
// delta-rs handles this automatically
let result = DeltaOps(table)
    .write(vec![batch])
    .with_save_mode(SaveMode::Append)
    .await;

match result {
    Ok(_) => info!("Write successful"),
    Err(e) if e.to_string().contains("concurrent") => {
        // Retry with exponential backoff
        tokio::time::sleep(Duration::from_millis(100)).await;
        retry_write().await?;
    }
    Err(e) => return Err(e),
}
```

**How it works**:
1. Writer reads current version (e.g., version 42)
2. Writer creates new Parquet file
3. Writer tries to commit transaction log entry for version 43
4. If another writer already wrote version 43 → conflict
5. Writer retries from step 1

### Recommended Architecture

**Hybrid approach**:

```yaml
spec:
  containers:
  - name: kg-indexer
    volumeMounts:
    - name: local-data
      mountPath: /data              # Fast local disk for Kuzu DBs
    - name: shared-delta
      mountPath: /delta             # Shared storage for Delta Lake
```

**Storage layout**:
```
/data/                              # Local PVC (ReadWriteOnce)
  └─ graphs/
      ├─ project_123/               # Project graphs (local, fast queries)
      └─ namespace_9970/            # Namespace graphs (local, fast queries)

/delta/                             # Shared PVC (ReadWriteMany) or S3
  └─ namespace_9970/
      ├─ issues/                    # Delta table for issues
      │   ├─ _delta_log/            # Transaction log
      │   ├─ part-00000.parquet
      │   └─ part-00001.parquet
      └─ merge_requests/            # Delta table for MRs
          ├─ _delta_log/
          └─ part-00000.parquet
```

**Why hybrid?**:
- **Delta Lake on shared storage**: Collect events from all pods
- **Kuzu graphs on local disk**: Fast query performance
- Rebuild flow: Read from shared Delta → Build graph → Write to local disk

### Reading from Delta Lake

**Yes, delta-rs has full read support!** From the [delta-rs documentation](https://delta-io.github.io/delta-rs/):

```rust
// Load a Delta table
let table = deltalake::open_table("s3://bucket/namespace_9970/issues").await?;

// Option 1: Read via DataFusion (SQL queries)
use datafusion::prelude::*;
let ctx = SessionContext::new();
ctx.register_table("issues", Arc::new(table))?;

let df = ctx.sql("SELECT * FROM issues WHERE state = 'opened'").await?;
let batches = df.collect().await?;  // Vec<RecordBatch>

// Option 2: Convert to Arrow Table
let arrow_table = table.to_arrow().await?;

// Option 3: Scan with filters (pushdown predicates)
let batches = table.scan()
    .with_filter(col("state").eq(lit("opened")))
    .execute()
    .await?;

// Option 4: Time travel (read specific version)
let table_v42 = DeltaTableBuilder::from_uri("s3://bucket/table")
    .with_version(42)  // Read version 42
    .load()
    .await?;
```

**For our use case** (building Kuzu graphs):

```rust
async fn build_namespace_graph_from_delta(
    &self,
    namespace_id: u64
) -> Result<()> {
    let delta_root = format!("{}/namespace_{}", self.delta_root.display(), namespace_id);
    
    // Read issues from Delta table
    let issues_table = deltalake::open_table(format!("{}/issues", delta_root)).await?;
    
    // Use DataFusion for SQL queries
    let ctx = SessionContext::new();
    ctx.register_table("issues", Arc::new(issues_table))?;
    
    // Query latest state
    let query = "
        SELECT 
            id, title, author_id, project_id, state, created_at
        FROM issues 
        WHERE state IN ('opened', 'closed')
        ORDER BY created_at DESC
    ";
    
    let df = ctx.sql(query).await?;
    let batches: Vec<RecordBatch> = df.collect().await?;
    
    // Build Kuzu graph from Arrow batches
    let kuzu_db = kuzudb::Database::new(&graph_path, Default::default())?;
    let conn = kuzudb::Connection::new(&kuzu_db)?;
    
    conn.query("CREATE NODE TABLE Issue(id INT64, title STRING, ...)")?;
    
    for batch in batches {
        // Iterate over Arrow RecordBatch
        let ids = batch.column(0).as_any().downcast_ref::<Int64Array>().unwrap();
        let titles = batch.column(1).as_any().downcast_ref::<StringArray>().unwrap();
        
        for i in 0..batch.num_rows() {
            conn.query(&format!(
                "CREATE (i:Issue {{id: {}, title: '{}'}})",
                ids.value(i),
                titles.value(i)
            ))?;
        }
    }
    
    Ok(())
}
```

**Key Reading Features**:
- ✅ SQL queries via DataFusion
- ✅ Arrow RecordBatch output
- ✅ Predicate pushdown (filters applied in Parquet reader)
- ✅ Time travel (read any historical version)
- ✅ Schema evolution (reads work even if schema changed)

### Implementation with Shared Delta Lake

```rust
pub struct NamespaceGraphIndexer {
    delta_root: PathBuf,          // Points to shared storage or S3
    kuzu_root: PathBuf,            // Points to local disk
    hierarchy_cache: Arc<NamespaceHierarchyCache>,
}

impl NamespaceGraphIndexer {
    pub async fn handle_issue_event(&self, event: IssueEvent) -> Result<()> {
        // Get root namespace
        let root_ns_id = self.hierarchy_cache
            .get_root_for_project(event.project_id)
            .await?;
        
        // Append to SHARED Delta table
        let delta_path = format!("{}/namespace_{}/issues", 
            self.delta_root.display(), root_ns_id);
        
        let table = deltalake::open_table(&delta_path).await
            .or_else(|_| self.create_issues_delta_table(&delta_path)).await?;
        
        let batch = self.issue_to_record_batch(&event)?;
        
        // Delta Lake handles concurrent writes
        DeltaOps(table)
            .write(vec![batch])
            .with_save_mode(SaveMode::Append)
            .await?;
        
        // Trigger rebuild if threshold reached
        self.check_rebuild_namespace(root_ns_id).await?;
        
        Ok(())
    }
    
    async fn rebuild_namespace_graph(&self, namespace_id: u64) -> Result<()> {
        // Only ONE pod should rebuild at a time
        let lock_key = format!("namespace_rebuild_lock.{}", namespace_id);
        
        // Try to acquire lock in KV (TTL 5 minutes)
        if self.kv.create(&lock_key, self.node_id.as_bytes().into()).await.is_err() {
            info!("Another pod is rebuilding namespace {}, skipping", namespace_id);
            return Ok(());
        }
        
        // Read from SHARED Delta Lake
        let delta_path = format!("{}/namespace_{}", self.delta_root.display(), namespace_id);
        let ctx = SessionContext::new();
        
        let issues_table = deltalake::open_table(format!("{}/issues", delta_path)).await?;
        ctx.register_table("issues", Arc::new(issues_table))?;
        
        let mrs_table = deltalake::open_table(format!("{}/merge_requests", delta_path)).await?;
        ctx.register_table("merge_requests", Arc::new(mrs_table))?;
        
        // Query and build graph
        let issues = ctx.sql("SELECT * FROM issues").await?.collect().await?;
        let mrs = ctx.sql("SELECT * FROM merge_requests").await?.collect().await?;
        
        // Build Kuzu graph in LOCAL temp location
        let temp_graph = self.kuzu_root.join(format!("namespace_{}_temp", namespace_id));
        let db = kuzudb::Database::new(&temp_graph, Default::default())?;
        let conn = kuzudb::Connection::new(&db)?;
        
        // ... insert data ...
        
        // Atomically replace LOCAL graph
        let final_graph = self.kuzu_root.join(format!("namespace_{}", namespace_id));
        tokio::fs::rename(&temp_graph, &final_graph).await?;
        
        // Release lock
        self.kv.delete(&lock_key).await?;
        
        Ok(())
    }
}
```

## Open Questions

1. **Should we subscribe to ALL events or filter?**
   - Option A: Subscribe to all, filter in indexer
   - Option B: Use Siphon subject filters (but less flexible)

2. **Delta Lake vs direct Kuzu writes?**
   - Delta: Better for batching, schema evolution, time-travel
   - Direct: Simpler, lower latency
   - **Recommendation**: Use Delta for namespace graphs (high volume), direct writes for project graphs

3. **How to handle cross-namespace relationships?**
   - MR from fork (source_project in different namespace)
   - Issue moved between projects
   - **Recommendation**: Store in both namespace graphs with "external" flag

4. **Storage backend for Delta Lake?**
   - Local PVC per pod: Fast but requires consolidation
   - Shared NFS/EFS: Simple but latency concerns
   - **S3/MinIO: Recommended** - scales well, Delta Lake optimized for object storage

## Complete Data Flow Example

```
Day 1, 9:00 AM - User creates issue in gitlab-org/gitlab:
  1. INSERT INTO issues (id=999, project_id=278964)
  2. Siphon → NATS: issue event
  3. Pod 1 receives event
  4. Pod 1: project 278964 → namespace 9970
  5. Pod 1 appends to s3://kg-delta/namespace_9970/issues/
     - Creates part-00001.parquet
     - Updates _delta_log/00000000000000000001.json
  6. Counter: 1 event for namespace_9970

Day 1, 10:30 AM - 99 more issues created:
  7. Events flow to various pods (consumer group)
  8. All pods append to same s3://kg-delta/namespace_9970/issues/
     - Creates part-00002.parquet, part-00003.parquet, ...
     - Delta log now at version 100
  9. Counter: 100 events → TRIGGER REBUILD

Day 1, 10:31 AM - Pod 2 wins rebuild lock:
  10. Acquires namespace_rebuild_lock.9970 in NATS KV
  11. Opens Delta table from S3
  12. Runs SQL: "SELECT * FROM issues"
      - DataFusion reads Parquet files from S3
      - Returns Arrow RecordBatches
  13. Builds Kuzu graph in /data/namespace_9970_temp (local disk)
  14. Atomic rename to /data/namespace_9970
  15. Releases lock
  16. Webserver now serves updated graph

Day 1, 11:00 AM - User queries namespace graph:
  17. Rails: GET namespace_9970 stats
  18. Rails looks up KV: which nodes have namespace_9970?
  19. Rails → Pod 2 webserver: /api/v1/query
  20. Pod 2 opens Kuzu DB from LOCAL disk (fast!)
  21. Returns results to Rails
```

## Summary

Namespace graphs aggregate issue, MR, and commit metadata across all projects in a root namespace. **Delta Lake provides shared persistent storage** that all pods can read/write concurrently, with ACID guarantees and optimistic locking. Kuzu graphs are built locally from Delta Lake queries for fast query performance. The system batches updates to avoid excessive rebuilds while maintaining freshness.

**Key insight**: Delta Lake is the **durable staging layer** (shared across pods), while Kuzu is the **query layer** (local per pod).
