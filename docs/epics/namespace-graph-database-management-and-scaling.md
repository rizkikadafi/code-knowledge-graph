# Namespace Graph Database Management and Scaling

**Note**: The database technology is not yet decided. The solution is going to be designed for either in-memory or disk-based database management as the database technology is not yet decided.

## 1. Goal

To design a system for managing the lifecycle of per-namespace graph databases. This includes initial creation, resource-aware placement, maintaining a registry of database locations and ensuring the system can scale with the data growth.

## 2. Problem Domain

The Knowledge Graph architecture is based on the principle of data locality, with one isolated graph database for each top-level GitLab namespace. A robust management system is required to handle the creation, routing, and scaling of these individual databases.

This epic addresses the problem for either in-memory or disk-based databases, as the underlying technology is not yet decided.

## 3. Key Challenges & Requirements

### 3.1. Namespace Isolation

- **Logical Isolation**: The namespace graphs must be isolated from each other to prevent data leakage, unauthorized access, or unintended interactions between different organizations or teams. Each namespace has its own database instance or dedicated schema.
- **No Cross-Namespace Queries**: The system be built for security by default. Meaning that a user must not be able to query data from other namespaces.
- **Resource Isolation**: Database resources (e.g., memory, CPU, disk) consumed by one namespace must not starve or degrade the service quality provided to others.

### 3.2. Database Lifecycle & Placement
- **Initial Creation**: The system must automatically create a new graph database for a namespace upon receiving the initial data snapshot.
- **Resource-Aware Placement**: New databases must be intelligently assigned to nodes based on available capacity (e.g., RAM or disk space) to prevent overloading any single instance.
- **Database Registry**: A central registry (likely a Key-Value store) must store the location and metadata for each per-namespace database. This information is critical for subsequent data updates and for enabling query routing.

### 3.3. Scaling and Capacity Management
- **Growth Management**: As namespace graphs grow in size, the system must have a strategy to handle this growth, whether by scaling vertically (adding more resources to a node) or horizontally (adding more nodes).
- **Capacity-Aware Placement**: The system should intelligently assign new namespaces to database nodes based on available capacity (e.g., RAM or disk space).
- **Rebalancing**: A strategy must be defined for rebalancing namespaces across nodes if one node becomes overloaded or if the overall cluster size changes.

### 3.4. Request Routing
- **Low Latency**: The routing lookup (resolving a namespace ID to a database) must be extremely fast to avoid adding significant overhead to queries.
- **Consistency**: All queries for a given namespace must be consistently routed to the correct database instance.
- **Scalability**: The routing system itself must be able to handle a high volume of lookup requests.

## 4. Proposed Solution

**Note**: The database technology is not yet decided. The solution is going to be designed for either in-memory or disk-based database management as the database technology is not yet decided.