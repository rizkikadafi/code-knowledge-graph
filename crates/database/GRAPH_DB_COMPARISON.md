# Graph Database Comparison: FalkorDB vs Memgraph

This document compares the FalkorDB and Memgraph implementations in this codebase.

## Architecture Overview

Both implementations share a common trait-based architecture defined in `graph_db_manager.rs`:

```rust
pub trait GraphDatabaseManager {
    fn create_schema(&self) -> Result<(), Box<dyn std::error::Error>>;
    fn load_data_from_csv(&self, csv_dir: &str) -> Result<(), Box<dyn std::error::Error>>;
    fn run_test_query(&self) -> Result<(), Box<dyn std::error::Error>>;
}
```

This allows both databases to be used interchangeably with the same test data and queries.

## Key Differences

### Connection Protocol

| Feature | FalkorDB | Memgraph |
|---------|----------|----------|
| **Protocol** | Redis | Bolt |
| **Default Port** | 6379 | 7687 |
| **Rust Client** | `falkordb` | `rsmgclient` |
| **Connection String** | `falkor://127.0.0.1:6379` | `memgraph://127.0.0.1:7687` |

### Cypher Syntax Differences

#### Type Conversion Functions

**FalkorDB:**
```cypher
toInteger(row.id)  // lowercase 't'
toBoolean(row.flag)
```

**Memgraph:**
```cypher
ToInteger(row.id)  // uppercase 'T'
ToBoolean(row.flag)
```

#### Index Creation

**FalkorDB:**
```cypher
CREATE INDEX FOR (u:GitLabUser) ON (u.id)
```

**Memgraph:**
```cypher
CREATE INDEX ON :GitLabUser(id)
```

#### CSV File Paths

**FalkorDB:**
- Uses `file://` URI scheme
- Paths are relative to FalkorDB's data directory
- Example: `LOAD CSV WITH HEADERS FROM 'file://users.csv'`
- Requires CSV files to be mounted in the container

**Memgraph:**
- Uses absolute file system paths
- Example: `LOAD CSV FROM '/path/to/users.csv' WITH HEADER`
- Can access files directly from the host filesystem

### LOAD CSV Syntax

**FalkorDB:**
```cypher
LOAD CSV WITH HEADERS FROM 'file://users.csv' AS row
CREATE (:User {id: toInteger(row.id), name: row.name})
```

**Memgraph:**
```cypher
LOAD CSV FROM '/absolute/path/to/users.csv' WITH HEADER AS row
CREATE (:User {id: ToInteger(row.id), name: row.name})
```

Note: `WITH HEADERS` (FalkorDB) vs `WITH HEADER` (Memgraph)

## Docker Setup

### FalkorDB

```bash
docker run -d --name falkordb \
  -p 6379:6379 \
  -v /path/to/csv:/var/lib/FalkorDB/import:ro \
  falkordb/falkordb
```

### Memgraph

```bash
docker run -d --name memgraph \
  -p 7687:7687 \
  -p 7444:7444 \
  memgraph/memgraph
```

Optional: Use `memgraph/memgraph-mage` for built-in graph algorithms.

## Client Library Requirements

### FalkorDB (`falkordb` crate)
- Pure Rust implementation
- Redis protocol
- No system dependencies

### Memgraph (`rsmgclient` crate)
- Bindings to C library (`mgclient`)
- Requires system dependencies (build-time)
- May need Homebrew/MacPorts on macOS
- Requires development headers on Linux

## Performance Characteristics

Both implementations load the same test data and run identical test queries:

### Test Queries
1. **Node counts** - Count of each entity type
2. **Issues per project** - Aggregation with grouping
3. **Most active users** - Top N query with ordering
4. **Relationship counts** - Traversal queries

### Data Scale
- **Small**: 100 users, 10 groups, 50 projects, 500 issues
- **Large**: 1000 users, 100 groups, 500 projects, 5000 issues
- **Huge**: 10000 users, 1000 groups, 5000 projects, 50000 issues

## Running the Tests

### FalkorDB
```bash
# Using the script
cd scripts/db_bench
./falkordb.sh

# Or manually
cargo run --bin falkor_test --features falkor-test
```

### Memgraph
```bash
# Using the script
cd scripts/db_bench
./memgraph.sh

# Or manually
cargo run --bin memgraph_test --features memgraph-test
```

## Files Structure

```
crates/database/
├── src/
│   ├── bin/
│   │   ├── falkor_test.rs          # FalkorDB binary
│   │   └── memgraph_test.rs        # Memgraph binary
│   └── falkor_test/
│       ├── mod.rs
│       ├── manager.rs              # Legacy FalkorDB manager (deprecated)
│       └── graph_db_manager.rs     # Generic trait + implementations
│
├── FALKORDB_TEST.md                # FalkorDB documentation
├── MEMGRAPH_TEST.md                # Memgraph documentation
└── GRAPH_DB_COMPARISON.md          # This file

scripts/db_bench/
├── falkordb.sh                     # FalkorDB benchmark script
└── memgraph.sh                     # Memgraph benchmark script
```

## When to Use Which Database

### Choose FalkorDB if:
- You prefer Redis protocol
- You want a simpler setup with fewer dependencies
- You need compatibility with existing Redis infrastructure
- You're already using Redis in your stack

### Choose Memgraph if:
- You need advanced graph algorithms (via MAGE)
- You prefer the Bolt protocol (Neo4j compatible)
- You need better Cypher compliance
- You want real-time streaming capabilities
- You need high-throughput ingestion

## Implementation Notes

### Shared Components
- Both use the same `GitLabDataGenerator` for creating test data
- Both export to the same CSV format
- Both implement the `GraphDatabaseManager` trait
- Both run the same test queries for fair comparison

### Differences in Implementation
- **FalkorDB**: Uses synchronous API (`FalkorSyncClient`)
- **Memgraph**: Uses blocking API over Bolt protocol (`MgClient`)
- Both handle CSV paths differently based on database requirements

## Future Improvements

Potential enhancements for both implementations:
1. Add batched imports for better performance
2. Add transaction support for data integrity
3. Add more complex traversal queries
4. Add property graph streaming
5. Add benchmarking with larger datasets

## References

### FalkorDB
- [FalkorDB Documentation](https://docs.falkordb.com/)
- [FalkorDB Rust Client](https://github.com/FalkorDB/falkordb-rs)

### Memgraph
- [Memgraph Documentation](https://memgraph.com/docs)
- [Memgraph CSV Import](https://memgraph.com/docs/data-migration/csv)
- [Memgraph Docker Guide](https://memgraph.com/docs/getting-started/install-memgraph/docker)
- [rsmgclient Documentation](https://docs.rs/rsmgclient/)

