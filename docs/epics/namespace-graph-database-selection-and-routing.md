Database routing for namespace graphs

**Note**: The database technology is not yet decided. The solution is going to be designed for either in-memory or disk-based database routing as the database technology is not yet decided.

## 1. Goal

To design a routing system that can efficiently direct queries to the correct per-namespace database. The solution must be scalable, resilient, and performant.

## 2. Problem Domain

The Knowledge Graph architecture is based on the principle of data locality, with one isolated graph database for each top-level GitLab namespace. A central query-routing mechanism is required to serve as the entry point for all queries, directing them to the the correct database for the target namespace.

This epic addresses the problem for either in-memory or disk-based database routing as the database technology is not yet decided.

## 3. Key Challenges & Requirements

### 3.1. Namespace Isolation

- **Logical Isolation**: The namespace graphs must be isolated from each other to prevent data leakage, unauthorized access, or unintended interactions between different organizations or teams. Each namespace has its own database instance or dedicated schema.
- **No Cross-Namespace Queries**: The system be built for security by default. Meaning that a user must not be able to query data from other namespaces.
- **Resource Isolation**: Database resources (e.g., memory, CPU, disk) consumed by one namespace must not starve or degrade the service quality provided to others.

### 3.2. Request Routing
- **Low Latency**: The routing lookup (resolving a namespace ID to a database) must be extremely fast to avoid adding significant overhead to queries.
- **Consistency**: All queries for a given namespace must be consistently routed to the correct database instance.
- **Scalability**: The routing system itself must be able to handle a high volume of lookup requests.

### 3.3. Scaling and Capacity Management
- **Growth Management**: As namespace graphs grow in size, the system must have a strategy to handle this growth, whether by scaling vertically (adding more resources to a node) or horizontally (adding more nodes).
- **Capacity-Aware Placement**: The system should intelligently assign new namespaces to database nodes based on available capacity (e.g., RAM or disk space).
- **Rebalancing**: A strategy must be defined for rebalancing namespaces across nodes if one node becomes overloaded or if the overall cluster size changes.

## 4. Proposed Solution

**Note**: The database technology is not yet decided. The solution is going to be designed for either in-memory or disk-based database routing as the database technology is not yet decided.