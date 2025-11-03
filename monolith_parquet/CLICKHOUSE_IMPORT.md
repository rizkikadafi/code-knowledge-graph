# ClickHouse Parquet Import Script

This script imports the `monolith_parquet` files into a ClickHouse database using the schema defined in `crates/database/src/schema/init.rs`.

## Prerequisites

1. **ClickHouse Server**: Running and accessible at the specified host/port
2. **Python 3.8+**: For running the script
3. **Dependencies**: Install using pip

## Installation

```bash
pip install -r requirements-clickhouse.txt
```

## Usage

### Basic Usage (with defaults)

```bash
python import_to_clickhouse.py
```

This connects to a local ClickHouse instance at `localhost:9000` and imports data into the `knowledge_graph` database.

### With Custom Connection Details

```bash
python import_to_clickhouse.py \
  --host clickhouse.example.com \
  --port 9000 \
  --user admin \
  --password secret \
  --database my_database \
  --parquet-dir /path/to/monolith_parquet
```

## Available Options

- `--host` (default: `localhost`) - ClickHouse server host
- `--port` (default: `9000`) - ClickHouse server port (native protocol)
- `--user` (default: `default`) - ClickHouse username
- `--password` (default: empty) - ClickHouse password
- `--database` (default: `knowledge_graph`) - Target database name
- `--parquet-dir` (optional) - Path to parquet directory (defaults to `./monolith_parquet`)

## What the Script Does

1. **Cleans the Database**: Drops all existing node and relationship tables
2. **Creates Schema**: Creates 4 node tables and 6 relationship tables based on the Rust schema
3. **Imports Data**: 
   - Node tables: DirectoryNode, FileNode, DefinitionNode, ImportedSymbolNode
   - Relationship tables: All relationship types between the nodes

## Data Model

### Node Tables

- **DirectoryNode** (from `directories.parquet`)
- **FileNode** (from `files.parquet`)
- **DefinitionNode** (from `definitions.parquet`)
- **ImportedSymbolNode** (from `imported_symbols.parquet`)

### Relationship Tables

- **DirectoryNodeToDirectoryNode**
- **DirectoryNodeToFileNode**
- **FileNodeToDefinitionNode**
- **FileNodeToImportedSymbolNode**
- **DefinitionNodeToDefinitionNode**
- **DefinitionNodeToImportedSymbolNode**

Each relationship table contains:
- `source_id` and `target_id` (UInt32)
- `type` (String)
- Optional source location fields (line/column info)

## Example Output

```
Connecting to ClickHouse at localhost:9000...
✓ Connected!

Cleaning database knowledge_graph...
  ✓ Dropped table DirectoryNode
  ✓ Dropped table FileNode
  ...

Creating schema in database knowledge_graph...
  ✓ Created database knowledge_graph
  ✓ Created table DirectoryNode
  ✓ Created table FileNode
  ...

Importing data from ./monolith_parquet...

Importing node tables:
  ✓ DirectoryNode: Imported 2,749 rows
  ✓ FileNode: Imported 18,803 rows
  ✓ DefinitionNode: Imported 99,033 rows
  ✓ ImportedSymbolNode: Imported 1,071 rows

Importing relationship tables:
  ✓ DirectoryNodeToDirectoryNode: Imported 567 rows
  ...

✓ Import completed successfully!
```

## Troubleshooting

### Connection Issues
- Ensure ClickHouse is running and accessible at the specified host/port
- Check firewall rules
- Verify credentials if authentication is enabled

### File Not Found
- Verify the `monolith_parquet` directory exists and contains the parquet files
- Use `--parquet-dir` to specify a custom path if needed

### Memory Issues
- For large datasets, ensure adequate memory is available
- Consider importing in smaller batches if needed

## Schema Details

The schema matches the Rust schema definitions in `crates/database/src/schema/init.rs`:

- String columns default to arbitrary length
- Numeric columns use appropriate sizes (UInt32, Int64, Int32)
- Relationship tables use nullable fields for optional source location data
- All tables are ordered by primary key for efficient querying
