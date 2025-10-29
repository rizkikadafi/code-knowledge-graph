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

Second, the Query Layer in the Knowledge Graph service will accept these traversal prefixes and rewrite the Cypher query to include a `WHERE` clause that filters by `namespace_traversal_ids`. This rewriting happens *after* the core query is translated from JSON, ensuring a clean separation between the translation and authorization-enforcement steps. This provides a powerful, coarse-grained authorization filter, ensuring that queries are scoped only to the data within namespaces the user can access.

**Reference:** [Authorization Flow (Query-Time)](../authorization-analysis.md#4-authorization-flow-query-time) and [Traversal ID Filtering](../redaction-security-architecture.md#1-traversal-id-filtering)

#### 3. Redaction Layer

Traversal IDs provide coarse-grained authorization at the namespace level. For fine-grained, resource-level permissions (e.g., confidential issues, custom roles), a redaction layer is needed. After a query is executed against the graph database, the raw results will be passed to a redaction engine within the Knowledge Graph service.

**Responsibilities:**
*   For each node in the result set, extract its type and ID.
*   Make a batched call to a new internal endpoint in Rails (e.g., `/internal/redaction/batch_verify`) to check if the user has permission to read each resource.
*   Filter out any resources the user is not authorized to see based on the response from Rails.
*   Return the final, filtered result set to the client.

This design ensures that we reuse GitLab's existing `Ability.allowed?` logic as the single source of truth for permissions, avoiding duplication and potential inconsistencies.

**Reference:** [Redaction Layer Deep Dive](../redaction-security-architecture.md#redaction-layer-deep-dive)

#### 4. MCP Tools and API

With the secure query layer in place, we need to expose it to clients. This involves creating the public-facing API for the query layer, which will be a new set of MCP (Machine Common Protocol) tools.

**Work includes:**
*   Defining the MCP tool specification for graph queries, including the JSON schema for requests.
*   Creating the server-side implementation that receives MCP tool calls, passes them to the query layer, and returns the results.
*   Ensuring the API is well-documented and easy to use for developers building AI agents and other clients.

**Reference:** [AGENTS.md](../AGENTS.md) for context on the agent-based architecture.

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
