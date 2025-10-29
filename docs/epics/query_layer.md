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

To protect against Cypher injection and to provide a stable interface for clients, we will not expose the Cypher endpoint directly. Instead, we'll accept a JSON-based query format. This component is responsible for translating this JSON representation into a safe, parameterized Cypher query.

**Responsibilities:**
*   Validate the incoming JSON against a predefined schema.
*   Allow only a whitelisted set of node types, relationship types, and filter properties.
*   Forbid custom `RETURN` clauses, `DELETE`, or `UPDATE` operations.
*   Construct a valid Cypher query from the JSON input.
*   Inject system-controlled properties into the `RETURN` clause (e.g., `id`, `type`, `project_id`) to support the downstream redaction layer.

**Reference:** [LLM Query Schema Control](../redaction-security-architecture.md#3-llm-query-schema-control)

#### 2. Traversal ID Security and Prefix-Gated Query Layer

To enforce namespace-level permissions efficiently, we will use traversal IDs. This is a two-part mechanism.

First, the GitLab Rails backend will be responsible for taking a user's OAuth token, determining their namespace memberships, and returning a compressed set of traversal ID prefixes using a trie structure. This logic should mirror the proven implementation in Rails (`lib/namespaces/traversal/trie_node.rb`).

Second, the Query Layer in the Knowledge Graph service will accept these traversal prefixes and rewrite the Cypher query to include a `WHERE` clause that filters by `namespace_traversal_ids`. This provides a powerful, coarse-grained authorization filter, ensuring that queries are scoped only to the data within namespaces the user can access.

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

### Deployment and Operational Considerations

#### Session Affinity

For long-lived conversations with agents (which will use the query layer), it's important that all requests for a given session are routed to the same webserver instance. This is crucial for maintaining context and for potential caching strategies. This will require configuring the load balancer/ingress to use session affinity (e.g., based on `CLIENT_IP` or a session cookie). This is a configuration task but is critical for the stability and performance of the system.

**Reference:** The `gkg_as_a_service_experiment.md` mentions the need for session affinity for MCP clients.
