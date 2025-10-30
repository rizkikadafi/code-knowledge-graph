# GKG Second Iteration - Query Layer

## Problem to Solve

The initial version of the Knowledge Graph query layer is complete, providing a functional JSON-to-Cypher translation and execution engine. However, it currently lacks the critical security and authorization controls required for use in a production environment. This epic outlines the work needed to make the query layer secure, scalable, and feature-complete by implementing GitLab's authorization model and hardening the existing components.

The primary guides for this work remain the [Redaction and Security Architecture](../../redaction-security-architecture.md) and [Authorization Analysis](../../authorization-analysis.md) documents.

## 3. Requirements

*   **Security**: Implement the full security model, including coarse-grained namespace filtering (Traversal IDs) and fine-grained resource redaction, to protect against unauthorized data access.
*   **Production Readiness**: Harden the existing components with robust error handling, logging, and metrics. Add safeguards against resource exhaustion.
*   **Feature Completeness**: Extend the JSON schema and translator to support more complex Cypher features, such as `OR` logic, `OPTIONAL MATCH`, and configurable `RETURN` clauses, to unlock more advanced query capabilities.
*   **API Integration**: Ensure the MCP tools for the query layer are well-documented, tested, and easy for client-side developers to consume.

## 4. Action Items by Component

The query layer is a multi-stage pipeline. The following sections define the action items for each component to achieve production readiness.

### Components

#### 1. JSON Schema to Cypher Translator (`ToolTranslator`)
**Status:** Implemented. Translates a JSON `GraphToolCall` into a Cypher query string and includes validation against excessive hops and limits.

**Action Items:**
*   **Enhance Query Capabilities**:
    *   Extend the JSON schema and translator to support branching `MATCH` patterns (e.g., `(a)-->(b), (a)-->(c)`).
    *   Implement support for `OR` conditions and nested logic in `WHERE` clauses.
    *   Add the ability to specify which properties to `RETURN` to optimize payload size.
    *   Introduce support for `WITH` and `OPTIONAL MATCH` clauses for more complex queries.
*   **Hardening**:
    *   Add comprehensive metrics to track translation times and query complexity.
    *   Conduct a security review of the string-building logic to identify and mitigate any potential injection vectors.

#### 2. Traversal ID Security (Prefix-Gated Query Layer)
**Status:** Not Implemented. This is a critical security gap.

**Action Items:**
*   **Implement Traversal ID Injection**: Modify the `QueryingService` to accept Traversal ID prefixes from the upstream Rails service.
*   **Update Cypher Generation**: The `ToolTranslator` must be updated to inject these prefixes into the `WHERE` clause of every query, ensuring all results are automatically scoped to the user's accessible namespaces.
*   **Testing**: Add integration tests that verify that queries with and without valid Traversal IDs return the correct data and that unauthorized access is prevented.

#### 3. Redaction Layer
**Status:** Not Implemented. This is a critical security gap for fine-grained permissions.

**Action Items:**
*   **Build Redaction Client**: Create a new client within the Knowledge Graph service to make batched calls to the internal Rails `/internal/redaction/batch_verify` endpoint.
*   **Integrate Redaction into Query Flow**: After a query is executed, the `QueryingService` must call the redaction client with the result set.
*   **Filter Results**: The service must filter the results based on the access decisions returned by Rails before sending the final payload to the user.
*   **Performance Monitoring**: Add metrics to monitor the latency of redaction calls, as this will be a critical part of the query path.

#### 4. MCP Tools and API
**Status:** Partially Implemented. The basic infrastructure exists but needs to be formalized.

**Action Items:**
*   **Formalize MCP Tool Spec**: Finalize and publish the official JSON schema for the `SDLCGraphQuery` MCP tool.
*   **Add Production-Level Error Handling**: Implement standardized error responses for different failure modes (e.g., translation error, query timeout, authorization denied).
*   **Documentation**: Create comprehensive documentation for developers who will be building clients (e.g., AI agents) that use the query layer API.

### Future Steps - Evauluation of Query Execution Strategy

A key architectural decision is how to distribute the query execution load between the Graph Database (GraphDB) and the Data Lake (ClickHouse). This choice has significant implications for performance, data duplication, and orchestration complexity.
For fine-grained, resource-level permissions (e.g., confidential issues), a redaction layer is 
needed. After a query executes, this layer extracts the type and ID of each result node and makes a 
batched call to a Rails endpoint. This reuses GitLab's existing `Ability.allowed?` logic as the 
single source of truth, filtering out any resources the user is not authorized to see.

For a detailed comparison of the "Graph-First" and "Lake-First" strategies, see the [Data Model and Query Execution Strategy](../data_model/epic.md) document.
