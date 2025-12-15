# Database Migrations

This directory contains ClickHouse database migrations managed by [Goose](https://github.com/pressly/goose).

## Creating a Migration

### 1. Install Goose CLI (optional, for creating migration files)

```bash
go install github.com/pressly/goose/v3/cmd/goose@latest
```

### 2. Create a New Migration

```bash
# Sequential versioning (recommended)
goose -s create add_my_column sql

# Creates: migrations/00002_add_my_column.sql
```

Or create the file manually following the naming convention: `NNNNN_description.sql`

### 3. Write the Migration

```sql
-- +goose Up
ALTER TABLE events ADD COLUMN my_column String;

-- +goose Down
ALTER TABLE events DROP COLUMN my_column;
```

## Migration Format

Each migration file must contain `-- +goose Up` and `-- +goose Down` directives:

```sql
-- +goose Up
-- SQL to apply the migration
CREATE TABLE my_table (
    id UInt64,
    name String
) ENGINE = MergeTree()
ORDER BY id;

-- +goose Down
-- SQL to revert the migration
DROP TABLE IF EXISTS my_table;
```

## ClickHouse-Specific Notes

### No Transactions

ClickHouse does not support transactions for DDL statements. Each statement executes independently. If a migration fails partway through, you may need to manually clean up.

**Best practice:** Use `IF NOT EXISTS` and `IF EXISTS` clauses for safety:

```sql
-- +goose Up
CREATE TABLE IF NOT EXISTS my_table (...) ENGINE = MergeTree() ORDER BY id;
ALTER TABLE my_table ADD COLUMN IF NOT EXISTS my_column String;

-- +goose Down
DROP TABLE IF EXISTS my_table;
```

### Async DDL

Some ClickHouse DDL operations are asynchronous (e.g., `ALTER TABLE ... DELETE`). For these, you may need to wait for completion by polling `system.mutations`.

## Running Migrations

### Local Development

```bash
# Run all pending migrations
go run ./cmd/migrate up

# Rollback last migration
go run ./cmd/migrate down

# Check migration status
go run ./cmd/migrate status
```

### Environment Variables (Knowledge Graph ClickHouse)

| Variable | Description | Default |
|----------|-------------|---------|
| `CLICKHOUSE_GRAPH_DSN` | Full connection string (takes precedence) | - |
| `CLICKHOUSE_GRAPH_HOST` | ClickHouse host | `localhost` |
| `CLICKHOUSE_GRAPH_PORT` | ClickHouse port | `9000` |
| `CLICKHOUSE_GRAPH_DATABASE` | Database name | `default` |
| `CLICKHOUSE_GRAPH_USER` | Username | `default` |
| `CLICKHOUSE_GRAPH_PASSWORD` | Password | - |

### Kubernetes / Tilt

Migrations run automatically as a Kubernetes Job before the indexer starts. See `helm/local/migrate.yml`.

## Schema Change Detection

When migrations add new columns, the system automatically:

1. Takes a schema snapshot before running migrations
2. Runs all pending migrations
3. Takes a schema snapshot after migrations
4. Detects new columns by diffing the snapshots
5. Registers affected tables in `table_migrations` for the indexer to process

This enables automatic processing of existing data when schema changes occur.

## File Structure

```
migrations/
├── README.md                                    # This file
├── embed.go                                     # Embeds SQL files for use by internal/db
├── 00001_create_table_migrations_table.sql      # First migration
└── 00002_*.sql                                  # Future migrations...

internal/db/
├── migrations.go                                # Goose integration (MigrateUp, MigrateDown, PrintMigrationStatus)
└── schema.go                                    # Schema diff and table migration detection
```
