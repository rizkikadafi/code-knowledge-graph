# GKG Second Iteration - Data Model and Query Execution Strategy

## Problem to Solve

A fundamental architectural decision for the Knowledge Graph is how to model our data and orchestrate queries across two distinct systems: the Graph Database (GraphDB) for relationship traversal and the Data Lake (ClickHouse) for property-based filtering. This is not just a technical choice; it is a critical upstream decision that has significant downstream consequences for the system's operational complexity and total cost of ownership.

The chosen strategy directly impacts:
*   **Performance**: How quickly we can answer different types of queries.
*   **Database Management & FinOps**: The degree of data duplication between the graph and the lake directly affects storage costs, backup complexity, and overall financial operations. A "fat node" model (Graph-First) increases storage costs, while a "thin node" model (Lake-First) optimizes storage but requires more complex query orchestration.
*   **Schema Syncing Complexity**: The amount of data replicated into the graph dictates the operational burden of keeping schemas synchronized. Duplicating many properties from the lake into the graph means every upstream schema change requires a corresponding migration and potentially costly data backfill in the graph database.

We must define a clear data model and query execution strategy that balances these trade-offs to build a system that is performant, scalable, and maintainable.

## 3. Solution Requirements

*   **Performance Targets**: The chosen strategy must meet defined performance SLAs for both traversal-heavy queries (e.g., finding multi-hop connections) and property-heavy queries (e.g., filtering issues by multiple labels and assignees).
*   **Cost Efficiency (FinOps)**: The solution must be cost-effective by minimizing unnecessary data duplication across the graph and the lake, thereby reducing storage, backup, and data transfer costs.
*   **Low Operational Overhead**: The data model must be designed to minimize the complexity of schema synchronization. The process for handling upstream schema changes should be simple and impose a low operational burden on the engineering team.
*   **Security and Isolation**: The data model must be compatible with the redaction and authorization architecture. All data nodes in the graph must retain the necessary identifiers to allow the redaction service to perform fine-grained permission checks, ensuring that no query execution strategy can bypass security controls.
*   **Clear Architectural Boundaries**: The roles of the GraphDB and the Data Lake must be explicitly defined to ensure a clean separation of concerns. This makes the system easier to maintain, reason about, and extend in the future.

## 4. Solution Evaluation

We will evaluate two primary competing strategies to meet these requirements. The choice will determine how "wide" or "narrow" the nodes in our graph database will be and how the query orchestration service will behave.

The two strategies are:
1.  **Graph-First (Maximalism)**: In this model, the GraphDB is a near-complete replica of the data. Queries are executed almost entirely within the graph, which contains rich nodes with most of their properties.
2.  **Lake-First (Hybrid/Minimalism)**: This model establishes a clear separation of concerns. The graph contains "narrow" nodes with only structural information, and queries are executed in a multi-stage process that leverages both the lake (for filtering) and the graph (for traversal).

A detailed comparison of these two strategies, including their data models, performance profiles, and implementation details, is available in the [Data Model and Query Execution Design Details](./design.md) document. This analysis will inform our final architectural decision.
