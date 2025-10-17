# GFQL GitLab Query Test Suite

This package contains GFQL (Graph Query Language) wire protocol queries for testing and benchmarking GitLab data stored in Kuzu.

## Overview

The GitLab estimation benchmark queries have been converted from Cypher to GFQL wire protocol format as defined in the [GFQL Wire Protocol Specification](https://pygraphistry.readthedocs.io/en/latest/gfql/spec/wire_protocol.html).

## Files

- `gitlab_queries.json` - All GitLab benchmark queries in GFQL wire protocol format
- `main.py` - Python executor to run the queries
- `pyproject.toml` - Python project configuration

## Query List

The suite includes 9 queries covering various GitLab patterns:

1. **Issues per project (top 10)** - Find projects with most issues
2. **Most active users by authored issues** - Find users who authored the most issues
3. **Assigned issues count** - Count all issues that are assigned to users
4. **Merge requests closing issues** - Count merge requests that close issues
5. **Issues in milestones (top 5)** - Find milestones with most issues
6. **Epic to issues relationship (top 5)** - Find epics with most issues
7. **Project -> Issue -> Assignee chain** - Find specific project's issues and their assignees
8. **Issue neighbors within 2 hops** - Find all nodes connected to a specific issue within 2 hops
9. **Issue -> Issue -> Assignee -> Group chain** - Complex chain from issue through related issue to assignee's group

## Setup

First, generate the GitLab test data as parquet files:

```bash
# Generate test data to parquet files
cd /Users/michaelusachenko/Desktop/Code/knowledge-graph
cargo run --release --bin gitlab_estimation --features gitlab-estimation -- generate
```

This will create a `gitlab_test_data` directory with all the parquet files.

## Usage

The script uses Graphistry's GFQL engine to execute queries directly from parquet files - no database needed!

### Run the GFQL query executor

```bash
cd packages/gfql-test
python main.py <parquet_dir> [query_file]
```

### Examples

```bash
# Use default query file (gitlab_queries.json) with generated data
python main.py ../../gitlab_test_data

# Or use large dataset if you generated it
python main.py ../../gitlab_test_data_large

# Specify a custom query file
python main.py ../../gitlab_test_data custom_queries.json
```

### How It Works

The script:
1. Loads all GitLab nodes and edges from parquet files **using Polars** (blazingly fast!)
2. Converts to Apache Arrow for zero-copy interop with Graphistry
3. Creates a Graphistry graph object
4. Executes GFQL queries using the wire protocol format
5. Reports timing and result statistics

**Why Polars?** Polars is 5-10x faster than Pandas for parquet I/O and uses Apache Arrow internally for efficient zero-copy data interchange.

## Query Format Example

Each query in `gitlab_queries.json` follows the GFQL wire protocol format:

```json
{
  "name": "Issues per project (top 10)",
  "description": "Find projects with most issues",
  "gfql": {
    "type": "Chain",
    "chain": [
      {
        "type": "Node",
        "name": "i",
        "filter_dict": {
          "_label": "GitLabIssue"
        }
      },
      {
        "type": "Edge",
        "direction": "forward",
        "edge_match": {
          "_label": "BELONGS_TO_PROJECT"
        }
      },
      {
        "type": "Node",
        "name": "p",
        "filter_dict": {
          "_label": "GitLabProject"
        }
      }
    ]
  },
  "cypher": "MATCH (i:GitLabIssue)-[:BELONGS_TO_PROJECT]->(p:GitLabProject) RETURN p.name, count(i) as issue_count ORDER BY issue_count DESC LIMIT 10"
}
```

## GFQL Wire Protocol Mapping

The Cypher patterns are mapped to GFQL as follows:

| Cypher | GFQL Wire Protocol |
|--------|-------------------|
| `MATCH (n:Label)` | `{"type": "Node", "filter_dict": {"_label": "Label"}}` |
| `(n {prop: value})` | `{"type": "Node", "filter_dict": {"prop": value}}` |
| `-[:REL]->` | `{"type": "Edge", "direction": "forward", "edge_match": {"_label": "REL"}}` |
| `<-[:REL]-` | `{"type": "Edge", "direction": "reverse", "edge_match": {"_label": "REL"}}` |
| `-[:REL]-` | `{"type": "Edge", "direction": "any", "edge_match": {"_label": "REL"}}` |
| `-[r*1..2]-` | `{"type": "Edge", "direction": "any", "hops_min": 1, "hops_max": 2}` |

## Next Steps

To integrate with an actual GFQL execution engine, you would:

1. Install Graphistry: `pip install graphistry`
2. Load your Kuzu data into a format Graphistry can read (e.g., via PyArrow/Pandas)
3. Execute GFQL queries using `g.gfql()` or the wire protocol API
4. Process and analyze results

## References

- [GFQL Wire Protocol Specification](https://pygraphistry.readthedocs.io/en/latest/gfql/spec/wire_protocol.html)
- [GFQL Language Specification](https://pygraphistry.readthedocs.io/en/latest/gfql/spec/language.html)
- [PyGraphistry Documentation](https://pygraphistry.readthedocs.io/)
- [Cypher to GFQL Mapping](https://pygraphistry.readthedocs.io/en/latest/gfql/spec/cypher_to_gfql.html)

