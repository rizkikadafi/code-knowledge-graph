#!/usr/bin/env python3
"""
Import monolith parquet files into DuckDB database.

This script:
1. Cleans the database (drops all existing tables)
2. Creates the schema based on the knowledge graph structure
3. Imports all parquet files from the monolith_parquet directory using
   DuckDB's native Parquet support for optimal performance

Performance:
- Uses DuckDB's read_parquet() function to read Parquet files directly
- Avoids loading data into Python memory
- No type conversion overhead
- Similar approach to Kuzu's COPY command
"""

import argparse
import os
import sys
import time
from pathlib import Path
from typing import Dict, List, Optional, Tuple

import duckdb


class DuckDBImporter:
    """Import parquet files into DuckDB using native Parquet support.

    This importer uses DuckDB's read_parquet() function to read Parquet files
    directly, avoiding the overhead of loading data into Python and converting
    types. This approach is similar to Kuzu's COPY command and provides
    excellent performance.
    """
    
    # Schema definitions derived from init.rs
    NODE_TABLES = {
        "DirectoryNode": {
            "file": "directories.parquet",
            "columns": [
                ("id", "INTEGER"),
                ("path", "VARCHAR"),
                ("absolute_path", "VARCHAR"),
                ("repository_name", "VARCHAR"),
                ("name", "VARCHAR"),
            ]
        },
        "FileNode": {
            "file": "files.parquet",
            "columns": [
                ("id", "INTEGER"),
                ("path", "VARCHAR"),
                ("absolute_path", "VARCHAR"),
                ("language", "VARCHAR"),
                ("repository_name", "VARCHAR"),
                ("extension", "VARCHAR"),
                ("name", "VARCHAR"),
            ]
        },
        "DefinitionNode": {
            "file": "definitions.parquet",
            "columns": [
                ("id", "INTEGER"),
                ("fqn", "VARCHAR"),
                ("name", "VARCHAR"),
                ("definition_type", "VARCHAR"),
                ("primary_file_path", "VARCHAR"),
                ("primary_start_byte", "BIGINT"),
                ("primary_end_byte", "BIGINT"),
                ("start_line", "INTEGER"),
                ("end_line", "INTEGER"),
                ("start_col", "INTEGER"),
                ("end_col", "INTEGER"),
                ("total_locations", "INTEGER"),
            ]
        },
        "ImportedSymbolNode": {
            "file": "imported_symbols.parquet",
            "columns": [
                ("id", "INTEGER"),
                ("import_type", "VARCHAR"),
                ("import_path", "VARCHAR"),
                ("name", "VARCHAR"),
                ("alias", "VARCHAR"),
                ("file_path", "VARCHAR"),
                ("start_byte", "BIGINT"),
                ("end_byte", "BIGINT"),
                ("start_line", "INTEGER"),
                ("end_line", "INTEGER"),
                ("start_col", "INTEGER"),
                ("end_col", "INTEGER"),
            ]
        }
    }
    
    RELATIONSHIP_TABLES = {
        "DirectoryNodeToDirectoryNode": "directorynode_to_directorynode_relationships.parquet",
        "DirectoryNodeToFileNode": "directorynode_to_filenode_relationships.parquet",
        "FileNodeToDefinitionNode": "filenode_to_definitionnode_relationships.parquet",
        "FileNodeToImportedSymbolNode": "filenode_to_importedsymbolnode_relationships.parquet",
        "DefinitionNodeToDefinitionNode": "definitionnode_to_definitionnode_relationships.parquet",
        "DefinitionNodeToImportedSymbolNode": "definitionnode_to_importedsymbolnode_relationships.parquet",
    }
    
    def __init__(
        self,
        database: str = "knowledge_graph.duckdb",
        parquet_dir: Path = None,
    ):
        """Initialize importer with DuckDB connection details."""
        self.database = database
        self.parquet_dir = parquet_dir or Path(__file__).parent
        self.conn: Optional[duckdb.DuckDBPyConnection] = None
    
    def connect(self):
        """Connect to DuckDB."""
        print(f"Connecting to DuckDB database {self.database}...")
        self.conn = duckdb.connect(self.database)
        print("✓ Connected!")
    
    def disconnect(self):
        """Disconnect from DuckDB."""
        if self.conn:
            self.conn.close()
    
    def clean_database(self):
        """Drop all tables from the database."""
        print(f"\nCleaning database {self.database}...")
        
        all_tables = list(self.NODE_TABLES.keys()) + list(self.RELATIONSHIP_TABLES.keys())
        for table_name in all_tables:
            try:
                self.conn.execute(
                    f"DROP TABLE IF EXISTS {table_name}"
                )
                print(f"  ✓ Dropped table {table_name}")
            except Exception as e:
                print(f"  ✗ Error dropping table {table_name}: {e}")
    
    def create_schema(self):
        """Create tables."""
        print(f"\nCreating schema in database {self.database}...")
        
        # Create node tables
        for table_name, config in self.NODE_TABLES.items():
            sql = self._get_create_node_table_sql(table_name, config["columns"])
            self.conn.execute(sql)
            print(f"  ✓ Created table {table_name}")
        
        # Create relationship tables
        for table_name in self.RELATIONSHIP_TABLES.keys():
            sql = self._get_create_relationship_table_sql(table_name)
            self.conn.execute(sql)
            print(f"  ✓ Created table {table_name}")
    
    def create_indexes(self):
        """Create indexes on frequently queried columns to optimize query performance."""
        print(f"\nCreating indexes for query optimization...")
        
        # Indexes on node tables - frequently filtered columns
        indexes = [
            # DirectoryNode - path is used in WHERE clauses
            ("DirectoryNode", "path", "idx_directorynode_path"),
            
            # FileNode - path is used in WHERE clauses with LIKE
            ("FileNode", "path", "idx_filenode_path"),
            
            # DefinitionNode - definition_type is used in WHERE clauses
            ("DefinitionNode", "definition_type", "idx_definitionnode_type"),
            # DefinitionNode - fqn and name might be used in queries
            ("DefinitionNode", "fqn", "idx_definitionnode_fqn"),
            
            # Relationship tables - source_id and target_id are used in joins
            # These are critical for join performance
            ("DirectoryNodeToDirectoryNode", "source_id", "idx_dirdir_source"),
            ("DirectoryNodeToDirectoryNode", "target_id", "idx_dirdir_target"),
            
            ("DirectoryNodeToFileNode", "source_id", "idx_dirfile_source"),
            ("DirectoryNodeToFileNode", "target_id", "idx_dirfile_target"),
            
            ("FileNodeToDefinitionNode", "source_id", "idx_filedef_source"),
            ("FileNodeToDefinitionNode", "target_id", "idx_filedef_target"),
            
            ("FileNodeToImportedSymbolNode", "source_id", "idx_fileimp_source"),
            ("FileNodeToImportedSymbolNode", "target_id", "idx_fileimp_target"),
            
            ("DefinitionNodeToDefinitionNode", "source_id", "idx_defdef_source"),
            ("DefinitionNodeToDefinitionNode", "target_id", "idx_defdef_target"),
            
            ("DefinitionNodeToImportedSymbolNode", "source_id", "idx_defimp_source"),
            ("DefinitionNodeToImportedSymbolNode", "target_id", "idx_defimp_target"),
        ]
        
        for table_name, column_name, index_name in indexes:
            try:
                # DuckDB uses CREATE INDEX syntax
                sql = f"CREATE INDEX IF NOT EXISTS {index_name} ON {table_name} ({column_name})"
                self.conn.execute(sql)
                print(f"  ✓ Created index {index_name} on {table_name}({column_name})")
            except Exception as e:
                print(f"  ✗ Error creating index {index_name}: {e}")
    
    def analyze_tables(self):
        """Run ANALYZE on all tables to update query planner statistics."""
        print(f"\nUpdating query planner statistics...")
        
        all_tables = list(self.NODE_TABLES.keys()) + list(self.RELATIONSHIP_TABLES.keys())
        for table_name in all_tables:
            try:
                # DuckDB uses ANALYZE table_name syntax
                self.conn.execute(f"ANALYZE {table_name}")
                print(f"  ✓ Analyzed {table_name}")
            except Exception as e:
                print(f"  ✗ Error analyzing {table_name}: {e}")
    
    def _get_create_node_table_sql(
        self, table_name: str, columns: List[Tuple[str, str]]
    ) -> str:
        """Generate CREATE TABLE SQL for a node table with PRIMARY KEY."""
        cols = ", ".join(f"{col} {type_}" for col, type_ in columns)
        return f"""
            CREATE TABLE {table_name} (
                {cols},
                PRIMARY KEY (id)
            )
        """
    
    def _get_create_relationship_table_sql(self, table_name: str) -> str:
        """Generate CREATE TABLE SQL for a relationship table."""
        return f"""
            CREATE TABLE {table_name} (
                source_id INTEGER,
                target_id INTEGER,
                type VARCHAR,
                source_start_byte BIGINT,
                source_end_byte BIGINT,
                source_start_line INTEGER,
                source_end_line INTEGER,
                source_start_col INTEGER,
                source_end_col INTEGER
            )
        """
    
    def import_data(self):
        """Import all parquet files."""
        print(f"\nImporting data from {self.parquet_dir}...")

        # Track total stats
        total_start_time = time.time()
        total_rows = 0

        # Import node tables
        print("\nImporting node tables:")
        for table_name, config in self.NODE_TABLES.items():
            rows, elapsed = self._import_node_table(table_name, config)
            total_rows += rows

        # Import relationship tables
        print("\nImporting relationship tables:")
        for table_name, parquet_file in self.RELATIONSHIP_TABLES.items():
            rows, elapsed = self._import_relationship_table(table_name, parquet_file)
            total_rows += rows

        # Print summary
        total_elapsed = time.time() - total_start_time
        total_throughput = total_rows / total_elapsed if total_elapsed > 0 else 0
        print(f"\n{'='*60}")
        print(f"Import Summary:")
        print(f"  Total rows imported: {total_rows:,}")
        print(f"  Total time: {total_elapsed:.2f}s")
        print(f"  Average throughput: {total_throughput:,.0f} rows/sec")
        print(f"{'='*60}")
        
        # Create indexes after data import for better performance
        self.create_indexes()
        
        # Update statistics for query planner
        self.analyze_tables()

    def _import_node_table(self, table_name: str, config: Dict) -> Tuple[int, float]:
        """Import a node table using DuckDB's native Parquet support.

        This method uses DuckDB's read_parquet() function to read Parquet files directly,
        avoiding the overhead of loading data into Python and converting types.
        This is similar to Kuzu's COPY command approach.

        Returns:
            Tuple of (row_count, elapsed_time_in_seconds)
        """
        parquet_file = self.parquet_dir / config["file"]

        if not parquet_file.exists():
            print(f"  ✗ {table_name}: File not found at {parquet_file}")
            return (0, 0.0)

        try:
            # Time the import operation
            start_time = time.time()
            
            # Use DuckDB's native Parquet support - directly reads from file
            # Use absolute path for parquet file
            parquet_path = parquet_file.resolve().as_posix()
            query = f"""
                INSERT INTO {table_name}
                SELECT * FROM read_parquet('{parquet_path}')
            """
            self.conn.execute(query)

            elapsed_time = time.time() - start_time

            # Get row count to report
            count_result = self.conn.execute(
                f"SELECT COUNT(*) FROM {table_name}"
            ).fetchone()
            row_count = count_result[0] if count_result else 0
            
            # Calculate throughput
            throughput = row_count / elapsed_time if elapsed_time > 0 else 0
            
            print(
                f"  ✓ {table_name}: {row_count:,} rows in {elapsed_time:.2f}s "
                f"({throughput:,.0f} rows/sec)"
            )
            return (row_count, elapsed_time)
        except Exception as e:
            print(f"  ✗ {table_name}: Error importing: {e}")
            raise
    
    def _import_relationship_table(self, table_name: str, parquet_filename: str) -> Tuple[int, float]:
        """Import a relationship table using DuckDB's native Parquet support.

        This method uses DuckDB's read_parquet() function to read Parquet files directly,
        avoiding the overhead of loading data into Python and converting types.
        This is similar to Kuzu's COPY command approach.

        Returns:
            Tuple of (row_count, elapsed_time_in_seconds)
        """
        parquet_file = self.parquet_dir / parquet_filename

        if not parquet_file.exists():
            print(f"  ✗ {table_name}: File not found at {parquet_file}")
            return (0, 0.0)

        try:
            # Time the import operation
            start_time = time.time()
            
            # Use DuckDB's native Parquet support - directly reads from file
            # Use absolute path for parquet file
            parquet_path = parquet_file.resolve().as_posix()
            query = f"""
                INSERT INTO {table_name}
                SELECT * FROM read_parquet('{parquet_path}')
            """
            self.conn.execute(query)

            elapsed_time = time.time() - start_time

            # Get row count to report
            count_result = self.conn.execute(
                f"SELECT COUNT(*) FROM {table_name}"
            ).fetchone()
            row_count = count_result[0] if count_result else 0
            
            # Calculate throughput
            throughput = row_count / elapsed_time if elapsed_time > 0 else 0
            
            print(
                f"  ✓ {table_name}: {row_count:,} rows in {elapsed_time:.2f}s "
                f"({throughput:,.0f} rows/sec)"
            )
            return (row_count, elapsed_time)
        except Exception as e:
            print(f"  ✗ {table_name}: Error importing: {e}")
            raise
    
    def run(self):
        """Run the full import process."""
        try:
            self.connect()
            self.clean_database()
            self.create_schema()
            self.import_data()
            # Indexes and analyze are called from import_data()
            print("\n✓ Import completed successfully!")
            return 0
        except Exception as e:
            print(f"\n✗ Error: {e}")
            import traceback
            traceback.print_exc()
            return 1
        finally:
            self.disconnect()


def main():
    """Main entry point."""
    parser = argparse.ArgumentParser(
        description="Import monolith parquet files into DuckDB database"
    )
    parser.add_argument(
        "--database",
        default="knowledge_graph.duckdb",
        help="DuckDB database file (default: knowledge_graph.duckdb)",
    )
    parser.add_argument(
        "--parquet-dir",
        type=Path,
        help="Path to parquet directory (default: ./)",
    )
    
    args = parser.parse_args()
    
    importer = DuckDBImporter(
        database=args.database,
        parquet_dir=args.parquet_dir,
    )
    sys.exit(importer.run())


if __name__ == "__main__":
    main()

