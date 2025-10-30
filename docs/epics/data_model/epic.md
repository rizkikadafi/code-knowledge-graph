# Epic: Data Model and Query Execution Strategy

## Problem to Solve

A key architectural decision for the Knowledge Graph is determining how to model the graph data and execute queries across both the Graph Database (GraphDB) and the Data Lake (ClickHouse). The GraphDB excels at traversing relationships, while the Data Lake is optimized for fast, property-based filtering on large datasets.

The choice of strategy has significant implications for:
*   **Performance**: How quickly can we answer different types of queries?
*   **Data Duplication**: How much data must be stored in both the graph and the lake?
*   **Operational Complexity**: How difficult is it to manage schema synchronization and data backfills?

We need to define a clear data model and query execution strategy that balances these trade-offs to ensure the system is performant, scalable, and maintainable.

## Proposed Solution

We will evaluate two primary competing strategies for query execution. The choice will determine how "fat" or "thin" the nodes in our graph database will be and how the query orchestration service will behave.

The two strategies are:
1.  **Graph-First (Maximalism)**: In this model, the GraphDB is a near-complete replica of the data. Queries are executed almost entirely within the graph, which contains rich nodes with most of their properties.
2.  **Lake-First (Hybrid/Minimalism)**: This model establishes a clear separation of concerns. The graph contains "thin" nodes with only structural information, and queries are executed in a multi-stage process that leverages both the lake (for filtering) and the graph (for traversal).

A detailed comparison of these two strategies, including their data models, performance profiles, and implementation details, is available in the [Data Model and Query Execution Design Details](./design.md) document. This analysis will inform our final architectural decision.
