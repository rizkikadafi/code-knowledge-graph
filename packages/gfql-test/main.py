#!/usr/bin/env python3
"""
GFQL GitLab Query Executor

This script executes GFQL queries against GitLab test data using Graphistry's GFQL engine.
The queries are defined in the GFQL wire protocol format (JSON).
"""

import json
import sys
import time
from pathlib import Path
from typing import Any, Dict, List

import graphistry as g
import polars as pl
import pyarrow as pa
from graphistry.compute.ast import ASTNode, ASTEdge


class GFQLExecutor:
    """Execute GFQL wire protocol queries using Graphistry"""
    
    def __init__(self, parquet_dir: str):
        """
        Initialize the executor with parquet data directory
        
        Args:
            parquet_dir: Path to directory containing GitLab parquet files
        """
        self.parquet_dir = Path(parquet_dir)
        self.graph = None
        
        print(f"Initialized GFQL executor for data: {parquet_dir}")
        self._load_data()
    
    def _load_data(self):
        """Load GitLab data from parquet files into Graphistry using Polars (fast!)"""
        print("\nLoading parquet files with Polars...")
        
        # Load all node tables
        nodes_dfs = []
        node_files = [
            ('gitlab_users.parquet', 'GitLabUser'),
            ('gitlab_groups.parquet', 'GitLabGroup'),
            ('gitlab_projects.parquet', 'GitLabProject'),
            ('gitlab_issues.parquet', 'GitLabIssue'),
            ('gitlab_merge_requests.parquet', 'GitLabMergeRequest'),
            ('gitlab_epics.parquet', 'GitLabEpic'),
            ('gitlab_milestones.parquet', 'GitLabMilestone'),
        ]
        
        for filename, label in node_files:
            path = self.parquet_dir / filename
            if path.exists():
                # Polars reads parquet MUCH faster than pandas
                df = pl.read_parquet(path)
                df = df.with_columns(pl.lit(label).alias('_label'))
                nodes_dfs.append(df)
                print(f"  ✓ Loaded {len(df):,} {label} nodes from {filename}")
            else:
                print(f"  ✗ File not found: {filename}")
        
        # Combine all nodes (diagonal handles different schemas)
        nodes_df = pl.concat(nodes_dfs, how="diagonal") if nodes_dfs else pl.DataFrame()
        print(f"\nTotal nodes: {len(nodes_df):,}")
        
        # Load all relationship tables (auto-discover from filesystem)
        edges_dfs = []
        
        # Mapping from filename patterns to semantic relationship types
        rel_type_map = {
            ('gitlabissue', 'gitlabproject'): 'BELONGS_TO_PROJECT',
            ('gitlabmergerequest', 'gitlabproject'): 'BELONGS_TO_PROJECT',
            ('gitlabmilestone', 'gitlabproject'): 'BELONGS_TO_PROJECT',
            ('gitlabissue', 'gitlabuser'): 'ASSIGNED_TO',  # Default for issue->user
            ('gitlabmergerequest', 'gitlabuser'): 'ASSIGNED_TO',  # Default for MR->user
            ('gitlabissue', 'gitlabmilestone'): 'IN_MILESTONE',
            ('gitlabissue', 'gitlabepic'): 'IN_EPIC',
            ('gitlabmergerequest', 'gitlabissue'): 'CLOSES_ISSUE',
            ('gitlabepic', 'gitlabgroup'): 'BELONGS_TO_GROUP',
            ('gitlabuser', 'gitlabgroup'): 'MEMBER_OF_GROUP',
            ('gitlabuser', 'gitlabproject'): 'MEMBER_OF_PROJECT',
            ('gitlabissue', 'gitlabissue'): 'RELATED_TO_ISSUE',
            ('gitlabmergerequest', 'gitlabmergerequest'): 'RELATED_TO_MERGE_REQUEST',
            ('gitlabgroup', 'gitlabproject'): 'CONTAINS_PROJECT',
            ('gitlabepic', 'gitlabuser'): 'AUTHORED_BY',
        }
        
        # Find all relationship parquet files
        relationship_files = sorted(self.parquet_dir.glob('*_to_*_relationships.parquet'))
        
        if not relationship_files:
            print(f"  ⚠ No relationship files found matching pattern: *_to_*_relationships.parquet")
        
        for path in relationship_files:
            # Extract relationship type from filename
            # e.g., "gitlabissue_to_gitlabuser_relationships.parquet" -> "gitlabissue", "gitlabuser"
            stem = path.stem.replace('_relationships', '')
            parts = stem.split('_to_')
            
            if len(parts) == 2:
                from_type = parts[0]
                to_type = parts[1]
                
                # Map to semantic relationship type
                # Note: Single file may contain multiple relationship types (e.g., ASSIGNED_TO and AUTHORED_BY)
                # We'll use a generic label that covers all relationships between these node types
                label = f"{from_type}_TO_{to_type}".upper()
                
                df = pl.read_parquet(path)
                df = df.with_columns(pl.lit(label).alias('_label'))
                edges_dfs.append(df)
                print(f"  ✓ Loaded {len(df):,} {label} edges from {path.name}")
            else:
                print(f"  ⚠ Skipping {path.name} - unexpected format")
        
        # Combine all edges (diagonal handles different schemas)
        edges_df = pl.concat(edges_dfs, how="diagonal") if edges_dfs else pl.DataFrame()
        print(f"\nTotal edges: {len(edges_df):,}")
        
        # Create Graphistry graph
        # Graphistry can handle Polars DataFrames directly via Arrow, or convert to pandas if needed
        if len(nodes_df) > 0 and len(edges_df) > 0:
            print(f"\nPreparing graph with {len(nodes_df):,} nodes and {len(edges_df):,} edges...")
            print(f"Node columns: {nodes_df.columns}")
            print(f"Edge columns: {edges_df.columns}")
            
            # Check if required columns exist
            if 'id' not in nodes_df.columns:
                print(f"\n✗ Error: 'id' column not found in nodes. Available: {nodes_df.columns}")
                return
            
            # Rename edge columns to match Graphistry's expectations (FROM/TO -> src/dst)
            if 'FROM' in edges_df.columns and 'TO' in edges_df.columns:
                edges_df = edges_df.rename({'FROM': 'src', 'TO': 'dst'})
                print("Renamed edge columns: FROM -> src, TO -> dst")
            elif 'src' not in edges_df.columns or 'dst' not in edges_df.columns:
                print(f"\n✗ Error: edge columns not found. Available: {edges_df.columns}")
                return
            
            # Convert via Arrow to pandas (Polars -> Arrow is zero-copy, Arrow -> pandas is optimized)
            try:
                print("Converting Polars -> Arrow -> pandas for Graphistry...")
                # Polars uses Arrow internally, so .to_arrow() is zero-copy
                nodes_arrow = nodes_df.to_arrow()
                edges_arrow = edges_df.to_arrow()
                
                print(f"  Arrow nodes table: {nodes_arrow.num_rows:,} rows, {nodes_arrow.num_columns} columns")
                print(f"  Arrow edges table: {edges_arrow.num_rows:,} rows, {edges_arrow.num_columns} columns")
                
                # Convert Arrow -> pandas (optimized path, faster than Polars -> pandas direct)
                nodes_pandas = nodes_arrow.to_pandas()
                edges_pandas = edges_arrow.to_pandas()
                
                self.graph = g.nodes(nodes_pandas, 'id').edges(edges_pandas, 'src', 'dst')
                print("\n✓ Graph created successfully (Polars -> Arrow -> pandas)")
                print("   Note: Arrow intermediate avoids some conversion overhead")
            except Exception as e:
                import traceback
                print(f"\n✗ Graph creation failed: {e}")
                print(f"Traceback:\n{traceback.format_exc()}")
        else:
            print("\n✗ Failed to create graph - missing data")
    
    def execute_gfql(self, query: Dict[str, Any], name: str = "Query") -> Dict[str, Any]:
        """
        Execute a GFQL wire protocol query
        
        Args:
            query: GFQL query in wire protocol format (dict)
            name: Name of the query for logging
            
        Returns:
            Dict with execution results including timing and row count
        """
        start_time = time.time()
        
        print(f"\n{'='*80}")
        print(f"Executing: {name}")
        print(f"{'='*80}")
        print(f"GFQL Wire Protocol Query:")
        print(json.dumps(query, indent=2))
        
        try:
            if self.graph is None:
                raise Exception("Graph not initialized - check data loading")
            
            # Execute GFQL using the wire protocol with the unified gfql() API
            # Deserialize the wire protocol JSON into AST objects
            if isinstance(query, dict) and 'chain' in query:
                chain_ops_json = query['chain']
            else:
                chain_ops_json = query
            
            # Convert each operation from JSON to AST object
            chain_ops = []
            for op_dict in chain_ops_json:
                op_type = op_dict.get('type')
                if op_type == 'Node':
                    # Deserialize Node operation
                    chain_ops.append(ASTNode.from_json(op_dict))
                elif op_type == 'Edge':
                    # Deserialize Edge operation
                    chain_ops.append(ASTEdge.from_json(op_dict))
                else:
                    raise ValueError(f"Unknown operation type: {op_type}")
            
            # Use gfql() instead of deprecated chain()
            result_graph = self.graph.gfql(chain_ops)
            
            # Convert results back to Polars for fast post-processing
            nodes_pl = None
            edges_pl = None
            nodes_count = 0
            edges_count = 0
            
            if hasattr(result_graph, '_nodes') and result_graph._nodes is not None:
                if len(result_graph._nodes) > 0:
                    # Convert pandas -> Arrow -> Polars (optimized path)
                    nodes_arrow = pa.Table.from_pandas(result_graph._nodes)
                    nodes_pl = pl.from_arrow(nodes_arrow)
                    nodes_count = len(nodes_pl)
            
            if hasattr(result_graph, '_edges') and result_graph._edges is not None:
                if len(result_graph._edges) > 0:
                    # Convert pandas -> Arrow -> Polars (optimized path)
                    edges_arrow = pa.Table.from_pandas(result_graph._edges)
                    edges_pl = pl.from_arrow(edges_arrow)
                    edges_count = len(edges_pl)
            
            execution_time = (time.time() - start_time) * 1000
            
            print(f"\n✓ Completed in {execution_time:.2f}ms")
            print(f"  Nodes returned: {nodes_count:,}")
            print(f"  Edges returned: {edges_count:,}")
            
            # Show sample of results if we got any
            if nodes_pl is not None and len(nodes_pl) > 0:
                print(f"\n  Sample nodes:")
                print(f"    Columns: {nodes_pl.columns[:5]}...")
                print(f"    First row: {nodes_pl.head(1)}")
            
            if edges_pl is not None and len(edges_pl) > 0:
                print(f"\n  Sample edges:")
                print(f"    Columns: {edges_pl.columns[:5]}...")
                print(f"    First row: {edges_pl.head(1)}")
            
            return {
                "success": True,
                "node_count": nodes_count,
                "edge_count": edges_count,
                "execution_time_ms": execution_time,
                "error": None,
                "nodes_polars": nodes_pl,
                "edges_polars": edges_pl,
                "graph": result_graph
            }
            
        except Exception as e:
            execution_time = (time.time() - start_time) * 1000
            import traceback
            print(f"\n✗ Failed after {execution_time:.2f}ms")
            print(f"  Error: {e}")
            print(f"\nTraceback:\n{traceback.format_exc()}")
            
            return {
                "success": False,
                "node_count": 0,
                "edge_count": 0,
                "execution_time_ms": execution_time,
                "error": str(e),
                "nodes_polars": None,
                "edges_polars": None,
                "graph": None
            }
    
    def execute_query_file(self, query_file: Path) -> List[Dict[str, Any]]:
        """
        Execute all queries from a JSON file
        
        Args:
            query_file: Path to JSON file containing queries
            
        Returns:
            List of result dictionaries
        """
        with open(query_file) as f:
            data = json.load(f)
        
        queries = data.get("queries", [])
        results = []
        
        print(f"\n{'#'*80}")
        print(f"# GFQL GitLab Query Execution Suite")
        print(f"# Total queries: {len(queries)}")
        print(f"# Data directory: {self.parquet_dir}")
        print(f"{'#'*80}")
        
        for i, query_spec in enumerate(queries, 1):
            name = query_spec.get("name", f"Query {i}")
            description = query_spec.get("description", "")
            gfql = query_spec.get("gfql", {})
            cypher = query_spec.get("cypher", "")
            
            print(f"\n[{i}/{len(queries)}] {name}")
            if description:
                print(f"Description: {description}")
            if cypher:
                print(f"Original Cypher: {cypher}")
            
            result = self.execute_gfql(gfql, name)
            result["name"] = name
            result["description"] = description
            result["cypher"] = cypher
            results.append(result)
        
        return results
    
    def print_summary(self, results: List[Dict[str, Any]]):
        """Print execution summary statistics"""
        
        total = len(results)
        successes = sum(1 for r in results if r["success"])
        failures = total - successes
        
        total_time = sum(r["execution_time_ms"] for r in results)
        avg_time = total_time / total if total > 0 else 0
        
        total_nodes = sum(r.get("node_count", 0) for r in results if r["success"])
        total_edges = sum(r.get("edge_count", 0) for r in results if r["success"])
        
        print(f"\n{'#'*80}")
        print(f"# Execution Summary")
        print(f"{'#'*80}")
        print(f"Total queries:     {total}")
        print(f"Successful:        {successes}")
        print(f"Failed:            {failures}")
        print(f"Total time:        {total_time:.2f}ms")
        print(f"Average time:      {avg_time:.2f}ms")
        print(f"Total nodes:       {total_nodes:,}")
        print(f"Total edges:       {total_edges:,}")
        
        if failures > 0:
            print(f"\nFailed queries:")
            for r in results:
                if not r["success"]:
                    print(f"  - {r['name']}: {r['error']}")
        
        print(f"\nQuery Performance:")
        sorted_results = sorted(results, key=lambda x: x["execution_time_ms"], reverse=True)
        for r in sorted_results[:10]:  # Top 10 slowest
            status = "✓" if r["success"] else "✗"
            nodes = r.get("node_count", 0)
            edges = r.get("edge_count", 0)
            print(f"  {status} {r['name']:<45} {r['execution_time_ms']:>8.2f}ms  (N:{nodes:,} E:{edges:,})")


def main():
    """Main entry point"""
    
    # Parse command line arguments
    if len(sys.argv) < 2:
        print("Usage: python main.py <parquet_dir> [query_file]")
        print("\nExample:")
        print("  python main.py ../../gitlab_test_data_large")
        print("  python main.py ../../gitlab_test_data_large gitlab_queries.json")
        print("\nThe parquet_dir should contain the GitLab parquet files generated by:")
        print("  cargo run --release --bin gitlab_estimation --features gitlab-estimation -- generate")
        sys.exit(1)
    
    parquet_dir = sys.argv[1]
    query_file = Path(sys.argv[2]) if len(sys.argv) > 2 else Path(__file__).parent / "gitlab_queries.json"
    
    if not Path(parquet_dir).exists():
        print(f"Error: Parquet directory does not exist: {parquet_dir}")
        sys.exit(1)
    
    if not query_file.exists():
        print(f"Error: Query file does not exist: {query_file}")
        sys.exit(1)
    
    # Execute queries
    executor = GFQLExecutor(parquet_dir)
    results = executor.execute_query_file(query_file)
    executor.print_summary(results)
    
    # Exit with appropriate code
    failed = sum(1 for r in results if not r["success"])
    sys.exit(1 if failed > 0 else 0)


if __name__ == "__main__":
    main()
