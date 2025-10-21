# Memgraph Performance Benchmark

This module provides a comprehensive performance benchmarking suite for Memgraph using the GitLab estimation schema.

## Overview

The benchmark tests various query patterns against Memgraph, measuring performance for:
- Simple node counts
- Aggregations with ordering
- Relationship traversals and joins
- Multi-hop path queries
- Variable-length path queries
- Full node queries vs. specific property queries

## Prerequisites

1. **Memgraph** must be running and accessible (default: `localhost:7687`)
   
   ### Recommended: Using Docker Compose (Easy Setup)
   
   From the project root:
   ```bash
   docker-compose -f docker-compose.memgraph.yml up -d
   ```
   
   This starts both Memgraph and Memgraph Lab with proper volume mounts. See [DOCKER_COMPOSE_MEMGRAPH.md](../../DOCKER_COMPOSE_MEMGRAPH.md) for details.
   
   ### Alternative: Manual Docker Start
   
   If not using docker-compose, mount the CSV volume manually:
   ```bash
   docker run -it -p 7687:7687 -p 7444:7444 \
     -v $(pwd)/crates/database/gitlab_benchmark_csv:/import \
     memgraph/memgraph-mage
   ```

## Running the Benchmark

### Basic Usage

```bash
cargo run --bin memgraph-benchmark -- \
  --dataset-size small \
  --concurrency 4 \
  --runs-per-query 10 \
  --output-file results.csv
```

### Command-Line Options

- `--memgraph-host <HOST>`: Memgraph host (default: `localhost`)
- `--memgraph-port <PORT>`: Memgraph port (default: `7687`)
- `--dataset-size <SIZE>`: Dataset size - `small`, `medium`, or `large` (default: `medium`)
  - **small**: ~1K users, ~100 projects, quick validation
  - **medium**: ~10K users, ~1K projects (uses DatasetConfig::large)
  - **large**: ~100K users, ~10K projects (uses DatasetConfig::huge)
- `--concurrency <NUM>`: Number of concurrent threads (default: `4`)
- `--runs-per-query <NUM>`: Number of runs per query (default: `10`)
- `--output-file <FILE>`: Output CSV file path (default: `benchmark_results.csv`)
- `--compare-kuzu`: Also run benchmarks on Kuzu for comparison
- `--kuzu-db-path <PATH>`: Kuzu database path when using `--compare-kuzu` (default: `kuzu_benchmark_db`)

### Example: Full Comparison Benchmark

```bash
cargo run --bin memgraph-benchmark -- \
  --dataset-size medium \
  --concurrency 8 \
  --runs-per-query 50 \
  --output-file memgraph_vs_kuzu.csv \
  --compare-kuzu \
  --kuzu-db-path ./kuzu_benchmark_db
```

## Output Format

The benchmark produces a CSV file with the following columns:

```csv
database,name,query,runs,successes,failures,rows_min,rows_max,min_ms,p50_ms,avg_ms,p95_ms,max_ms
```

### Columns Description

- `database`: Database system (`memgraph` or `kuzu`)
- `name`: Query name with variant (`[specific]` or `[full]`)
- `query`: Full Cypher query text
- `runs`: Total number of query executions
- `successes`: Number of successful executions
- `failures`: Number of failed executions
- `rows_min`/`rows_max`: Min/max number of rows returned
- `min_ms`: Minimum execution time in milliseconds
- `p50_ms`: Median (50th percentile) execution time
- `avg_ms`: Average execution time
- `p95_ms`: 95th percentile execution time
- `max_ms`: Maximum execution time

### Query Variants

Each benchmark query is run in two variants:

1. **Specific Properties** `[specific]`: Returns only selected fields (e.g., `RETURN u.username, u.email`)
2. **Full Nodes** `[full]`: Returns entire node objects (e.g., `RETURN u`)

This allows comparison of performance when returning large node objects with many properties vs. selecting specific fields.

## Benchmark Phases

The benchmark runs in 5 phases:

1. **Data Generation**: Creates GitLab-like data (users, projects, issues, MRs, etc.) and exports to Parquet
2. **Schema Setup**: Initializes Memgraph schema with node labels and relationship constraints
3. **Data Import**: Converts Parquet to CSV and imports into Memgraph using `LOAD CSV`
4. **Memgraph Benchmarks**: Runs all benchmark queries with concurrent execution
5. **Kuzu Comparison** (optional): Runs the same queries on Kuzu for comparison

## Query Categories

### 1. Simple Counts
- Count users, projects, issues, merge requests

### 2. Aggregations with Ordering
- Top 10 projects by issue count
- Top 10 most active users by authored issues

### 3. Relationship Traversals
- Issues with assignees
- Merge requests closing issues

### 4. Multi-Hop Chains
- Project → Issue → Assignee traversals

### 5. Variable-Length Paths
- Issue neighbors within 1-2 hops

### 6. Complex Joins
- Issues in milestones
- Issues in epics

## Module Structure

```
crates/database/src/memgraph/
├── mod.rs              # Module exports
├── connection.rs       # Memgraph connection wrapper (rsmgclient)
├── schema.rs          # Schema creation and data import
├── benchmarks.rs      # Query benchmarks and execution
└── README.md          # This file
```

## Performance Tips

1. **Dataset Size**: Start with `small` to verify setup, use `medium` or `large` for actual benchmarks
2. **Concurrency**: Match to your CPU cores (e.g., 4-8 threads)
3. **Runs Per Query**: Use 10-20 for quick tests, 50-100 for stable percentiles
4. **Memgraph Config**: For best performance, configure Memgraph with adequate memory limits

## Troubleshooting

### Connection Errors

If you get connection errors:
```
Error: Failed to connect to Memgraph
```

Ensure Memgraph is running:
```bash
docker ps | grep memgraph
```

### Constraint Creation Errors

The benchmark uses explicit transaction commits for all operations, as required by Memgraph:

```
CREATE CONSTRAINT ON (n:NodeLabel) ASSERT n.id IS UNIQUE
```

**Important**: Memgraph's constraints cannot be created within multi-command transactions. The rsmgclient library can implicitly start transactions that persist across operations.

The benchmark handles this by:
1. **Rolling back** any implicit transaction before DDL operations using `connection.rollback()`
2. Executing the DDL operation (e.g., `CREATE CONSTRAINT`)
3. **Committing** immediately after to close the transaction

This ensures each DDL operation runs in a clean, auto-commit context as required by Memgraph.

```rust
// Rollback any implicit transaction
connection.rollback();
// Execute DDL in clean state
connection.execute("CREATE CONSTRAINT ...");
// Commit to close transaction
connection.commit();
```

### Import Failures

If CSV import fails with "CSV file not found" error, the issue is usually related to Docker volume mounts:

```
Error: Failed to execute DDL: MgError { message: "CSV file not found: ..." }
```

**Solution**: Memgraph runs in Docker and needs volume mounts to access CSV files on the host:

1. **Stop the current Memgraph container**:
   ```bash
   docker stop <container-id>
   ```

2. **Start Memgraph with proper volume mount**:
   ```bash
   docker run -it -p 7687:7687 -p 7444:7444 \
     -v $(pwd)/crates/database/gitlab_benchmark_csv:/import \
     memgraph/memgraph
   ```

3. **Run the benchmark again**:
   ```bash
   cargo run --bin memgraph-benchmark -- --dataset-size small
   ```

**How it works**: 
- The `-v $(pwd)/crates/database/gitlab_benchmark_csv:/import` flag mounts the CSV directory from your host into the container at `/import`
- The benchmark automatically uses `/import` as the path when executing `LOAD CSV` commands inside Memgraph
- This allows Memgraph to access the CSV files created on the host machine

### Out of Memory

For large datasets, increase Memgraph memory:
```bash
docker run -it -p 7687:7687 -e MEMGRAPH_MEMORY_LIMIT=8192 memgraph/memgraph
```

## Analytics

The CSV output is designed for easy analysis with tools like:
- Python/pandas for data analysis
- Jupyter notebooks for visualization
- Excel/Google Sheets for quick inspection
- BI tools for dashboarding

Example pandas analysis:
```python
import pandas as pd

df = pd.read_csv('benchmark_results.csv')

# Compare average latency between databases
df.groupby('database')['avg_ms'].mean()

# Find slowest queries
df.nlargest(10, 'p95_ms')[['database', 'name', 'p95_ms']]

# Compare full vs specific queries
df.groupby(df['name'].str.contains('full'))['avg_ms'].mean()
```

