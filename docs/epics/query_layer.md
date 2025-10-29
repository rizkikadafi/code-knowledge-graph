# Epic 1: Query Layer Architecture

## Problem to Solve

Currently, there is no secure and scalable way to query the Knowledge Graph. We need to build a query layer that can handle complex queries, enforce GitLab's authorization rules, and protect against injection attacks. This layer will serve as the foundation for all user-facing features that leverage the Knowledge Graph, including AI-powered agents and advanced search capabilities.

The query layer must be able to translate a high-level query representation (like JSON schema) into an efficient and safe Cypher query. It must handle user permissions by applying traversal ID filtering and a redaction layer to ensure users only see data they are allowed to see. The architecture should be designed to be scalable and performant, with considerations for session affinity and caching. This epic will also include building out the necessary MCP (Machine Common Protocol) tools and APIs for graph traversal.

The diagrams and architecture from the [Redaction and Security Architecture](../redaction-security-architecture.md) and [Authorization Analysis](../authorization-analysis.md) documents will be the primary guides for this work.

## Proposed Architecture

The proposed query layer sits between the client (e.g., an LLM Agent) and the graph database. It provides a secure, multi-stage pipeline for processing, authorizing, and executing queries.

```mermaid
sequenceDiagram
    autonumber

    participant LLM as LLM Agent
    participant Rails as GitLab Rails
    participant GKG as Knowledge Graph Service
    participant DB as Graph Database

    LLM->>Rails: MCP tool call: SDLCGraphQuery with OAuth token
    Rails->>Rails: Verify OAuth token & get user
    Rails->>Rails: Calculate Traversal ID Prefixes for user
    Rails->>GKG: Forward query (JSON) + Traversal IDs

    GKG->>GKG: 1. Validate JSON against schema
    GKG->>GKG: 2. Translate JSON to safe Cypher
    GKG->>GKG: 3. Inject Traversal ID filters into Cypher WHERE clause
    GKG->>DB: Execute secure Cypher query
    DB-->>GKG: Return raw result nodes

    GKG->>Rails: 4. Redaction: POST /internal/redaction/batch_verify
    Rails-->>GKG: Return access decisions for each node
    GKG->>GKG: Filter results based on decisions

    GKG-->>LLM: Return sanitized, authorized results
```

### Components

#### 1. JSON Schema to Cypher Translator

To protect against Cypher injection and provide a stable interface, the query layer accepts a structured JSON format instead of raw Cypher. This component is responsible for safely translating the JSON representation into an executable Cypher query.

**Current Implementation:**

The current prototype uses a `ToolTranslator` that deserializes the incoming JSON into a strictly-defined `GraphToolCall` Rust struct. It then programmatically builds a Cypher query string by iterating over the structures defined in the tool call. This approach includes basic safety measures such as sanitizing variable names to prevent conflicts with reserved keywords and correctly formatting literal values.

While this string-building method provides a baseline level of safety by controlling the query's structure, it is not impervious to sophisticated injection attacks.

**Proposed Enhancements:**

To create an ironclad defense against injection, we will evolve the translator to eliminate raw string construction in favor of a more robust, multi-stage process. We can approach this with two levels of enhancement:

**Hardening the String-Based Translator (Incremental Improvement)**

This approach maintains the current string-building architecture but adds more rigorous checks before and after translation to reduce risk. While safer than the current implementation, it is less foolproof than a full AST-based approach.

*   **Strict Pre-Validation**: Rigorously validate all identifiers for nodes, relationships, and properties against a predefined allow-list. As an additional safeguard, the JSON parser should be configured to strip any unknown keys from the payload, ensuring that only explicitly allowed fields are processed.
*   **Post-Generation Validation**: After generating the final Cypher string, use lightweight checks (e.g., regular expressions) to ensure the query structure is sound and doesn't contain common injection patterns like statement terminators.

```rust
// Pseudocode for a hardened string-building approach
fn translate_with_hardening(tool_call: GraphToolCall) -> Result<String, Error> {
    // 1. The JSON deserialization into the strictly-typed GraphToolCall
    //    already serves as the primary validation. We can add allow-lists
    //    for properties here as an extra check.
    for node in &tool_call.nodes {
        if !is_label_allowed(&node.label) {
            return Err(format!("Disallowed node label: {}", node.label));
        }
        for property in node.filters.keys() {
            if !is_property_allowed(property) {
                return Err(format!("Disallowed filter property: {}", property));
            }
        }
    }
    // ... validate relationships, etc.

    // 2. Build the query string using the existing safe-construction logic
    let query_string = build_cypher_string_safely(tool_call);

    // 3. Post-generation sanity check for query structure
    if query_string.matches(';').count() > 0 {
        return Err("Query contains unexpected statement terminators.");
    }

    Ok(query_string)
}
```

**Reference:** [LLM Query Schema Control](../redaction-security-architecture.md#3-llm-query-schema-control)

#### 2. Traversal ID Security and Prefix-Gated Query Layer

To enforce namespace-level permissions efficiently, we will use traversal IDs. This is a two-part mechanism.

First, the GitLab Rails backend will be responsible for taking a user's OAuth token, determining their namespace memberships, and returning a compressed set of traversal ID prefixes using a trie structure. This logic should mirror the proven implementation in Rails (`lib/namespaces/traversal/trie_node.rb`).

Second, the Query Layer in the Knowledge Graph service will accept these traversal prefixes and apply them as a coarse-grained authorization filter. The exact application depends on the chosen query strategy:

*   **For the Graph-First Strategy**: The `namespace_traversal_ids` are injected directly into the `WHERE` clause of the single, comprehensive Cypher query that is sent to the GraphDB.
*   **For the Lake-First Strategy**: The traversal IDs are used as a defense-in-depth mechanism. They are applied first to the SQL query in **Stage 1** to pre-filter nodes in ClickHouse, and then applied *again* to the Cypher query in **Stage 2** to ensure the structural traversal does not leak any data from unauthorized namespaces.

This provides a powerful, coarse-grained authorization filter, ensuring that queries are scoped only to the data within namespaces the user can access.

**Reference:** [Authorization Flow (Query-Time)](../authorization-analysis.md#4-authorization-flow-query-time) and [Traversal ID Filtering](../redaction-security-architecture.md#1-traversal-id-filtering)

#### 3. Redaction Layer

Traversal IDs provide coarse-grained authorization at the namespace level. For fine-grained, resource-level permissions (e.g., confidential issues, custom roles), a redaction layer is needed. The implementation of this layer varies depending on the query strategy.

*   **For the Graph-First Strategy**: After the single Cypher query is executed, the rich result set from the GraphDB is passed to a redaction engine. This engine extracts the type and ID of each node, makes a batched call to the Rails `batch_verify` endpoint, and filters out any resources the user is not authorized to see.

*   **For the Lake-First Strategy**: The redaction step is performed as an intermediate optimization. The "slim subgraph" returned from the GraphDB in **Stage 2**, which contains only node IDs and structural information, is redacted first. By verifying access at this stage, we can remove unauthorized nodes *before* proceeding to the expensive hydration step (Stage 3). This prevents the service from wasting resources fetching data from ClickHouse that would only be discarded.

In both cases, the design ensures that we reuse GitLab's existing `Ability.allowed?` logic as the single source of truth for permissions, avoiding duplication and potential inconsistencies.

**Reference:** [Redaction Layer Deep Dive](../redaction-security-architecture.md#redaction-layer-deep-dive)

#### 4. MCP Tools and API

With the secure query layer in place, we need to expose it to clients. This involves creating the public-facing API for the query layer, which will be a new set of MCP (Machine Common Protocol) tools.

**Work includes:**
*   Defining the MCP tool specification for graph queries, including the JSON schema for requests.
*   Creating the server-side implementation that receives MCP tool calls, passes them to the query layer, and returns the results.
*   Ensuring the API is well-documented and easy to use for developers building AI agents and other clients.

**Reference:** [AGENTS.md](../AGENTS.md) for context on the agent-based architecture.

### Architectural Design Decision: Query Execution Strategy

A key architectural decision is how to distribute the query execution load between the Graph Database (GraphDB) and the Data Lake (ClickHouse). This choice has significant implications for performance, data duplication, and orchestration complexity. Below is a detailed comparison of two competing strategies.

#### Strategy 1: Graph-First (Maximalism)

In this model, the GraphDB is treated as a near-complete replica of the data, containing not just the graph structure but also most of the properties needed for filtering. It aims to answer as much of the query as possible within a single Cypher execution.

*   **Execution Flow**: The `ToolTranslator` receives the JSON query and constructs a single, complex Cypher query that includes both `MATCH` clauses for traversal and `WHERE` clauses for property-based filtering. The resulting Cypher is executed directly against the GraphDB. In a final, optional step, the Knowledge Graph service might query ClickHouse to "hydrate" the results with very long string content (e.g., issue descriptions) that is deemed too large to store in the graph.

*   **Data Model & Operational Impact**: This strategy requires "fat" nodes in the graph, where most queryable columns from ClickHouse are duplicated as properties. This creates a significant operational burden for schema synchronization. Every schema change in an upstream table (e.g., adding a column) necessitates a corresponding migration in the graph database and a potentially costly data backfill.

*   **Performance Profile**:
    *   **Strengths**: This approach can be very fast for queries that are highly selective on graph structure (e.g., "find all 5th-degree connections from this node"). The filtering is applied after the traversal, which is efficient if the traversal itself dramatically reduces the number of nodes.
    *   **Weaknesses**: It performs poorly for queries that are highly selective on properties (e.g., "find all issues created last week with the 'performance' label"). The GraphDB must first load a potentially massive number of `Issue` nodes into memory before it can apply the `created_at` filter, which is something a columnar store like ClickHouse is optimized for.

#### Strategy 2: Lake-First (Hybrid/Minimalism)

This strategy establishes a clear separation of concerns, aligning with the "Minimalism" principle. The Data Lake is the primary engine for filtering and data storage, while the GraphDB's sole responsibility is resolving the graph's structure.

*   **Execution Flow**: The query is executed in a three-stage process orchestrated by the Knowledge Graph (GKG) service:

    1.  **Stage 1: Filter (in ClickHouse)**: The GKG service first translates the property filters from the JSON query into a SQL `WHERE` clause. It executes a query against ClickHouse to get a set of *candidate node IDs* that match the filters. This leverages ClickHouse's columnar architecture for rapid filtering over massive datasets.
    2.  **Stage 2: Traverse (in GraphDB)**: The GKG service then constructs a much simpler Cypher query. This query uses the candidate node IDs from Stage 1 to define a starting set of nodes (e.g., `MATCH (n) WHERE n.id IN [...]`). The rest of the query focuses purely on traversing relationships to find the structural connections between these candidate nodes. The result is a "slim subgraph" containing only node IDs, relationship information, and potentially simple structural aggregations (like `count(n)`).
    3.  **Stage 3: Hydrate (in ClickHouse)**: The GKG service gathers all unique node IDs from the slim subgraph and executes a final query against ClickHouse to fetch the full set of properties for these nodes. It then combines the structural data from the GraphDB with the property data from ClickHouse in memory to produce the final, rich result.

*   **Data Model & Operational Impact**: The graph contains "thin" nodes, storing only a stable ID, label, and potentially `traversal_id` for redaction. Schema management for the graph becomes trivial, as changes to most properties in ClickHouse have no impact on the graph's structure. This dramatically reduces operational overhead.

*   **Performance Profile**:
    *   **Strengths**: Highly efficient for queries with selective property filters, as it delegates this work to the purpose-built analytical engine (ClickHouse). The set of nodes passed to the GraphDB is minimized, making the traversal stage significantly faster and less memory-intensive.
    *   **Weaknesses**: Introduces network latency due to multiple round-trips between the GKG service and the databases. The orchestration logic in the GKG service is more complex, requiring careful state management and error handling across the three stages.

#### Handling Complex Queries within the Lake-First Strategy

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
    // The WHERE clause is now much simpler, focusing on the ID set and traversal IDs.
    let cypher_query = build_structural_cypher_query(
        &tool_call.relationships,
        candidate_node_ids,
        traversal_ids
    );
    // The result contains only IDs and relationships, and perhaps simple counts.
    let slim_subgraph = graph_db.execute(cypher_query)?;

    // Stage 3: Hydration from ClickHouse
    // Collect all unique node IDs from the resulting subgraph.
    let final_node_ids = slim_subgraph.nodes.iter().map(|n| n.id).collect();
    let hydrated_nodes = clickhouse.query(
        format!("SELECT * FROM issues WHERE id IN ({})", final_node_ids.join(", "))
    )?;

    // Combine the graph structure with the rich data from ClickHouse.
    // More complex aggregations can be performed in memory here if needed.
    let final_graph = combine_structure_and_data(slim_subgraph, hydrated_nodes);

    Ok(final_graph)
}
```


### Future Enhancements: Expanding Query Capabilities

While the current `ToolTranslator` is capable of handling a significant range of queries, several advanced Cypher features are not yet supported. Enabling these features will require a coordinated effort to enhance both the LLM's prompting (to generate the correct JSON) and the `ToolTranslator` (to correctly interpret that JSON and build the corresponding Cypher).

The following capabilities are key areas for future development:

1.  **Complex `MATCH` Patterns**: The current implementation is limited to linear paths (e.g., `(a)-->(b)-->(c)`). To support more advanced graph analytics, the JSON schema and the translator must be updated to handle branching patterns where a single node connects to multiple others (e.g., `MATCH (a)-->(b), (a)-->(c)`).

2.  **Flexible `WHERE` Logic**: Currently, all filter conditions are joined with `AND`. The schema should be extended to allow the expression of `OR` conditions and nested logical blocks, giving the LLM the ability to formulate more nuanced queries (e.g., `WHERE (i.state = 'opened' OR i.state = 'closed') AND i.author_id = 123`).

3.  **Configurable `RETURN` Clause**: The `RETURN` clause is currently fixed and returns all properties (`.*`) for every matched node. To optimize query performance and reduce payload size, the schema should be updated to allow the LLM to specify exactly which properties, computed values, or relationship attributes to return.

4.  **`WITH` Clause Support**: The `WITH` clause is a powerful tool for chaining query parts, filtering, and performing intermediate aggregations. The JSON schema and translator will need to be significantly enhanced to support a chained, multi-stage query structure that can be translated into `WITH` clauses.

5.  **`OPTIONAL MATCH` Support**: To enable queries that search for patterns that may or may not exist (the equivalent of a `LEFT JOIN`), the schema needs a way to designate certain match patterns as optional. The `ToolTranslator` can then convert these into `OPTIONAL MATCH` clauses in Cypher.

By incrementally adding support for these features, we will significantly expand the analytical power of the query layer, allowing for more sophisticated and efficient exploration of the Knowledge Graph.

### Deployment and Operational Considerations

#### Session Affinity

For long-lived conversations with agents (which will use the query layer), it's important that all requests for a given session are routed to the same webserver instance. This is crucial for maintaining context and for potential caching strategies. This will require configuring the load balancer/ingress to use session affinity (e.g., based on `CLIENT_IP` or a session cookie). This is a configuration task but is critical for the stability and performance of the system.

**Reference:** The `gkg_as_a_service_experiment.md` mentions the need for session affinity for MCP clients.
