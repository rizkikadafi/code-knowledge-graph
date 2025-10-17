# FalkorDB Integration Test

This document describes the FalkorDB integration test setup for the GitLab estimation benchmark.

## Overview

The `falkor_test` binary provides a complete end-to-end test of FalkorDB with the GitLab estimation dataset. It:

1. Generates synthetic GitLab data (users, groups, projects, issues, merge requests, epics, milestones)
2. Exports the data to CSV files
3. Connects to FalkorDB and creates indexes
4. Loads all data using FalkorDB's `LOAD CSV` command
5. Runs test queries to verify the data

## Architecture

### GraphDatabaseManager Trait

The implementation uses a trait-based design shared with Memgraph:

```rust
pub trait GraphDatabaseManager {
    fn create_schema(&self) -> Result<(), Box<dyn std::error::Error>>;
    fn load_data_from_csv(&self, csv_dir: &str) -> Result<(), Box<dyn std::error::Error>>;
    fn run_test_query(&self) -> Result<(), Box<dyn std::error::Error>>;
}
```

### FalkorManager

The FalkorDB-specific implementation (`FalkorManager`) handles:

- **Connection Management**: Connects to FalkorDB via Redis protocol
- **Schema Creation**: Creates indexes on node IDs for better query performance
- **Data Loading**: Uses Cypher `LOAD CSV` commands to bulk-load nodes and relationships
- **Query Execution**: Runs test queries to verify data integrity

> **Note**: For Memgraph support, see [`MEMGRAPH_TEST.md`](./MEMGRAPH_TEST.md)

### Node Types

The test creates the following node types:

- `GitLabUser` - Users with username, email, admin/bot flags
- `GitLabGroup` - Groups with visibility and member counts
- `GitLabProject` - Projects with stars, forks, issues, and MR counts
- `GitLabIssue` - Issues with state, labels, and optional assignees
- `GitLabMergeRequest` - MRs with state, branches, changes, and commits
- `GitLabEpic` - Epics with state and date ranges
- `GitLabMilestone` - Milestones with state and dates

### Relationship Types

The test creates the following relationships:

- `AUTHORED_BY` - Issues/MRs/Epics → Users
- `BELONGS_TO_PROJECT` - Issues/MRs/Milestones → Projects
- `MEMBER_OF_PROJECT` - Users → Projects
- `CONTAINS_PROJECT` - Groups → Projects

## Running the Test

### Prerequisites

1. Docker installed and running
2. You must be on the `falkordb-spike` branch
3. FalkorDB dependency added to workspace Cargo.toml

### Execute

```bash
./scripts/db_bench/falkordb.sh
```

This script will:
1. Start a FalkorDB container named `falkordb-bench` on port 6379
2. Wait 3 seconds for FalkorDB to initialize
3. Run the `falkor_test` binary
4. Clean up the container when done

### Manual Execution

If you want to run the test manually:

```bash
# Start FalkorDB
docker run -d --name falkordb-bench -p 6379:6379 falkordb/falkordb

# Run the test
cargo run --release --bin falkor_test --features="falkor-test"

# Clean up
docker rm -f falkordb-bench
```

## Test Queries

The test runs several queries to verify the data:

### 1. Node Counts
Counts all nodes of each type to verify data was loaded.

```cypher
MATCH (u:GitLabUser) RETURN count(u) as count
MATCH (g:GitLabGroup) RETURN count(g) as count
MATCH (p:GitLabProject) RETURN count(p) as count
# ... etc for all node types
```

### 2. Sample Projects
Retrieves a sample of projects to verify properties.

```cypher
MATCH (p:GitLabProject) RETURN p.name, p.visibility LIMIT 5
```

### 3. Relationship Counts
Counts relationships by type.

```cypher
MATCH ()-[r]->() RETURN type(r) as rel_type, count(r) as count
```

### 4. Complex Query
Tests traversal by finding users with most projects.

```cypher
MATCH (u:GitLabUser)-[:MEMBER_OF_PROJECT]->(p:GitLabProject)
RETURN u.username, count(p) as project_count
ORDER BY project_count DESC LIMIT 5
```

## Implementation Details

### CSV Loading

FalkorDB uses Cypher's `LOAD CSV` command to bulk-load data:

```rust
let query = format!(
    "LOAD CSV WITH HEADERS FROM 'file://{}' AS row \
     CREATE (:GitLabUser {{ \
         id: toInteger(row.id), \
         username: row.username, \
         name: row.name, \
         email: row.email, \
         created_at: row.created_at, \
         is_admin: toInteger(row.is_admin), \
         is_bot: toInteger(row.is_bot) \
     }})",
    csv_file.display()
);
```

### Relationship Loading

Relationships are loaded by matching existing nodes:

```rust
let query = format!(
    "LOAD CSV WITH HEADERS FROM 'file://{}' AS row \
     MATCH (from:{} {{id: toInteger(row.from_id)}}), \
           (to:{} {{id: toInteger(row.to_id)}}) \
     CREATE (from)-[:{}]->(to)",
    csv_file.display(),
    from_label,
    to_label,
    rel_type
);
```

### Index Creation

Indexes are created for faster lookups:

```cypher
CREATE INDEX FOR (u:GitLabUser) ON (u.id)
CREATE INDEX FOR (g:GitLabGroup) ON (g.id)
CREATE INDEX FOR (p:GitLabProject) ON (p.id)
# ... etc
```

## Differences from Kuzu

Unlike Kuzu, FalkorDB:

1. **Schemaless**: No need to define node/relationship tables upfront
2. **Cypher Native**: Uses pure Cypher instead of SQL-like DDL
3. **Redis Protocol**: Connects via Redis instead of native database files
4. **Dynamic Loading**: Uses `LOAD CSV` in Cypher instead of `COPY FROM`
5. **Index-based**: Performance relies on indexes rather than table definitions

## Output Directory

CSV files are exported to `./gitlab_test_data/` with the following structure:

```
gitlab_test_data/
├── gitlab_users.csv
├── gitlab_groups.csv
├── gitlab_projects.csv
├── gitlab_issues.csv
├── gitlab_merge_requests.csv
├── gitlab_epics.csv
├── gitlab_milestones.csv
├── gitlab_issues_gitlab_users_AUTHORED_BY.csv
├── gitlab_merge_requests_gitlab_users_AUTHORED_BY.csv
├── gitlab_issues_gitlab_projects_BELONGS_TO_PROJECT.csv
├── gitlab_merge_requests_gitlab_projects_BELONGS_TO_PROJECT.csv
├── gitlab_users_gitlab_projects_MEMBER_OF_PROJECT.csv
└── gitlab_groups_gitlab_projects_CONTAINS_PROJECT.csv
```

## Future Improvements

- Add more comprehensive relationship types
- Implement batch loading for better performance
- Add timing metrics for each step
- Support for incremental updates
- Add more complex analytical queries
- Compare performance with Kuzu baseline

