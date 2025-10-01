# Kuzu ATTACH Functionality Testing

This document describes how to test Kuzu's ATTACH functionality using the GitLab estimation tool with multiple databases.

## Overview

The ATTACH functionality in Kuzu allows you to connect to external databases and query them as if they were part of your main database. This is useful for:

- Distributed data scenarios
- Cross-database analytics
- Data federation
- Testing database connectivity

## Multi-Database Testing Setup

### 1. Configuration

The `DatasetConfig` now supports a `num_databases` parameter to split data across multiple databases:

```rust
let config = DatasetConfig::multi_database(3); // Creates 3 databases
```

### 2. Data Distribution

Data is distributed evenly across databases:
- Users, groups, and projects are split roughly equally
- Each database maintains the same schema
- Relationships are preserved within each database

### 3. Running the Test

Use the CLI tool to run multi-database ATTACH tests:

```bash
# Run with 3 databases (default)
cargo run --bin gitlab_estimation --features gitlab-estimation -- attach test_main.db

# Run with 5 databases
cargo run --bin gitlab_estimation --features gitlab-estimation -- attach test_main.db 5
```

## What the Test Does

### Phase 1: Data Generation
1. Creates multiple database configurations
2. Generates Parquet data for each database
3. Exports data to separate directories (`multi_db_test_data/db_0`, `db_1`, etc.)

### Phase 2: Database Creation
1. Creates separate Kuzu databases for each dataset
2. Imports schema and data into each database
3. Verifies successful creation

### Phase 3: ATTACH Testing
1. Uses the first database as the main database
2. Attempts to ATTACH each other database with an alias
3. Runs simple queries on attached databases
4. Tests DETACH functionality

### Phase 4: Cross-Database Queries
1. Attaches all databases simultaneously
2. Runs queries that span multiple databases:
   - Count users across all databases
   - Count projects across all databases
   - Count issues across all databases
   - Cross-database relationship queries

## Example Queries Tested

```cypher
-- Count users across all attached databases
MATCH (u:GitLabUser) RETURN count(u) as total_users

-- Count projects across all databases
MATCH (p:GitLabProject) RETURN count(p) as total_projects

-- Cross-database relationship query
MATCH (i:GitLabIssue)-[:AUTHORED_BY]->(u:GitLabUser) 
RETURN count(i) as issues_with_authors
```

## ATTACH Syntax Used

```cypher
-- Attach a database
ATTACH '/path/to/database.db' AS alias_name (dbtype kuzu);

-- Query attached database (queries all databases with same schema)
MATCH (u:GitLabUser) RETURN count(u);

-- Detach database
DETACH alias_name;
```

## Expected Output

The test provides detailed output including:

### Database Creation Summary
- Number of databases created
- Paths to each database
- Data generation and import times

### ATTACH Test Results
- Success/failure status for each ATTACH operation
- Query execution times on attached databases
- Row counts returned from queries
- Any error messages

### Cross-Database Query Results
- Execution times for cross-database queries
- Total row counts across all databases
- Performance metrics

## Configuration Options

You can customize the test by modifying `DatasetConfig::multi_database()`:

```rust
pub fn multi_database(num_databases: usize) -> Self {
    Self {
        num_users: 200,        // Total users across all DBs
        num_groups: 20,        // Total groups across all DBs
        num_projects: 100,     // Total projects across all DBs
        num_issues_per_project: 30,
        num_mrs_per_project: 15,
        num_epics_per_group: 8,
        num_milestones_per_project: 4,
        long_description_ratio: 0.0,
        long_description_size_bytes: 0,
        num_databases: num_databases.max(1),
    }
}
```

## Use Cases

This testing framework is useful for:

1. **Validating ATTACH functionality** - Ensures basic ATTACH/DETACH operations work
2. **Performance testing** - Measures query performance across multiple databases
3. **Data federation testing** - Tests querying distributed data as a single logical database
4. **Integration testing** - Validates that complex queries work across database boundaries
5. **Scalability testing** - Tests behavior with multiple attached databases

## Troubleshooting

Common issues and solutions:

1. **ATTACH fails**: Check database paths are correct and databases exist
2. **Query fails on attached DB**: Verify schema consistency across databases
3. **Performance issues**: Consider database sizes and query complexity
4. **Path issues**: Use absolute paths for database files

## Future Enhancements

Potential improvements to the testing framework:

1. **ID offset support** - Ensure unique IDs across databases
2. **Cross-database relationships** - Test relationships spanning databases
3. **Concurrent ATTACH testing** - Test multiple simultaneous ATTACH operations
4. **Different database types** - Test ATTACH with different database systems
5. **Large-scale testing** - Test with many databases (10+)
