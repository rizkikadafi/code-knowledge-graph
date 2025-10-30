# Epic 1: Query Layer Architecture

## Problem to Solve

Currently, there is no secure and scalable way to query the Knowledge Graph. We need to build a query layer that can handle complex queries, enforce GitLab's authorization rules, and protect against injection attacks. This layer will serve as the foundation for all user-facing features that leverage the Knowledge Graph, including AI-powered agents and advanced search capabilities.

The query layer must be able to translate a high-level query representation (like JSON schema) into an efficient and safe Cypher query. It must handle user permissions by applying traversal ID filtering and a redaction layer to ensure users only see data they are allowed to see. The architecture should be designed to be scalable and performant, with considerations for session affinity and caching. This epic will also include building out the necessary MCP (Machine Common Protocol) tools and APIs for graph traversal.

The diagrams and architecture from the [Redaction and Security Architecture](../../redaction-security-architecture.md) and [Authorization Analysis](../../authorization-analysis.md) documents will be the primary guides for this work.

## 3. Requirements

*   **Security**: The layer must be protected against Cypher injection attacks and enforce GitLab's authorization rules at both the namespace (coarse-grained) and resource (fine-grained) levels.
*   **Abstraction**: It must provide a stable, high-level interface (e.g., JSON schema) for clients, hiding the complexity of the underlying Cypher queries and database structure.
*   **Scalability & Performance**: The architecture must be scalable and performant, with specific considerations for session affinity and caching to support long-lived agent conversations.
*   **Extensibility**: The system should support future enhancements, such as more complex query patterns (`OR` logic, branching `MATCH`), configurable `RETURN` clauses, and support for `WITH` and `OPTIONAL MATCH`.
*   **API Integration**: The query layer must be exposed to clients via a well-documented set of MCP (Machine Common Protocol) tools.
**Session Affinity**
For long-lived conversations, all requests for a given session must be routed to the same webserver 
instance to maintain context and enable caching.

## 4. Proposed Solution

The proposed query layer sits between the client (e.g., an LLM Agent) and the graph database. It provides a secure, multi-stage pipeline for processing, authorizing, and executing queries.

For a detailed breakdown of the architecture, components, and implementation, see the [Query Layer Design Details](./design.md) document.

### Components

#### 1. JSON Schema to Cypher Translator
To protect against Cypher injection and provide a stable interface, the query layer accepts a structured JSON format instead of raw Cypher. This component is responsible for safely translating the JSON representation into an executable Cypher query.

#### 2. Traversal ID Security and Prefix-Gated Query Layer
This component provides a powerful, coarse-grained authorization filter by injecting namespace-based traversal ID filters into queries, ensuring that results are scoped only to the data within namespaces the user can access.

#### 3. Redaction Layer
For fine-grained, resource-level permissions (e.g., confidential issues), a redaction layer reuses GitLab's existing `Ability.allowed?` logic as the single source of truth to filter results after the initial query.

#### 4. MCP Tools and API
With the secure query layer in place, we need to expose it to clients. This involves creating the public-facing API for the query layer, which will be a new set of MCP (Machine Common Protocol) tools.

**Work includes:**
*   Defining the MCP tool specification for graph queries, including the JSON schema for requests.
*   Creating the server-side implementation that receives MCP tool calls, passes them to the query layer, and returns the results.
*   Ensuring the API is well-documented and easy to use for developers building AI agents and other clients.

**Reference:** [AGENTS.md](../../AGENTS.md) for context on the agent-based architecture.

### Architectural Design Decision: Query Execution Strategy

A key architectural decision is how to distribute the query execution load between the Graph Database (GraphDB) and the Data Lake (ClickHouse). This choice has significant implications for performance, data duplication, and orchestration complexity.
For fine-grained, resource-level permissions (e.g., confidential issues), a redaction layer is 
needed. After a query executes, this layer extracts the type and ID of each result node and makes a 
batched call to a Rails endpoint. This reuses GitLab's existing `Ability.allowed?` logic as the 
single source of truth, filtering out any resources the user is not authorized to see.

For a detailed comparison of the "Graph-First" and "Lake-First" strategies, see the [Data Model and Query Execution Strategy](../data_model/epic.md) document.

### Future Enhancements: Expanding Query Capabilities

While the current `ToolTranslator` is capable of handling a significant range of queries, several advanced Cypher features are not yet supported. Enabling these features will require a coordinated effort to enhance both the LLM's prompting (to generate the correct JSON) and the `ToolTranslator` (to correctly interpret that JSON and build the corresponding Cypher).

The following capabilities are key areas for future development:

1.  **Complex `MATCH` Patterns**: The current implementation is limited to linear paths (e.g., `(a)-->(b)-->(c)`). To support more advanced graph analytics, the JSON schema and the translator must be updated to handle branching patterns where a single node connects to multiple others (e.g., `MATCH (a)-->(b), (a)-->(c)`).

2.  **Flexible `WHERE` Logic**: Currently, all filter conditions are joined with `AND`. The schema should be extended to allow the expression of `OR` conditions and nested logical blocks, giving the LLM the ability to formulate more nuanced queries (e.g., `WHERE (i.state = 'opened' OR i.state = 'closed') AND i.author_id = 123`).

3.  **Configurable `RETURN` Clause**: The `RETURN` clause is currently fixed and returns all properties (`.*`) for every matched node. To optimize query performance and reduce payload size, the schema should be updated to allow the LLM to specify exactly which properties, computed values, or relationship attributes to return.

4.  **`WITH` Clause Support**: The `WITH` clause is a powerful tool for chaining query parts, filtering, and performing intermediate aggregations. The JSON schema and translator will need to be significantly enhanced to support a chained, multi-stage query structure that can be translated into `WITH` clauses.

5.  **`OPTIONAL MATCH` Support**: To enable queries that search for patterns that may or may not exist (the equivalent of a `LEFT JOIN`), the schema needs a way to designate certain match patterns as optional. The `ToolTranslator` can then convert these into `OPTIONAL MATCH` clauses in Cypher.

By incrementally adding support for these features, we will significantly expand the analytical power of the query layer, allowing for more sophisticated and efficient exploration of the Knowledge Graph.
