# Namespace Graph Module

This module builds namespace-level knowledge graphs from GitLab's PostgreSQL tables via Delta Lake.

## Architecture Overview

```
PostgreSQL → Siphon CDC → Delta Lake → Namespace Indexer → Kuzu Graph DB
```

1. **Siphon** captures changes from GitLab PostgreSQL tables via logical replication
2. **Delta Lake** stores the data as parquet files with transaction logs
3. **Namespace Indexer** queries Delta Lake using DataFusion and exports to parquet
4. **Kuzu** bulk-loads the parquet files to create queryable graph databases

The indexer is split into focused extractors: `indexer/ci.rs` produces CI/CD nodes and edges (pipelines, jobs, runners), while `indexer/vulnerabilities.rs` shapes vulnerability facts (vulnerabilities, findings, scanners, feedback). Each extractor streams the corresponding Delta tables, writes Parquet files declared in `data_model.rs`, and exposes the output paths through `GroupIndexData`.

## Adding New Data Types

Follow these steps to add new nodes or relationships to the namespace graph:

### 1. Configure Siphon to Capture the Table

Edit `siphon/config.yml` and add the table to `table_mapping`:

```yaml
table_mapping:
  - table: your_table_name
    schema: public
    subject: your_table_name
```

**Important**:
- After updating the config, you must restart Siphon and potentially recreate the publication
- Add the table to `SIPHON_SUBJECTS` in `start-with-siphon.sh` (the consumer will automatically process any table in this list)
- Trigger a snapshot for the new table: `go run cmd/snapshot_trigger/main.go -tables=your_table_name`

### 2. Define Delta Lake Table Schema

Add the table specification to `crates/http-server-deployed/src/gitlab_lake/tables.rs`:

```rust
pub static YOUR_TABLE_COLUMNS: &[ColumnSpec] = &[
    ColumnSpec::new("column1", ColumnType::String, true),
    ColumnSpec::new("column2", ColumnType::Int64, false),
    ColumnSpec::new("created_at", ColumnType::String, true),
];

pub static YOUR_TABLE: TableSpec = TableSpec {
    name: "your_table_name",
    primary_key: "id",
    columns: YOUR_TABLE_COLUMNS,
    partition_columns: &[], // Optional: add partitioning columns
};
```

**Column Types**:
- `ColumnType::Int64` - 64-bit integers
- `ColumnType::String` - UTF-8 strings
- `ColumnType::Boolean` - booleans
- `ColumnType::Int64List` - arrays of integers (e.g., `traversal_ids`)

### 3. Add TableKind Enum Variant

Edit `crates/http-server-deployed/src/gitlab_lake/delta_writer.rs`:

```rust
pub enum TableKind {
    // ... existing variants
    YourTable,
}

impl TableKind {
    pub const fn all() -> &'static [TableKind] {
        &[
            // ... existing variants
            TableKind::YourTable,
        ]
    }

    pub fn spec(self) -> &'static TableSpec {
        match self {
            // ... existing variants
            TableKind::YourTable => &YOUR_TABLE,
        }
    }
}
```

### 4. Define Node or Relationship in Data Model

Edit `crates/http-server-deployed/src/namespace_graph/data_model.rs`:

#### For Node Tables:

```rust
pub static YOUR_NODE_COLUMNS: &[ColumnDefinition] = &[
    ColumnDefinition::new("id").int64().primary_key(),
    ColumnDefinition::new("name").string().nullable(),
    ColumnDefinition::new("created_at").string().nullable(),
];

pub static YOUR_NODE_TABLE: NodeTable = NodeTable {
    name: "YourNode",
    parquet_filename: "your_nodes.parquet",
    columns: YOUR_NODE_COLUMNS,
};

// Add to the exports array
pub static NAMESPACE_NODE_TABLES: &[NodeTable] = &[
    // ... existing tables
    YOUR_NODE_TABLE,
];
```

#### For Relationship Tables:

```rust
pub static YOUR_RELATIONSHIP_COLUMNS: &[ColumnDefinition] = &[
    ColumnDefinition::new("property1").string().nullable(),
    ColumnDefinition::new("created_at").string().nullable(),
];

pub static YOUR_RELATIONSHIP_TABLE: RelationshipTable = RelationshipTable {
    name: "YOUR_RELATIONSHIP",
    columns: YOUR_RELATIONSHIP_COLUMNS,
    from_to_pairs: &[(&SOURCE_NODE_TABLE, &TARGET_NODE_TABLE)],
    use_int64_ids: true,
};

// Add to the exports array
pub static NAMESPACE_RELATIONSHIP_TABLES: &[RelationshipTable] = &[
    // ... existing tables
    YOUR_RELATIONSHIP_TABLE,
];
```

### 5. Export from Module

Edit `crates/http-server-deployed/src/namespace_graph/mod.rs`:

```rust
pub use data_model::{
    // ... existing exports
    YOUR_NODE_TABLE, YOUR_RELATIONSHIP_TABLE,
};
```

### 6. Update the Indexer to Extract Data

The indexer is organized into modules:
- `indexer/mod.rs` - Main orchestration and test infrastructure
- `indexer/extractors.rs` - Groups, projects, users, and members extraction
- `indexer/issues.rs` - Issue nodes and relationships
- `indexer/merge_requests.rs` - MergeRequest nodes and relationships

Create extraction functions in the appropriate module or add a new one:

#### Register the Delta Table (in `indexer/mod.rs`):

```rust
pub async fn export_namespace(&self, ...) -> Result<GroupIndexData> {
    // ... existing registrations
    self.register_delta_table("your_table", self.delta_root.join("your_table"))
        .await
        .context("Failed to register your_table")?;
```

#### Create Extraction Function (in appropriate module):

```rust
pub async fn extract_your_entities(
    ctx: Arc<SessionContext>,
    output_dir: &Path,
) -> Result<PathBuf> {
    let your_nodes_path = output_dir.join(YOUR_NODE_TABLE.parquet_filename);
    let your_node_schema = YOUR_NODE_TABLE.to_arrow_schema();

    let mut your_node_writer =
        create_parquet_writer(&your_nodes_path, Arc::clone(&your_node_schema))?;
```


#### Query and Extract Data using DataFusion API:

```rust
    // Extract nodes
    let your_nodes_df = ctx
        .table("your_table")
        .await?
        .filter(col("some_column").eq(lit("some_value")))?
        .select(vec![
            col("id"),
            col("name"),
            col("created_at"),
        ])?;

    let mut your_stream = your_nodes_df.execute_stream().await?;
    let node_pipeline = pipeline_for_node(&YOUR_NODE_TABLE);
    while let Some(batch) = your_stream.try_next().await? {
        if batch.num_rows() == 0 {
            continue;
        }

        // Apply registered enum/timestamp transformations
        let batch = apply_table_pipeline(batch, node_pipeline.as_ref())?;

        your_node_writer
            .write(&batch)
            .context("Failed to write your nodes batch")?;
    }

    your_node_writer.close()?;

    // Extract relationships (if applicable)
    let your_rels_df = ctx
        .table("your_table")
        .await?
        .join(
            ctx.table("other_table").await?,
            JoinType::Inner,
            &["foreign_key"],
            &["id"],
            None,
        )?
        .select(vec![
            col("your_table.id").alias("source_id"),
            col("other_table.id").alias("target_id"),
            col("property1"),
        ])?;

    let mut your_rel_stream = your_rels_df.execute_stream().await?;
    let rel_pipeline = pipeline_for_relationship(&YOUR_RELATIONSHIP_TABLE);
    while let Some(batch) = your_rel_stream.try_next().await? {
        if batch.num_rows() == 0 {
            continue;
        }

        let batch = apply_table_pipeline(batch, rel_pipeline.as_ref())?;

        your_rel_writer
            .write(&batch)
            .context("Failed to write relationships batch")?;
    }

    your_rel_writer.close()?;

    Ok(your_relationships_path)
}
```

#### Call Extraction Function (in `indexer/mod.rs`):

```rust
pub async fn export_namespace(&self, ...) -> Result<GroupIndexData> {
    // ... register tables

    // Extract your entities
    let your_nodes_path = extract_your_entities(Arc::clone(&ctx), output_dir).await?;

    // Update return type
    Ok(GroupIndexData {
        // ... existing fields
        your_nodes_path,
    })
}
```

**Important**: For relationships between the same pair of nodes with different relationship types, use the naming convention `{RELATIONSHIP_NAME}_{FROM}_to_{TO}.parquet`:

```rust
// When multiple relationship types exist between User and Issue:
// AUTHORED_ISSUE and ASSIGNED_TO_ISSUE
let issue_authors_path = output_dir.join(format!(
    "{}_{}_to_{}.parquet",
    ISSUE_AUTHOR_RELATIONSHIP_TABLE.name,    // "AUTHORED_ISSUE"
    USER_NODE_TABLE.name,                     // "User"
    ISSUE_NODE_TABLE.name                     // "Issue"
));
// Results in: "AUTHORED_ISSUE_User_to_Issue.parquet"

let issue_assignees_path = output_dir.join(format!(
    "{}_{}_to_{}.parquet",
    ISSUE_ASSIGNEE_RELATIONSHIP_TABLE.name,  // "ASSIGNED_TO_ISSUE"
    USER_NODE_TABLE.name,                     // "User"
    ISSUE_NODE_TABLE.name                     // "Issue"
));
// Results in: "ASSIGNED_TO_ISSUE_User_to_Issue.parquet"
```

The schema manager automatically tries this naming convention first, then falls back to the generic `{from}_to_{to}_relationships.parquet` for backward compatibility.

**Important Notes**:
- Always use DataFusion API (`.table()`, `.filter()`, `.select()`, etc.) instead of raw SQL strings
- Use `col()` and `lit()` for column references and literals
- Stream results to handle large datasets efficiently
- Apply transformations for type conversions (e.g., visibility_level, timestamps)

### 7. Add Tests

Add test data to `seed_delta` functions in test modules:

```rust
let your_data = vec![
    RawChange::upsert(1)
        .set("name", Some(ColumnValue::String("Test".into())))
        .set("created_at", Some(ColumnValue::String("2024-01-01".into()))),
];
writer.apply_changes(TableKind::YourTable, your_data).await?;
```

Add assertions in test functions:

```rust
fn assert_your_nodes(export: &GroupIndexData) -> Result<()> {
    let batches = read_parquet(&export.your_nodes_path)?;
    let ids = collect_i64_column(&batches, "id");
    assert_eq!(ids.len(), 1);
    Ok(())
}
```

## Transformations

The transformation pipeline in `transformations.rs` provides reusable transformations:

### Built-in Transformations:

- **IntToStringMapping**: Maps integer codes to human-readable strings
  ```rust
  IntToStringMapping::new("visibility_level", [
      (0, "private"),
      (10, "internal"),
      (20, "public"),
  ])
  ```

- **TimestampTransformation**: Converts timestamps to ISO 8601 format
  ```rust
  TimestampTransformation::new("created_at")
  ```

### Using the Pipeline:

```rust
pub fn your_custom_pipeline() -> TransformationPipeline {
    TransformationPipeline::builder()
        .add_int_to_string(IntToStringMapping::new("status", [
            (1, "open"),
            (2, "closed"),
        ]))
        .add_timestamp(TimestampTransformation::new("created_at"))
        .build()
}
```

Apply in indexer:
```rust
let batch = your_custom_pipeline().apply(batch)?;
```

## Running Tests

```bash
# Run all namespace_graph tests
cargo test --package http-server-deployed --lib namespace_graph

# Run specific test
cargo test --package http-server-deployed --lib namespace_graph::indexer::tests::exports_groups_projects_and_relationships
```

## Configuration Notes

### Automatic Table Processing

The Delta Lake consumer (`http-server-deployed`) automatically processes **all tables** listed in `SIPHON_SUBJECTS` environment variable. You don't need to modify `gitlab_siphon/siphon.rs` when adding new tables.

**Exception**: `events` and `push_event_payloads` are reserved for future branch push processing and are not sent to Delta Lake.

### Triggering Snapshots

After adding a new table to the system:

```bash
# Trigger snapshot for a single table
cd siphon && go run cmd/snapshot_trigger/main.go -tables=your_table_name

# Trigger snapshots for multiple tables
go run cmd/snapshot_trigger/main.go -tables=table1,table2,table3

# Trigger snapshots for all default tables
go run cmd/snapshot_trigger/main.go
```

The snapshot trigger tool reads its default table list from `cmd/snapshot_trigger/main.go`. Update the `defaultTables()` function when adding permanent tables to the system.

## Troubleshooting

### Delta Table Not Found
- Ensure Siphon is running and has captured data for the table
- Check that the table exists in Delta Lake: `ls ~/.gkg/delta/your_table`
- Verify the table is in `SIPHON_SUBJECTS` in `start-with-siphon.sh`
- Check http-server-deployed logs for processing errors

### Schema Mismatch
- Ensure Delta Lake schema matches the DataModel schema
- Column names and types must match exactly

### Empty Parquet Files
- Check that data exists in Delta Lake
- Verify filter conditions in DataFusion queries
- Ensure transformations don't filter out all data
- Verify a snapshot was triggered: `go run cmd/snapshot_trigger/main.go -tables=your_table`

### Test Failures
- Seed functions must create users and members tables (required by indexer)
- Use minimal seed data to satisfy table requirements

### Consumer Not Processing Messages
- Verify the table is listed in `SIPHON_SUBJECTS` in `start-with-siphon.sh`
- Check that http-server-deployed is running and connected to NATS
- Look for "listening for Siphon events via JetStream" log messages for your table
- Verify Siphon has merged the snapshot into the main stream (check Siphon logs)

## Node Schema Notes

### Branch Nodes

Branch nodes include `project_full_path` for easy identification and filtering:

```rust
pub static BRANCH_NODE_COLUMNS: &[ColumnDefinition] = &[
    ColumnDefinition::new("id").int64().primary_key(),
    ColumnDefinition::new("project_id").int64(),
    ColumnDefinition::new("project_full_path").string().nullable(),  // Joined from projects table
    ColumnDefinition::new("name").string(),
    ColumnDefinition::new("head_sha").string().nullable(),
];
```

The `project_full_path` is populated by joining with the `projects` table during branch extraction. This allows queries to filter branches by project path without additional joins.

### Issue and MergeRequest Nodes

Issue and MergeRequest nodes also include `project_full_path` for the same reason:

```rust
// In ISSUE_NODE_COLUMNS
ColumnDefinition::new("project_full_path").string().nullable(),

// In MERGE_REQUEST_NODE_COLUMNS
ColumnDefinition::new("project_full_path").string().nullable(),
```

This pattern should be followed for any entity that belongs to a project.

## Example: Adding Issues and Merge Requests

See the git history for a complete example of adding Issue and MergeRequest nodes with their relationships:

1. Added `issues`, `issue_assignees`, `issue_links`, `merge_requests`, `merge_request_assignees`, and `merge_requests_closing_issues` tables to `siphon/config.yml`
2. Defined table specs in `gitlab_lake/tables.rs`
3. Added corresponding `TableKind` variants to `delta_writer.rs`
4. Created node and relationship tables in `data_model.rs`:
   - `ISSUE_NODE_TABLE`, `MERGE_REQUEST_NODE_TABLE`
   - `ISSUE_AUTHOR_RELATIONSHIP_TABLE`, `ISSUE_ASSIGNEE_RELATIONSHIP_TABLE`
   - `MR_AUTHOR_RELATIONSHIP_TABLE`, `MR_ASSIGNEE_RELATIONSHIP_TABLE`
   - `ISSUE_LINK_RELATIONSHIP_TABLE`, `MR_CLOSES_ISSUE_RELATIONSHIP_TABLE`
   - `ISSUE_PROJECT_RELATIONSHIP_TABLE`, `MR_PROJECT_RELATIONSHIP_TABLE`
5. Created extraction modules:
   - `indexer/issues.rs` - Issue extraction with 5 relationship types
   - `indexer/merge_requests.rs` - MR extraction with 5 relationship types
6. Updated `indexer/mod.rs` to orchestrate extraction
7. Added comprehensive tests in both `indexer/mod.rs` and `builder.rs`

Key files to reference:
- `crates/http-server-deployed/src/namespace_graph/indexer/issues.rs`
- `crates/http-server-deployed/src/namespace_graph/indexer/merge_requests.rs`
- `crates/http-server-deployed/src/namespace_graph/indexer/branches.rs`
- `crates/http-server-deployed/src/namespace_graph/data_model.rs`
- `crates/database/src/schema/manager.rs` (relationship filename resolution)
