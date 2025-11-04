# Q7: Recursive Directory Hierarchy

**Type:** recursive_cte
**Status:** SUCCESS

## Performance Metrics

- **Mean:** 10.06ms
- **Median:** 8.49ms
- **P95:** 20.40ms
- **P99:** 20.40ms
- **Min:** 7.29ms
- **Max:** 20.40ms
- **Std Dev:** 4.02ms
- **Throughput:** 99.40 queries/sec
- **Data Throughput:** 9,940 rows/sec
- **Row Count:** 100
- **Executions:** 10

## SQL Query

```sql
WITH RECURSIVE dir_hierarchy AS (
                    SELECT
                        id,
                        path,
                        name,
                        0 as depth,
                        path as root_path
                    FROM DirectoryNode
                    WHERE path = 'ee'
                    
                    UNION ALL
                    
                    SELECT
                        d.id,
                        d.path,
                        d.name,
                        dh.depth + 1,
                        dh.root_path
                    FROM DirectoryNode d
                    JOIN DirectoryNodeToDirectoryNode rel ON d.id = rel.target_id
                    JOIN dir_hierarchy dh ON rel.source_id = dh.id
                    WHERE dh.depth < 5
                )
                SELECT
                    path,
                    name,
                    depth,
                    root_path
                FROM dir_hierarchy
                WHERE depth > 0
                ORDER BY depth, path
                LIMIT 100
```

## Cypher Equivalent

```cypher
MATCH (root:Directory)-[:DIR_CONTAINS_DIR*1..5]->(child:Directory) WHERE root.path = 'ee' RETURN child.path, child.name, length(path) as depth, root.path as root_path ORDER BY depth, child.path LIMIT 100
```

## EXPLAIN Output

```
┌───────────────────────────┐
│           TOP_N           │
│    ────────────────────   │
│          Top: 100         │
│                           │
│         Order By:         │
│  dir_hierarchy.depth ASC  │
│   dir_hierarchy.path ASC  │
└─────────────┬─────────────┘
┌─────────────┴─────────────┐
│         PROJECTION        │
│    ────────────────────   │
│             #1            │
│             #2            │
│             #3            │
│             #4            │
│                           │
│        ~15340 Rows        │
└─────────────┬─────────────┘
┌─────────────┴─────────────┐
│           FILTER          │
│    ────────────────────   │
│        (depth > 0)        │
│                           │
│        ~15340 Rows        │
└─────────────┬─────────────┘
┌─────────────┴─────────────┐
│          REC_CTE          │
│    ────────────────────   │
│         CTE Name:         │
│       dir_hierarchy       ├──────────────┐
│                           │              │
│       Table Index: 0      │              │
└─────────────┬─────────────┘              │
┌─────────────┴─────────────┐┌─────────────┴─────────────┐
│         PROJECTION        ││         PROJECTION        │
│    ────────────────────   ││    ────────────────────   │
│             id            ││             id            │
│            path           ││            path           │
│            name           ││            name           │
│           depth           ││        (depth + 1)        │
│         root_path         ││         root_path         │
│                           ││                           │
│         ~3068 Rows        ││        ~15340 Rows        │
└─────────────┬─────────────┘└─────────────┬─────────────┘
┌─────────────┴─────────────┐┌─────────────┴─────────────┐
│           FILTER          ││         HASH_JOIN         │
│    ────────────────────   ││    ────────────────────   │
│       (path = 'ee')       ││      Join Type: INNER     │
│                           ││                           │
│                           ││        Conditions:        ├───────────────────────────────────────────┐
│                           ││       source_id = id      │                                           │
│                           ││                           │                                           │
│         ~3068 Rows        ││        ~15340 Rows        │                                           │
└─────────────┬─────────────┘└─────────────┬─────────────┘                                           │
┌─────────────┴─────────────┐┌─────────────┴─────────────┐                             ┌─────────────┴─────────────┐
│        INDEX_SCAN         ││         HASH_JOIN         │                             │         PROJECTION        │
│    ────────────────────   ││    ────────────────────   │                             │    ────────────────────   │
│       DirectoryNode       ││      Join Type: INNER     │                             │             #0            │
│                           ││                           │                             │             #3            │
│        Projections:       ││        Conditions:        │                             │             #4            │
│            path           ││       id = target_id      ├──────────────┐              │                           │
│             id            ││                           │              │              │                           │
│            name           ││        Build Min: 2       │              │              │                           │
│                           ││      Build Max: 15340     │              │              │                           │
│                           ││                           │              │              │                           │
│        ~15340 Rows        ││        ~15340 Rows        │              │              │          ~0 Rows          │
└───────────────────────────┘└─────────────┬─────────────┘              │              └─────────────┬─────────────┘
                             ┌─────────────┴─────────────┐┌─────────────┴─────────────┐┌─────────────┴─────────────┐
                             │         SEQ_SCAN          ││         SEQ_SCAN          ││           FILTER          │
                             │    ────────────────────   ││    ────────────────────   ││    ────────────────────   │
                             │       DirectoryNode       ││DirectoryNodeToDirectoryNod││        (depth < 5)        │
                             │                           ││             e             ││                           │
                             │        Projections:       ││                           ││                           │
                             │             id            ││        Projections:       ││                           │
                             │            path           ││         target_id         ││                           │
                             │            name           ││         source_id         ││                           │
                             │                           ││                           ││                           │
                             │          Filters:         ││                           ││                           │
                             │  id>=2 AND id IS NOT NULL ││                           ││                           │
                             │                           ││                           ││                           │
                             │        ~15340 Rows        ││        ~15318 Rows        ││          ~0 Rows          │
                             └───────────────────────────┘└───────────────────────────┘└─────────────┬─────────────┘
                                                                                       ┌─────────────┴─────────────┐
                                                                                       │        REC_CTE_SCAN       │
                                                                                       │    ────────────────────   │
                                                                                       │        CTE Index: 0       │
                                                                                       │                           │
                                                                                       │          ~0 Rows          │
                                                                                       └───────────────────────────┘

```

