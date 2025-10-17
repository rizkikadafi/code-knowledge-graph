# Memgraph Testing Guide

This document explains how to use the Memgraph testing binary to load GitLab test data into Memgraph and run performance queries.

## Overview

The `memgraph_test` binary provides a way to:
1. Generate synthetic GitLab data as CSV files
2. Load the CSV data into Memgraph using the `LOAD CSV` clause
3. Run performance test queries to verify the data and measure query performance

## Prerequisites

### Install Memgraph

You need a running Memgraph instance. The easiest way is using Docker:

```bash
docker run -d -p 7687:7687 -p 7444:7444 --name memgraph memgraph/memgraph
```

This starts Memgraph with:
- **Port 7687**: Bolt protocol for client connections (used by the Rust client)
- **Port 7444**: Streams logs to Memgraph Lab for real-time monitoring (optional)

For the full version with MAGE (graph algorithms), use:

```bash
docker run -d -p 7687:7687 -p 7444:7444 --name memgraph memgraph/memgraph-mage
```

For other installation methods, see the [Memgraph Docker Installation Guide](https://memgraph.com/docs/getting-started/install-memgraph/docker).

### Install Memgraph Lab (Optional)

For visual exploration of the graph data, you can use [Memgraph Lab](https://memgraph.com/docs/memgraph-lab):

```bash
docker run -d -p 3000:3000 --name lab memgraph/lab
```

Then open http://localhost:3000 in your browser and connect using `host.docker.internal` as the host (on Mac/Windows) or `localhost` (on Linux).

Alternatively, you can download the desktop app from the [Memgraph Lab page](https://memgraph.com/product/lab).

## Usage

### Using the Shell Script (Recommended)

The easiest way to run the complete benchmark is using the provided shell script:

```bash
cd scripts/db_bench
./memgraph.sh
```

This script will:
1. Generate CSV files
2. Start Memgraph in a Docker container
3. Load the data and run test queries
4. Clean up the container

### Manual Usage

The binary has three modes:

### 1. Generate CSV files only
```bash
cargo run --bin memgraph_test --features memgraph-test -- generate
```

This creates CSV files in the `gitlab_test_data_large/` directory containing:
- Node files: `gitlab_users.csv`, `gitlab_groups.csv`, `gitlab_projects.csv`, etc.
- Relationship files: `gitlabissue_to_gitlabuser_relationships.csv`, etc.

### 2. Load data into Memgraph only
```bash
cargo run --bin memgraph_test --features memgraph-test -- load
```

This assumes CSV files already exist in `gitlab_test_data_large/` and:
- Connects to Memgraph at `127.0.0.1:7687`
- Creates indexes on node IDs
- Loads all node data from CSV files
- Loads all relationship data from CSV files
- Runs performance test queries

### 3. Generate and load (default)
```bash
cargo run --bin memgraph_test --features memgraph-test
# or
cargo run --bin memgraph_test --features memgraph-test -- all
```

This runs both steps in sequence.

## Data Schema

### Node Types
- **GitLabUser**: Users with properties like username, name, email, is_admin, is_bot
- **GitLabGroup**: Groups with properties like name, path, visibility
- **GitLabProject**: Projects with properties like name, description, visibility, stars_count
- **GitLabIssue**: Issues with properties like title, description, state, labels
- **GitLabMergeRequest**: Merge requests with properties like title, state, draft, changes_count
- **GitLabEpic**: Epics with properties like title, description, state
- **GitLabMilestone**: Milestones with properties like title, description, state

### Relationship Types
- **AUTHORED_BY**: Issue/MR/Epic → User
- **BELONGS_TO_PROJECT**: Issue/MR/Milestone → Project
- **MEMBER_OF_PROJECT**: User → Project
- **CONTAINS_PROJECT**: Group → Project
- **IN_MILESTONE**: Issue → Milestone
- **IN_EPIC**: Issue → Epic
- **CLOSES_ISSUE**: MergeRequest → Issue
- **BELONGS_TO_GROUP**: Epic → Group
- **MEMBER_OF_GROUP**: User → Group
- **RELATED_TO_ISSUE**: Issue → Issue
- **RELATED_TO_MERGE_REQUEST**: MergeRequest → MergeRequest

## Performance Queries

The test suite runs several queries to measure performance:

1. **Node counts** - Count of each node type
2. **Issues per project** - Top 10 projects by issue count
3. **Most active users** - Top 10 users by authored issues

## Memgraph vs FalkorDB

This implementation uses the same generic trait (`GraphDatabaseManager`) as FalkorDB, with key differences:

### Memgraph Specifics:
- Uses `ToInteger()` function (capital T) instead of `toInteger()`
- Requires absolute file paths for `LOAD CSV`
- Uses `CREATE INDEX ON :Label(property)` syntax
- Connects via Bolt protocol on port 7687
- Uses the `rsmgclient` Rust client library

### FalkorDB Specifics:
- Uses `toInteger()` function (lowercase t)
- Uses `file://` URI scheme for CSV files
- Uses `CREATE INDEX FOR (n:Label) ON (n.property)` syntax
- Connects via Redis protocol on port 6379
- Uses the `falkordb` Rust client library

## CSV File Format

All CSV files have headers. Example for nodes:

```csv
id,username,name,email,created_at,is_admin,is_bot
100,john_doe,John Doe,john@example.com,2024-01-01T00:00:00Z,0,0
```

Relationship files have `FROM` and `TO` columns:

```csv
FROM,TO
100,200
101,201
```

## Troubleshooting

### Connection Issues
If you get connection errors:
- Ensure Memgraph is running: `docker ps | grep memgraph`
- Check the port is accessible: `nc -zv 127.0.0.1 7687` (or `telnet 127.0.0.1 7687`)
- Verify firewall settings
- Wait a few seconds after starting the container for Memgraph to fully initialize
- Check container logs: `docker logs memgraph`

### Docker Networking Issues
On Mac/Windows, if you have connection issues between containers:
- Use `host.docker.internal` instead of `localhost` when connecting from one container to another
- Ensure Docker Desktop is running and properly configured

### CSV Import Issues
If CSV import fails:
- Ensure all CSV files have headers
- Verify file paths are absolute
- Check file permissions
- Look for malformed CSV data (unescaped quotes, etc.)

### Performance Issues
For better performance:
- Ensure indexes are created before loading relationships
- Use batched imports for very large datasets
- Monitor memory usage: `docker stats memgraph`

## Architecture

The implementation uses a trait-based design:

```rust
pub trait GraphDatabaseManager {
    fn create_schema(&self) -> Result<(), Box<dyn std::error::Error>>;
    fn load_data_from_csv(&self, csv_dir: &str) -> Result<(), Box<dyn std::error::Error>>;
    fn run_test_query(&self) -> Result<(), Box<dyn std::error::Error>>;
}
```

This allows both `FalkorManager` and `MemgraphManager` to share the same interface while implementing database-specific details.

## Shell Script

A convenience script is provided at `scripts/db_bench/memgraph.sh` that:
1. Generates CSV files using the `memgraph_test` binary
2. Starts Memgraph in Docker with the CSV directory mounted
3. Loads data and runs test queries
4. Cleans up the Docker container

Usage:
```bash
cd scripts/db_bench
./memgraph.sh
```

## Related Files

- **Shell Script**: `scripts/db_bench/memgraph.sh`
- **Graph DB Manager**: `crates/database/src/falkor_test/graph_db_manager.rs`
- **Binary**: `crates/database/src/bin/memgraph_test.rs`
- **FalkorDB Binary**: `crates/database/src/bin/falkor_test.rs`
- **Data Generator**: `crates/database/src/gitlab_estimation/data_generator.rs`

## References

- [Memgraph CSV Import Documentation](https://memgraph.com/docs/data-migration/csv)
- [Memgraph Cypher Manual](https://memgraph.com/docs/querying)
- [rsmgclient Documentation](https://docs.rs/rsmgclient/)

