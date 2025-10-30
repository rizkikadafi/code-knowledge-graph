# Data Model and Query Execution Design Details

This document provides a detailed technical breakdown of the competing query execution strategies for the Knowledge Graph. It expands on the problem statement and proposed solution outlined in the [Data Model and Query Execution Strategy Epic](./epic.md).

## Architectural Design Decision: Query Execution Strategy

A key architectural decision is how to distribute the query execution load between the Graph Database (GraphDB) and the Data Lake (ClickHouse). This choice has significant implications for performance, data duplication, and orchestration complexity. Below is a detailed comparison of two competing strategies.

### Strategy 1: Graph-First (Maximalism)

In this model, the GraphDB is treated as a near-complete replica of the data, containing not just the graph structure but also most of the properties needed for filtering. It aims to answer as much of the query as possible within a single Cypher execution.

*   **Execution Flow**: The `ToolTranslator` receives the JSON query and constructs a single, complex Cypher query that includes both `MATCH` clauses for traversal and `WHERE` clauses for property-based filtering. The resulting Cypher is executed directly against the GraphDB. In a final, optional step, the Knowledge Graph service might query ClickHouse to "hydrate" the results with very long string content (e.g., issue descriptions) that is deemed too large to store in the graph.

*   **Data Model & Operational Impact**: This strategy requires "fat" nodes in the graph, where most queryable columns from ClickHouse are duplicated as properties. This creates a significant operational burden for schema synchronization. Every schema change in an upstream table (e.g., adding a column) necessitates a corresponding migration in the graph database and a potentially costly data backfill.

*   **Performance Profile**:
    *   **Strengths**: This approach can be very fast for queries that are highly selective on graph structure (e.g., "find all 5th-degree connections from this node"). The filtering is applied after the traversal, which is efficient if the traversal itself dramatically reduces the number of nodes.
    *   **Weaknesses**: It performs poorly for queries that are highly selective on properties (e.g., "find all issues created last week with the 'performance' label"). The GraphDB must first load a potentially massive number of `Issue` nodes into memory before it can apply the `created_at` filter, which is something a columnar store like ClickHouse is optimized for.

### Strategy 2: Lake-First (Hybrid/Minimalism)

This strategy establishes a clear separation of concerns, aligning with the "Minimalism" principle. The Data Lake is the primary engine for filtering and data storage, while the GraphDB's sole responsibility is resolving the graph's structure.

*   **Execution Flow**: The query is executed in a three-stage process orchestrated by the Knowledge Graph (GKG) service:

    1.  **Stage 1: Filter (in ClickHouse)**: The GKG service first translates the property filters from the JSON query into a SQL `WHERE` clause. It executes a query against ClickHouse to get a set of *candidate node IDs* that match the filters. This leverages ClickHouse's columnar architecture for rapid filtering over massive datasets.
    2.  **Stage 2: Traverse (in GraphDB)**: The GKG service then constructs a much simpler Cypher query. This query uses the candidate node IDs from Stage 1 to define a starting set of nodes (e.g., `MATCH (n) WHERE n.id IN [...]`). The rest of the query focuses purely on traversing relationships to find the structural connections between these candidate nodes. The result is a "slim subgraph" containing only node IDs, relationship information, and potentially simple structural aggregations (like `count(n)`).
    3.  **Stage 3: Hydrate (in ClickHouse)**: The GKG service gathers all unique node IDs from the slim subgraph and executes a final query against ClickHouse to fetch the full set of properties for these nodes. It then combines the structural data from the GraphDB with the property data from ClickHouse in memory to produce the final, rich result.

*   **Data Model & Operational Impact**: The graph contains "thin" nodes, storing only a stable ID, label, and potentially `traversal_id` for redaction. Schema management for the graph becomes trivial, as changes to most properties in ClickHouse have no impact on the graph's structure. This dramatically reduces operational overhead.

*   **Performance Profile**:
    *   **Strengths**: Highly efficient for queries with selective property filters, as it delegates this work to the purpose-built analytical engine (ClickHouse). The set of nodes passed to the GraphDB is minimized, making the traversal stage significantly faster and less memory-intensive.
    *   **Weaknesses**: Introduces network latency due to multiple round-trips between the GKG service and the databases. The orchestration logic in the GKG service is more complex, requiring careful state management and error handling across the three stages.

### Handling Complex Queries within the Lake-First Strategy

Committing to the Lake-First strategy, where the graph database is guaranteed to contain all unique node identifiers, provides a strong and reliable foundation. However, to handle the full spectrum of graph queries without reverting to a "Graph-First" model for complex cases, the query orchestrator must be more sophisticated than a simple, linear pipeline. Here is how we can address the previously identified "impossible" queries within this paradigm.

**1. Solution for Filters on Traversed Nodes: Query Re-planning**

The challenge with queries where filters apply to traversed nodes (e.g., "find `Issues` related to a `MergeRequest` by a specific author") can be solved by making the orchestrator intelligent enough to re-plan the execution order.

*   **Process**: Instead of naively starting with the first node type mentioned in the query (`Issue`), the orchestrator will inspect the entire query and identify which node has the most selective filters. It will then begin the execution pipeline from that node.
*   **Example Flow**:
    1.  **Inspect**: The orchestrator sees the filter `author_id` is on the `MergeRequest` node.
    2.  **Stage 1: Filter (CH)**: It starts by querying ClickHouse for `MergeRequest` IDs: `SELECT id FROM merge_requests WHERE author_id = ?`.
    3.  **Stage 2: Traverse (GDB)**: It then uses these IDs in a Cypher query to find the connected `Issues`: `MATCH (i:Issue)-[:RELATES_TO]->(mr:MergeRequest) WHERE mr.id IN [...] RETURN i.id`.
    4.  **Stage 3: Hydrate (CH)**: Finally, it fetches the full data for the resulting `Issue` IDs from ClickHouse.

This turns a previously difficult query into an efficient, multi-stage execution by simply reversing the flow based on the query's structure.

**2. Solution for Traversal Constraints: Selective Property Duplication**

Queries that filter on relationship properties (e.g., `WHERE r.is_direct = true`) or on properties of intermediate nodes in a path (e.g., `WHERE intermediate_node.state <> 'closed'`) cannot be resolved by pre-filtering in ClickHouse. For these queries to be efficient, the graph database *must* have this information at traversal time.

*   **The Trade-off**: This does not require abandoning the Lake-First model, but it does require a conscious evolution from pure "Minimalism" to a "Hybrid" model. A small, curated subset of critical properties must be duplicated in the graph database.
*   **What to Duplicate**:
    *   **Relationship Properties**: All properties on relationship tables (e.g., from `issue_links`) should be stored on the edges in the graph. The volume of this data is typically much smaller than node data, making the cost of duplication low.
    *   **Critical Node Properties**: A small, explicit allow-list of node properties that are essential for filtering during traversals (e.g., `state`, `confidential`, `type`) should be stored on the nodes in the graph. Large text fields and most other properties would remain only in ClickHouse.
*   **Impact**: With these critical properties present in the graph, the "Traverse" stage (Stage 2) can now include these filters in the `WHERE` clause of its Cypher query. This allows it to efficiently prune paths and return a much more accurate "slim subgraph" for the final hydration stage, avoiding the need for a full "Graph-First" fallback.

**Execution Flow of the Lake-First Strategy**

```mermaid
sequenceDiagram
    participant LLM as LLM Agent
    participant GKG as Knowledge Graph Service
    participant CH as ClickHouse (Data Lake)
    participant GDB as Graph Database

    LLM->>GKG: Query (JSON)

    GKG->>CH: **Stage 1: Filter**<br>Execute SQL query with WHERE clause to get candidate node IDs

    CH-->>GKG: Return list of node IDs

    GKG->>GDB: **Stage 2: Traverse**<br>Execute Cypher query using node IDs to find relationships and structure

    GDB-->>GKG: Return "slim subgraph" (nodes + relationships)

    GKG->>CH: **Stage 3: Hydrate**<br>Execute SQL query to fetch full data for all nodes in the slim subgraph

    CH-->>GKG: Return full node properties

    GKG->>GKG: Combine structure and properties<br>Perform final aggregations

    GKG-->>LLM: Return final, hydrated graph
```

**Implementation Pseudocode**

The orchestration logic within the Knowledge Graph service would manage this multi-stage process.

```rust
// Pseudocode for the Lake-First orchestration
fn execute_hybrid_query(tool_call: GraphToolCall, traversal_ids: Vec<String>) -> Result<HydratedGraph, Error> {
    // Stage 1: Initial Filtering in ClickHouse
    // Convert the query's filters into a SQL WHERE clause.
    let sql_filters = convert_json_filters_to_sql(&tool_call.filters);
    let candidate_node_ids = clickhouse.query(
        format!("SELECT id FROM issues WHERE {}", sql_filters)
    )?;

    if candidate_node_ids.is_empty() {
        return Ok(HydratedGraph::empty());
    }

    // Stage 2: Structural Traversal in GraphDB
    // Build a minimal Cypher query using the candidate IDs to find connections.
    let cypher_query = build_structural_cypher_query(
        &tool_call.relationships,
        candidate_node_ids,
        traversal_ids
    );
    let slim_subgraph = graph_db.execute(cypher_query)?;

    // Stage 3: Hydration from ClickHouse
    // Collect all unique node IDs from the resulting subgraph.
    let final_node_ids = slim_subgraph.nodes.iter().map(|n| n.id).collect();
    let hydrated_nodes = clickhouse.query(
        format!("SELECT * FROM issues WHERE id IN ({})", final_node_ids.join(", "))
    )?;

    // Combine the graph structure with the rich data from ClickHouse.
    let final_graph = combine_structure_and_data(slim_subgraph, hydrated_nodes);

    Ok(final_graph)
}
```
