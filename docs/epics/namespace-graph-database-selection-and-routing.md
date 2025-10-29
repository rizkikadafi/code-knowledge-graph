# Epic: Namespace Graph Database Selection and Routing

**Note**: This epic is a work in progress as we are still evaluating the best database technology for the Knowledge Graph.

## 1. Summary

This epic addresses the architectural decision for namespace-level knowledge graph databases, specifically:

- **Database Technology**: In-memory vs disk-based graph databases
- **Request Routing**: Directing queries to the correct namespace database instance
- **Scaling Strategy**: Managing growth as namespace graphs increase

**Status**: Decision pending. This document outlines routing approaches for each database type.

---

## 2. Problem Statement

The Knowledge Graph system requires **per-namespace graph databases** with isolation between top-level GitLab namespaces. Each namespace database contains:

- **Nodes**: Users, Namespaces, Projects, Issues, Merge Requests, Notes, CI/CD entities
- **Relationships**: Authorship, MR closes Issue, Issue links, CI pipeline flows

**Key Questions:**
1. **Routing**: How do queries find the correct database instance?
1. **Scaling**: How do we handle growth (more namespaces, larger graphs)?

---

## 3. Request Routing Architecture

### 3.1. Core Requirements

Given a query targeting namespace `9970`, the system must:

1. **Resolve** namespace ID → database endpoint (<5ms lookup)
2. **Handle reassignment** as graphs grow or nodes fail
3. **Ensure consistency** (same namespace always routes to same database)

---

### 3.2. Routing Registry (NATS KV)

Use **NATS JetStream Key-Value store** as the routing registry.

**KV Key**: `kg/database/namespace/<namespace_id>`

**Value**:
```json
{
  "database": "namespace_9970",
  "database_instance": "instance_1",
  ...
}
```

---

### 3.3. Routing Flow

```mermaid
sequenceDiagram
    participant R as Knowledge Graph
    participant KV as NATS KV
    participant DBN as Database Node
    
    R->>KV: GET kg/database/namespace/9970
    KV-->>R: {database: "...", ...}
    R->>DBN: Execute query
    DBN-->>R: Query results
```

The Knowledge Graph Server maintains a LRU cache to avoid NATS KV lookup on every query.

---

## 4. Routing Differences by Database Type

### 4.1. In-Memory Database Routing

**Architecture**:

```mermaid
flowchart TB
    subgraph Database Node 1
        RAM1[RAM: 128GB]
        NS1[NS 9970<br/>5GB in RAM]
        NS2[NS 1234<br/>8GB in RAM]
    end
    
    subgraph Database Node 2
        RAM2[RAM: 128GB]
        NS3[NS 5678<br/>3GB in RAM]
    end
    
    Router[Knowledge Graph] --> NS1
    Router --> NS2
    Router --> NS3
```

**Key Points**:
- **Capacity-aware assignment**: New namespaces assigned to database node with most free RAM
- **Hard limits**: If namespace grows beyond available RAM, vertical scaling is required
- **Recovery**: On crash, rebuild from Delta Lake (requires routing update during rebuild)

**Namespace Assignment Logic**:
```
if free_ram_on_best_node >= estimated_namespace_size:
    assign_to_node(best_node)
else:
    create_new_worker_node()
```

---

### 4.2. Disk-Based Database Routing

**Architecture**:

```mermaid
flowchart TB
    subgraph Database Node 1
        Disk1[SSD: 2TB]
        NS1[NS 9970<br/>50GB on Disk]
        NS2[NS 1234<br/>80GB on Disk]
    end
    
    subgraph Database 2
        Disk2[SSD: 2TB]
        NS3[NS 5678<br/>120GB on Disk]
    end
    
    Router[Query Router] --> NS1
    Router --> NS2
    Router --> NS3
```

**Key Points**:
- **Higher density**: 50-100 namespaces per node (vs 10-20 for in-memory)
- **Persistent routing**: No rebuild needed on restart; same routing remains valid
- **File-based migration**: Can copy database files between nodes or vertical scale the available disk space

**Namespace Assignment Logic**:
```
if free_disk_on_best_node >= estimated_namespace_size:
    assign_to_node(best_node)
else:
    add_worker_node_with_disk()
```

---

## 5. Scaling Strategies

### 5.1. Capacity-Aware Assignment

**Worker Capacity Tracking** (NATS KV):

**Key**: `kg/database/capacity/<database_instance_id>`

**Value**:
```json
{
  "database_instance_id": "instance_1",
  "total_capacity_bytes": 2000000000000,
  "used_capacity_bytes": 524288000,
  "free_capacity_bytes": 1999475712000,
  "namespace_count": 15,
  "last_heartbeat": "2025-10-29T10:05:00Z"
}
```

**Assignment Algorithm**:
1. Query all database instance capacities from NATS KV
2. Calculate available capacity (total - used)
3. Assign namespace to database instance with most available space
4. Update routing registry with the new database instance ID

---