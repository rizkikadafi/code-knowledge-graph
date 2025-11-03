#!/usr/bin/env python3
"""
Benchmark ClickHouse queries with performance metrics.

This script runs a set of basic and recursive CTE queries against ClickHouse
and collects detailed performance statistics including execution time, percentiles,
throughput, and other relevant metrics.
"""

import argparse
import statistics
import sys
import time
from datetime import datetime
from dataclasses import dataclass
from pathlib import Path
from typing import Dict, List, Optional, Tuple

from clickhouse_driver import Client


@dataclass
class QueryResult:
    """Results from running a single query."""
    query_name: str
    query_type: str  # 'basic' or 'recursive_cte'
    sql_query: str
    cypher_equivalent: str
    explain_output: Optional[str] = None
    execution_times: List[float] = None
    row_count: Optional[int] = None
    error: Optional[str] = None
    
    def __post_init__(self):
        if self.execution_times is None:
            self.execution_times = []
    
    @property
    def mean_time(self) -> float:
        """Mean execution time in seconds."""
        return statistics.mean(self.execution_times) if self.execution_times else 0.0
    
    @property
    def median_time(self) -> float:
        """Median execution time in seconds."""
        return statistics.median(self.execution_times) if self.execution_times else 0.0
    
    @property
    def p95_time(self) -> float:
        """95th percentile execution time in seconds."""
        if not self.execution_times:
            return 0.0
        sorted_times = sorted(self.execution_times)
        index = int(len(sorted_times) * 0.95)
        return sorted_times[min(index, len(sorted_times) - 1)]
    
    @property
    def p99_time(self) -> float:
        """99th percentile execution time in seconds."""
        if not self.execution_times:
            return 0.0
        sorted_times = sorted(self.execution_times)
        index = int(len(sorted_times) * 0.99)
        return sorted_times[min(index, len(sorted_times) - 1)]
    
    @property
    def min_time(self) -> float:
        """Minimum execution time in seconds."""
        return min(self.execution_times) if self.execution_times else 0.0
    
    @property
    def max_time(self) -> float:
        """Maximum execution time in seconds."""
        return max(self.execution_times) if self.execution_times else 0.0
    
    @property
    def std_dev(self) -> float:
        """Standard deviation of execution times."""
        return statistics.stdev(self.execution_times) if len(self.execution_times) > 1 else 0.0
    
    @property
    def throughput(self) -> float:
        """Throughput in queries per second."""
        if self.mean_time == 0:
            return 0.0
        return 1.0 / self.mean_time
    
    @property
    def data_throughput(self) -> Optional[float]:
        """Data throughput in rows per second (if row_count available)."""
        if self.row_count is None or self.mean_time == 0:
            return None
        return self.row_count / self.mean_time


class QueryBenchmark:
    """Benchmark ClickHouse queries with performance metrics."""
    
    def __init__(
        self,
        host: str = "localhost",
        port: int = 9000,
        user: str = "default",
        password: str = "",
        database: str = "knowledge_graph",
        iterations: int = 10,
        warmup_iterations: int = 2,
    ):
        """Initialize benchmarker with ClickHouse connection details."""
        self.host = host
        self.port = port
        self.user = user
        self.password = password
        self.database = database
        self.iterations = iterations
        self.warmup_iterations = warmup_iterations
        self.client: Optional[Client] = None
        
        # Define queries - mix of basic and recursive CTE queries
        self.queries = self._define_queries()
    
    def _define_queries(self) -> List[Tuple[str, str, str, str]]:
        """Define queries to benchmark.
        
        Returns:
            List of (query_name, query_type, sql_query, cypher_equivalent) tuples
        """
        db = self.database
        
        return [
            # ========== BASIC QUERIES ==========
            (
                "Q1: Files in Directory",
                "basic",
                f"""
                SELECT
                    f.id,
                    f.name,
                    f.path,
                    f.language,
                    f.extension
                FROM {db}.DirectoryNode d
                JOIN {db}.DirectoryNodeToFileNode rel ON d.id = rel.source_id
                JOIN {db}.FileNode f ON rel.target_id = f.id
                WHERE d.path = 'ee/lib/analytics'
                ORDER BY f.name
                LIMIT 100
                """,
                "MATCH (d:Directory)-[:DIR_CONTAINS_FILE]->(f:File) WHERE d.path = 'ee/lib/analytics' RETURN f ORDER BY f.name LIMIT 100",
            ),
            (
                "Q2: Definitions in File",
                "basic",
                f"""
                SELECT
                    def.id,
                    def.name,
                    def.fqn,
                    def.definition_type,
                    def.start_line,
                    def.end_line
                FROM {db}.FileNode f
                JOIN {db}.FileNodeToDefinitionNode rel ON f.id = rel.source_id
                JOIN {db}.DefinitionNode def ON rel.target_id = def.id
                WHERE f.path LIKE '%project.rb'
                ORDER BY def.start_line
                LIMIT 100
                """,
                "MATCH (f:File)-[:FILE_DEFINES]->(def:Definition) WHERE f.path =~ '.*project.rb' RETURN def ORDER BY def.start_line LIMIT 100",
            ),
            (
                "Q3: Imports in File",
                "basic",
                f"""
                SELECT
                    imp.id,
                    imp.name,
                    imp.import_type,
                    imp.import_path,
                    imp.alias,
                    imp.start_line
                FROM {db}.FileNode f
                JOIN {db}.FileNodeToImportedSymbolNode rel ON f.id = rel.source_id
                JOIN {db}.ImportedSymbolNode imp ON rel.target_id = imp.id
                WHERE f.path LIKE '%tags_list_row_spec.js'
                ORDER BY imp.start_line
                LIMIT 100
                """,
                "MATCH (f:File)-[:FILE_IMPORTS]->(imp:ImportedSymbol) WHERE f.path =~ '.*tags_list_row_spec.js' RETURN imp ORDER BY imp.start_line LIMIT 100",
            ),
            (
                "Q4: Definition Degree (In/Out)",
                "basic",
                f"""
                SELECT
                    def.name,
                    def.fqn,
                    def.definition_type,
                    count(DISTINCT out_rel.target_id) as out_degree,
                    count(DISTINCT in_rel.source_id) as in_degree
                FROM {db}.DefinitionNode def
                LEFT JOIN {db}.DefinitionNodeToDefinitionNode out_rel ON def.id = out_rel.source_id
                LEFT JOIN {db}.DefinitionNodeToDefinitionNode in_rel ON def.id = in_rel.target_id
                GROUP BY def.id, def.name, def.fqn, def.definition_type
                ORDER BY out_degree + in_degree DESC
                LIMIT 50
                """,
                "MATCH (def:Definition) OPTIONAL MATCH (def)-[out:DEFINES_DEFINITION]->() OPTIONAL MATCH ()-[in:DEFINES_DEFINITION]->(def) RETURN def.name, def.fqn, def.definition_type, count(DISTINCT out) as out_degree, count(DISTINCT in) as in_degree ORDER BY out_degree + in_degree DESC LIMIT 50",
            ),
            (
                "Q5: File Definition Count",
                "basic",
                f"""
                SELECT
                    f.path,
                    f.name,
                    f.language,
                    count(def.id) as definition_count,
                    countIf(def.definition_type = 'Method') as function_count
                FROM {db}.FileNode f
                JOIN {db}.FileNodeToDefinitionNode rel ON f.id = rel.source_id
                JOIN {db}.DefinitionNode def ON rel.target_id = def.id
                GROUP BY f.id, f.path, f.name, f.language
                ORDER BY definition_count DESC
                LIMIT 50
                """,
                "MATCH (f:File)-[:FILE_DEFINES]->(def:Definition) RETURN f.path, f.name, f.language, count(def) as definition_count ORDER BY definition_count DESC LIMIT 50",
            ),
            
            # ========== RECURSIVE CTE QUERIES ==========
            (
                "Q6: Recursive Directory Tree",
                "recursive_cte",
                f"""
                WITH RECURSIVE dir_tree AS (
                    SELECT id, path, name
                    FROM {db}.DirectoryNode
                    WHERE path = 'ee'
                    
                    UNION ALL
                    
                    SELECT d.id, d.path, d.name
                    FROM {db}.DirectoryNode d
                    JOIN {db}.DirectoryNodeToDirectoryNode rel ON d.id = rel.target_id
                    JOIN dir_tree dt ON rel.source_id = dt.id
                )
                SELECT DISTINCT
                    f.id,
                    f.name,
                    f.path,
                    f.language,
                    f.extension
                FROM dir_tree dt
                JOIN {db}.DirectoryNodeToFileNode rel ON dt.id = rel.source_id
                JOIN {db}.FileNode f ON rel.target_id = f.id
                ORDER BY f.path
                LIMIT 100
                """,
                "MATCH (root:Directory)-[:DIR_CONTAINS_DIR*0..]->(d:Directory)-[:DIR_CONTAINS_FILE]->(f:File) WHERE root.path = 'ee' RETURN f ORDER BY f.path LIMIT 100",
            ),
            (
                "Q7: Recursive Directory Hierarchy",
                "recursive_cte",
                f"""
                WITH RECURSIVE dir_hierarchy AS (
                    SELECT
                        id,
                        path,
                        name,
                        0 as depth,
                        path as root_path
                    FROM {db}.DirectoryNode
                    WHERE path = 'ee'
                    
                    UNION ALL
                    
                    SELECT
                        d.id,
                        d.path,
                        d.name,
                        dh.depth + 1,
                        dh.root_path
                    FROM {db}.DirectoryNode d
                    JOIN {db}.DirectoryNodeToDirectoryNode rel ON d.id = rel.target_id
                    JOIN dir_hierarchy dh ON rel.source_id = dh.id
                    WHERE dh.depth < 5
                )
                SELECT
                    path,
                    name,
                    depth,
                    root_path
                FROM dir_hierarchy
                WHERE depth > 0
                ORDER BY depth, path
                LIMIT 100
                """,
                "MATCH (root:Directory)-[:DIR_CONTAINS_DIR*1..5]->(child:Directory) WHERE root.path = 'ee' RETURN child.path, child.name, length(path) as depth, root.path as root_path ORDER BY depth, child.path LIMIT 100",
            ),
            (
                "Q8: Recursive Definition Dependencies",
                "recursive_cte",
                f"""
                WITH RECURSIVE def_paths AS (
                    SELECT
                        id,
                        name,
                        fqn,
                        [id] as path,
                        0 as distance
                    FROM {db}.DefinitionNode
                    WHERE definition_type = 'Method'
                    
                    UNION ALL
                    
                    SELECT
                        d.id,
                        d.name,
                        d.fqn,
                        arrayConcat(dp.path, [d.id]),
                        dp.distance + 1
                    FROM {db}.DefinitionNode d
                    JOIN {db}.DefinitionNodeToDefinitionNode rel ON d.id = rel.target_id
                    JOIN def_paths dp ON rel.source_id = dp.id
                    WHERE NOT has(dp.path, d.id)
                        AND dp.distance < 3
                )
                SELECT DISTINCT
                    name,
                    fqn,
                    distance
                FROM def_paths
                WHERE distance > 0
                ORDER BY distance, name
                LIMIT 50
                """,
                "MATCH path = (def1:Definition)-[:DEFINES_DEFINITION*1..3]->(def2:Definition) WHERE def1.definition_type = 'Method' RETURN DISTINCT def2.name, def2.fqn, length(path) as distance ORDER BY distance, def2.name LIMIT 50",
            ),
            (
                "Q9: Recursive Dependency Tree",
                "recursive_cte",
                f"""
                WITH RECURSIVE dep_tree AS (
                    SELECT
                        def.id,
                        def.name,
                        def.fqn,
                        def.definition_type,
                        0 as depth
                    FROM {db}.DefinitionNode def
                    WHERE def.definition_type = 'Class'
                    
                    UNION ALL
                    
                    SELECT
                        d.id,
                        d.name,
                        d.fqn,
                        d.definition_type,
                        dt.depth + 1
                    FROM {db}.DefinitionNode d
                    JOIN {db}.DefinitionNodeToDefinitionNode rel ON d.id = rel.target_id
                    JOIN dep_tree dt ON rel.source_id = dt.id
                    WHERE dt.depth < 3
                )
                SELECT DISTINCT
                    name,
                    fqn,
                    definition_type,
                    min(depth) as min_depth
                FROM dep_tree
                GROUP BY id, name, fqn, definition_type
                ORDER BY min_depth, name
                LIMIT 50
                """,
                "MATCH (def1:Definition)-[:DEFINES_DEFINITION*1..3]->(def2:Definition) WHERE def1.definition_type = 'Class' RETURN DISTINCT def2.name, def2.fqn, def2.definition_type ORDER BY def2.name LIMIT 50",
            ),
            (
                "Q10: Recursive Neighborhood Query",
                "recursive_cte",
                f"""
                WITH RECURSIVE neighborhood AS (
                    SELECT
                        id,
                        name,
                        fqn,
                        definition_type,
                        0 as distance
                    FROM {db}.DefinitionNode
                    WHERE definition_type = 'Method'
                    
                    UNION ALL
                    
                    SELECT DISTINCT
                        d.id,
                        d.name,
                        d.fqn,
                        d.definition_type,
                        n.distance + 1
                    FROM neighborhood n
                    JOIN {db}.DefinitionNodeToDefinitionNode rel ON
                        n.id = rel.source_id OR n.id = rel.target_id
                    JOIN {db}.DefinitionNode d ON
                        (d.id = rel.target_id AND n.id = rel.source_id) OR
                        (d.id = rel.source_id AND n.id = rel.target_id)
                    WHERE n.distance < 2
                )
                SELECT
                    name,
                    fqn,
                    definition_type,
                    min_distance
                FROM (
                    SELECT DISTINCT
                        id,
                        name,
                        fqn,
                        definition_type,
                        min(distance) as min_distance
                    FROM neighborhood
                    WHERE distance > 0
                    GROUP BY id, name, fqn, definition_type
                )
                ORDER BY min_distance, name
                LIMIT 50
                """,
                "MATCH (start:Definition {definition_type: 'Method'})-[*1..2]-(neighbor:Definition) RETURN DISTINCT neighbor.name, neighbor.fqn, neighbor.definition_type ORDER BY neighbor.name LIMIT 50",
            ),
        ]
    
    def connect(self):
        """Connect to ClickHouse."""
        print(f"Connecting to ClickHouse at {self.host}:{self.port}...")
        try:
            self.client = Client(
                host=self.host,
                port=self.port,
                user=self.user,
                password=self.password,
            )
            # Test connection
            self.client.execute("SELECT 1")
            print("✓ Connected successfully!")
        except Exception as e:
            print(f"✗ Connection failed: {e}")
            raise
    
    def disconnect(self):
        """Disconnect from ClickHouse."""
        if self.client:
            self.client.disconnect()
    
    def run_query(self, query_name: str, query: str) -> Tuple[float, Optional[int], Optional[str]]:
        """Run a single query and return execution time, row count, and error.
        
        Returns:
            Tuple of (execution_time_seconds, row_count, error_message)
        """
        try:
            start_time = time.time()
            result = self.client.execute(query)
            execution_time = time.time() - start_time
            row_count = len(result) if result else 0
            return (execution_time, row_count, None)
        except Exception as e:
            return (0.0, None, str(e))
    
    def get_explain_output(self, query: str) -> Optional[str]:
        """Get EXPLAIN output for a query.
        
        Returns:
            EXPLAIN output as string, or None if it fails
        """
        try:
            explain_query = f"EXPLAIN {query}"
            result = self.client.execute(explain_query)
            # EXPLAIN returns a list of rows, join them
            if result:
                return "\n".join(row[0] if isinstance(row, (list, tuple)) else str(row) for row in result)
            return None
        except Exception as e:
            return f"Error getting EXPLAIN: {str(e)}"
    
    def benchmark_query(
        self, query_name: str, query_type: str, sql_query: str, cypher_equivalent: str
    ) -> QueryResult:
        """Benchmark a single query with multiple iterations.
        
        Args:
            query_name: Human-readable name of the query
            query_type: Type of query ('basic' or 'recursive_cte')
            sql_query: SQL query to execute
            cypher_equivalent: Cypher equivalent query
        
        Returns:
            QueryResult with performance metrics
        """
        print(f"\n{'='*70}")
        print(f"Benchmarking: {query_name} ({query_type})")
        print(f"{'='*70}")
        
        execution_times = []
        row_count = None
        error = None
        explain_output = None
        
        # Get EXPLAIN output first (before warmup)
        print("Getting EXPLAIN output...")
        explain_output = self.get_explain_output(sql_query)
        
        # Warmup iterations (don't count in stats)
        if self.warmup_iterations > 0:
            print(f"Warmup ({self.warmup_iterations} iterations)...")
            for i in range(self.warmup_iterations):
                _, _, warmup_error = self.run_query(query_name, sql_query)
                if warmup_error:
                    error = warmup_error
                    break
                time.sleep(0.1)  # Small delay between warmup runs
        
        if error:
            return QueryResult(
                query_name=query_name,
                query_type=query_type,
                sql_query=sql_query,
                cypher_equivalent=cypher_equivalent,
                explain_output=explain_output,
                execution_times=[],
                error=error,
            )
        
        # Actual benchmark iterations
        print(f"Running {self.iterations} iterations...")
        for i in range(self.iterations):
            exec_time, rows, err = self.run_query(query_name, sql_query)
            
            if err:
                error = err
                print(f"  ✗ Iteration {i+1}/{self.iterations} failed: {err}")
                break
            
            execution_times.append(exec_time)
            if row_count is None:
                row_count = rows
            
            print(f"  ✓ Iteration {i+1}/{self.iterations}: {exec_time*1000:.2f}ms ({rows} rows)")
        
        return QueryResult(
            query_name=query_name,
            query_type=query_type,
            sql_query=sql_query,
            cypher_equivalent=cypher_equivalent,
            explain_output=explain_output,
            execution_times=execution_times,
            row_count=row_count,
            error=error,
        )
    
    def run_benchmark(self) -> List[QueryResult]:
        """Run all benchmark queries.
        
        Returns:
            List of QueryResult objects
        """
        results = []
        
        print(f"\n{'='*70}")
        print(f"ClickHouse Query Benchmark")
        print(f"{'='*70}")
        print(f"Database: {self.database}")
        print(f"Iterations per query: {self.iterations}")
        print(f"Warmup iterations: {self.warmup_iterations}")
        print(f"Total queries: {len(self.queries)}")
        
        for query_name, query_type, sql_query, cypher_equivalent in self.queries:
            result = self.benchmark_query(query_name, query_type, sql_query, cypher_equivalent)
            results.append(result)
            
            # Small delay between queries
            time.sleep(0.5)
        
        return results
    
    def _query_name_to_slug(self, query_name: str) -> str:
        """Convert query name to a URL-friendly slug.
        
        Args:
            query_name: Query name like "Q1: Files in Directory"
        
        Returns:
            Slug like "files_in_directory"
        """
        # Remove the "Q1: " prefix if present
        if ": " in query_name:
            name_part = query_name.split(": ", 1)[1]
        else:
            name_part = query_name
        
        # Convert to lowercase and replace spaces/special chars with underscores
        slug = name_part.lower()
        # Replace spaces and other special characters with underscores
        slug = "".join(c if c.isalnum() or c in "-_" else "_" for c in slug)
        # Replace multiple underscores with single underscore
        slug = "_".join(filter(None, slug.split("_")))
        
        return slug
    
    def save_results(self, results: List[QueryResult], output_dir: Path):
        """Save benchmark results to files in the output directory.
        
        Args:
            results: List of QueryResult objects
            output_dir: Directory to save results to
        """
        output_dir.mkdir(parents=True, exist_ok=True)
        
        # Save summary
        summary_path = output_dir / "summary.md"
        with open(summary_path, "w") as f:
            f.write("# ClickHouse Query Benchmark Results\n\n")
            f.write(f"**Timestamp:** {datetime.now().isoformat()}\n")
            f.write(f"**Database:** {self.database}\n")
            f.write(f"**Iterations per query:** {self.iterations}\n")
            f.write(f"**Warmup iterations:** {self.warmup_iterations}\n\n")
            
            # Summary statistics
            successful_results = [r for r in results if not r.error and r.execution_times]
            f.write(f"## Summary Statistics\n\n")
            f.write(f"- Total queries executed: {len(results)}\n")
            f.write(f"- Successful queries: {len(successful_results)}\n")
            f.write(f"- Failed queries: {len(results) - len(successful_results)}\n\n")
            
            if successful_results:
                all_times = [t for r in successful_results for t in r.execution_times]
                all_p95 = [r.p95_time for r in successful_results]
                all_p99 = [r.p99_time for r in successful_results]
                
                f.write(f"### Overall Statistics\n\n")
                f.write(f"- Mean execution time: {statistics.mean(all_times)*1000:.2f}ms\n")
                f.write(f"- Median execution time: {statistics.median(all_times)*1000:.2f}ms\n")
                f.write(f"- Mean P95: {statistics.mean(all_p95)*1000:.2f}ms\n")
                f.write(f"- Mean P99: {statistics.mean(all_p99)*1000:.2f}ms\n")
                f.write(f"- Min execution time: {min(all_times)*1000:.2f}ms\n")
                f.write(f"- Max execution time: {max(all_times)*1000:.2f}ms\n\n")
            
            # Results table
            f.write("## Results Table\n\n")
            f.write("| Query | Type | Mean (ms) | Median (ms) | P95 (ms) | P99 (ms) | Min (ms) | Max (ms) | Throughput (qps) | Rows | Status |\n")
            f.write("|-------|------|----------|-------------|----------|----------|----------|----------|------------------|------|--------|\n")
            
            for result in results:
                if result.error:
                    f.write(f"| {result.query_name} | {result.query_type} | - | - | - | - | - | - | - | - | ERROR |\n")
                else:
                    f.write(f"| {result.query_name} | {result.query_type} | {result.mean_time*1000:.2f} | {result.median_time*1000:.2f} | {result.p95_time*1000:.2f} | {result.p99_time*1000:.2f} | {result.min_time*1000:.2f} | {result.max_time*1000:.2f} | {result.throughput:.2f} | {result.row_count or 0} | OK |\n")
        
        # Save individual query files
        for i, result in enumerate(results, 1):
            slug = self._query_name_to_slug(result.query_name)
            query_file = output_dir / f"{slug}.md"
            
            with open(query_file, "w") as f:
                f.write(f"# {result.query_name}\n\n")
                f.write(f"**Type:** {result.query_type}\n")
                f.write(f"**Status:** {'ERROR' if result.error else 'SUCCESS'}\n\n")
                
                if result.error:
                    f.write(f"## Error\n\n```\n{result.error}\n```\n\n")
                else:
                    f.write("## Performance Metrics\n\n")
                    f.write(f"- **Mean:** {result.mean_time*1000:.2f}ms\n")
                    f.write(f"- **Median:** {result.median_time*1000:.2f}ms\n")
                    f.write(f"- **P95:** {result.p95_time*1000:.2f}ms\n")
                    f.write(f"- **P99:** {result.p99_time*1000:.2f}ms\n")
                    f.write(f"- **Min:** {result.min_time*1000:.2f}ms\n")
                    f.write(f"- **Max:** {result.max_time*1000:.2f}ms\n")
                    f.write(f"- **Std Dev:** {result.std_dev*1000:.2f}ms\n")
                    f.write(f"- **Throughput:** {result.throughput:.2f} queries/sec\n")
                    if result.data_throughput:
                        f.write(f"- **Data Throughput:** {result.data_throughput:,.0f} rows/sec\n")
                    f.write(f"- **Row Count:** {result.row_count or 0}\n")
                    f.write(f"- **Executions:** {len(result.execution_times)}\n\n")
                
                f.write("## SQL Query\n\n")
                f.write("```sql\n")
                f.write(result.sql_query.strip())
                f.write("\n```\n\n")
                
                f.write("## Cypher Equivalent\n\n")
                f.write("```cypher\n")
                f.write(result.cypher_equivalent)
                f.write("\n```\n\n")
                
                if result.explain_output:
                    f.write("## EXPLAIN Output\n\n")
                    f.write("```\n")
                    f.write(result.explain_output)
                    f.write("\n```\n\n")
        
        print(f"\n✓ Results saved to: {output_dir}")
    
    def print_results(self, results: List[QueryResult]):
        """Print benchmark results in a formatted table."""
        print(f"\n\n{'='*70}")
        print("BENCHMARK RESULTS")
        print(f"{'='*70}\n")
        
        # Separate basic and recursive CTE queries
        basic_results = [r for r in results if r.query_type == "basic"]
        recursive_results = [r for r in results if r.query_type == "recursive_cte"]
        
        def print_table(results_list, title):
            if not results_list:
                return
            
            print(f"\n{title}")
            print("-" * 70)
            print(
                f"{'Query':<40} {'Mean':<10} {'Median':<10} {'P95':<10} {'P99':<10} "
                f"{'Min':<10} {'Max':<10} {'Throughput':<12}"
            )
            print("-" * 70)
            
            for result in results_list:
                if result.error:
                    print(f"{result.query_name:<40} {'ERROR':<10} {result.error}")
                else:
                    print(
                        f"{result.query_name:<40} "
                        f"{result.mean_time*1000:>8.2f}ms "
                        f"{result.median_time*1000:>8.2f}ms "
                        f"{result.p95_time*1000:>8.2f}ms "
                        f"{result.p99_time*1000:>8.2f}ms "
                        f"{result.min_time*1000:>8.2f}ms "
                        f"{result.max_time*1000:>8.2f}ms "
                        f"{result.throughput:>10.2f}qps"
                    )
        
        print_table(basic_results, "BASIC QUERIES")
        print_table(recursive_results, "RECURSIVE CTE QUERIES")
        
        # Summary statistics
        print(f"\n{'='*70}")
        print("SUMMARY STATISTICS")
        print(f"{'='*70}\n")
        
        successful_results = [r for r in results if not r.error and r.execution_times]
        
        if successful_results:
            all_times = [t for r in successful_results for t in r.execution_times]
            all_p95 = [r.p95_time for r in successful_results]
            all_p99 = [r.p99_time for r in successful_results]
            
            print(f"Total queries executed: {len(results)}")
            print(f"Successful queries: {len(successful_results)}")
            print(f"Failed queries: {len(results) - len(successful_results)}")
            print(f"\nOverall Statistics (across all queries):")
            print(f"  Mean execution time: {statistics.mean(all_times)*1000:.2f}ms")
            print(f"  Median execution time: {statistics.median(all_times)*1000:.2f}ms")
            print(f"  Mean P95: {statistics.mean(all_p95)*1000:.2f}ms")
            print(f"  Mean P99: {statistics.mean(all_p99)*1000:.2f}ms")
            print(f"  Min execution time: {min(all_times)*1000:.2f}ms")
            print(f"  Max execution time: {max(all_times)*1000:.2f}ms")
            
            # Query type breakdown
            basic_successful = [r for r in basic_results if not r.error and r.execution_times]
            recursive_successful = [r for r in recursive_results if not r.error and r.execution_times]
            
            if basic_successful:
                basic_times = [t for r in basic_successful for t in r.execution_times]
                print(f"\nBasic Queries:")
                print(f"  Mean: {statistics.mean(basic_times)*1000:.2f}ms")
                print(f"  Median: {statistics.median(basic_times)*1000:.2f}ms")
            
            if recursive_successful:
                recursive_times = [t for r in recursive_successful for t in r.execution_times]
                print(f"\nRecursive CTE Queries:")
                print(f"  Mean: {statistics.mean(recursive_times)*1000:.2f}ms")
                print(f"  Median: {statistics.median(recursive_times)*1000:.2f}ms")
        
        # Detailed per-query stats
        print(f"\n{'='*70}")
        print("DETAILED PER-QUERY STATISTICS")
        print(f"{'='*70}\n")
        
        for result in results:
            print(f"\n{result.query_name} ({result.query_type})")
            print("-" * 70)
            if result.error:
                print(f"  ✗ Error: {result.error}")
            else:
                print(f"  Executions: {len(result.execution_times)}")
                print(f"  Row count: {result.row_count}")
                print(f"  Mean: {result.mean_time*1000:.2f}ms")
                print(f"  Median: {result.median_time*1000:.2f}ms")
                print(f"  P95: {result.p95_time*1000:.2f}ms")
                print(f"  P99: {result.p99_time*1000:.2f}ms")
                print(f"  Min: {result.min_time*1000:.2f}ms")
                print(f"  Max: {result.max_time*1000:.2f}ms")
                print(f"  Std Dev: {result.std_dev*1000:.2f}ms")
                print(f"  Throughput: {result.throughput:.2f} queries/sec")
                if result.data_throughput:
                    print(f"  Data Throughput: {result.data_throughput:,.0f} rows/sec")
    
    def run(self) -> int:
        """Run the full benchmark process.
        
        Returns:
            Exit code (0 for success, 1 for failure)
        """
        try:
            self.connect()
            results = self.run_benchmark()
            self.print_results(results)
            
            # Save results to file
            timestamp = datetime.now().strftime("%Y%m%d_%H%M%S")
            # Create benches directory relative to current working directory
            output_dir = Path("benches") / timestamp
            self.save_results(results, output_dir)
            
            # Check if any queries failed
            failed_count = sum(1 for r in results if r.error)
            if failed_count > 0:
                print(f"\n⚠ Warning: {failed_count} query/queries failed")
                return 1
            
            print("\n✓ Benchmark completed successfully!")
            return 0
        except Exception as e:
            print(f"\n✗ Benchmark failed: {e}")
            import traceback
            traceback.print_exc()
            return 1
        finally:
            self.disconnect()


def main():
    """Main entry point."""
    parser = argparse.ArgumentParser(
        description="Benchmark ClickHouse queries with performance metrics"
    )
    parser.add_argument(
        "--host",
        default="localhost",
        help="ClickHouse host (default: localhost)",
    )
    parser.add_argument(
        "--port",
        type=int,
        default=9000,
        help="ClickHouse port (default: 9000)",
    )
    parser.add_argument(
        "--user",
        default="default",
        help="ClickHouse user (default: default)",
    )
    parser.add_argument(
        "--password",
        default="",
        help="ClickHouse password (default: empty)",
    )
    parser.add_argument(
        "--database",
        default="knowledge_graph",
        help="Database name (default: knowledge_graph)",
    )
    parser.add_argument(
        "--iterations",
        type=int,
        default=10,
        help="Number of iterations per query (default: 10)",
    )
    parser.add_argument(
        "--warmup",
        type=int,
        default=2,
        help="Number of warmup iterations per query (default: 2)",
    )
    
    args = parser.parse_args()
    
    benchmark = QueryBenchmark(
        host=args.host,
        port=args.port,
        user=args.user,
        password=args.password,
        database=args.database,
        iterations=args.iterations,
        warmup_iterations=args.warmup,
    )
    
    sys.exit(benchmark.run())


if __name__ == "__main__":
    main()

