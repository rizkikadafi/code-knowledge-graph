# Q6: Recursive Directory Tree

**Type:** recursive_cte
**Status:** SUCCESS

## Performance Metrics

- **Mean:** 22.72ms
- **Median:** 21.25ms
- **P95:** 32.76ms
- **P99:** 32.76ms
- **Min:** 20.78ms
- **Max:** 32.76ms
- **Std Dev:** 3.69ms
- **Throughput:** 44.02 queries/sec
- **Data Throughput:** 4,402 rows/sec
- **Row Count:** 100
- **Executions:** 10

## SQL Query

```sql
WITH RECURSIVE dir_tree AS (
                    SELECT id, path, name
                    FROM DirectoryNode
                    WHERE path = 'ee'
                    
                    UNION ALL
                    
                    SELECT d.id, d.path, d.name
                    FROM DirectoryNode d
                    JOIN DirectoryNodeToDirectoryNode rel ON d.id = rel.target_id
                    JOIN dir_tree dt ON rel.source_id = dt.id
                )
                SELECT DISTINCT
                    f.id,
                    f.name,
                    f.path,
                    f.language,
                    f.extension
                FROM dir_tree dt
                JOIN DirectoryNodeToFileNode rel ON dt.id = rel.source_id
                JOIN FileNode f ON rel.target_id = f.id
                ORDER BY f.path
                LIMIT 100
```

## Cypher Equivalent

```cypher
MATCH (root:Directory)-[:DIR_CONTAINS_DIR*0..]->(d:Directory)-[:DIR_CONTAINS_FILE]->(f:File) WHERE root.path = 'ee' RETURN f ORDER BY f.path LIMIT 100
```

## EXPLAIN Output

```
┌───────────────────────────┐
│           TOP_N           │
│    ────────────────────   │
│          Top: 100         │
│    Order By: f.path ASC   │
└─────────────┬─────────────┘
┌─────────────┴─────────────┐
│         PROJECTION        │
│    ────────────────────   │
│__internal_decompress_integ│
│     ral_integer(#0, 1)    │
│             #1            │
│             #2            │
│__internal_decompress_strin│
│           g(#3)           │
│__internal_decompress_strin│
│           g(#4)           │
│                           │
│        ~59299 Rows        │
└─────────────┬─────────────┘
┌─────────────┴─────────────┐
│       HASH_GROUP_BY       │
│    ────────────────────   │
│          Groups:          │
│             #0            │
│             #1            │
│             #2            │
│             #3            │
│             #4            │
│                           │
│        ~59299 Rows        │
└─────────────┬─────────────┘
┌─────────────┴─────────────┐
│         PROJECTION        │
│    ────────────────────   │
│             id            │
│            name           │
│            path           │
│          language         │
│         extension         │
│                           │
│        ~59299 Rows        │
└─────────────┬─────────────┘
┌─────────────┴─────────────┐
│         PROJECTION        │
│    ────────────────────   │
│__internal_compress_integra│
│     l_usmallint(#0, 1)    │
│             #1            │
│             #2            │
│__internal_compress_string_│
│        hugeint(#3)        │
│__internal_compress_string_│
│        ubigint(#4)        │
│                           │
│        ~59299 Rows        │
└─────────────┬─────────────┘
┌─────────────┴─────────────┐
│         PROJECTION        │
│    ────────────────────   │
│             id            │
│            name           │
│            path           │
│          language         │
│         extension         │
│                           │
│        ~59299 Rows        │
└─────────────┬─────────────┘
┌─────────────┴─────────────┐
│         HASH_JOIN         │
│    ────────────────────   │
│      Join Type: INNER     │
│                           │
│        Conditions:        │
│       id = target_id      ├──────────────┐
│                           │              │
│        Build Min: 1       │              │
│      Build Max: 59299     │              │
│                           │              │
│        ~59299 Rows        │              │
└─────────────┬─────────────┘              │
┌─────────────┴─────────────┐┌─────────────┴─────────────┐
│         SEQ_SCAN          ││         HASH_JOIN         │
│    ────────────────────   ││    ────────────────────   │
│          FileNode         ││      Join Type: INNER     │
│                           ││                           │
│                           ││        Conditions:        ├──────────────┐
│                           ││       source_id = id      │              │
│                           ││                           │              │
│        ~59299 Rows        ││        ~59288 Rows        │              │
└───────────────────────────┘└─────────────┬─────────────┘              │
                             ┌─────────────┴─────────────┐┌─────────────┴─────────────┐
                             │         SEQ_SCAN          ││          REC_CTE          │
                             │    ────────────────────   ││    ────────────────────   │
                             │  DirectoryNodeToFileNode  ││     CTE Name: dir_tree    ├──────────────┐
                             │                           ││       Table Index: 0      │              │
                             │        ~59288 Rows        ││                           │              │
                             └───────────────────────────┘└─────────────┬─────────────┘              │
                                                          ┌─────────────┴─────────────┐┌─────────────┴─────────────┐
                                                          │         PROJECTION        ││         PROJECTION        │
                                                          │    ────────────────────   ││    ────────────────────   │
                                                          │             id            ││             id            │
                                                          │            path           ││            path           │
                                                          │            name           ││            name           │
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
                                                          │        INDEX_SCAN         ││         HASH_JOIN         │                             │        REC_CTE_SCAN       │
                                                          │    ────────────────────   ││    ────────────────────   │                             │    ────────────────────   │
                                                          │       DirectoryNode       ││      Join Type: INNER     │                             │        CTE Index: 0       │
                                                          │                           ││                           │                             │                           │
                                                          │        Projections:       ││        Conditions:        │                             │                           │
                                                          │            path           ││       id = target_id      ├──────────────┐              │                           │
                                                          │             id            ││                           │              │              │                           │
                                                          │            name           ││        Build Min: 2       │              │              │                           │
                                                          │                           ││      Build Max: 15340     │              │              │                           │
                                                          │                           ││                           │              │              │                           │
                                                          │        ~15340 Rows        ││        ~15340 Rows        │              │              │          ~0 Rows          │
                                                          └───────────────────────────┘└─────────────┬─────────────┘              │              └───────────────────────────┘
                                                                                       ┌─────────────┴─────────────┐┌─────────────┴─────────────┐
                                                                                       │         SEQ_SCAN          ││         SEQ_SCAN          │
                                                                                       │    ────────────────────   ││    ────────────────────   │
                                                                                       │       DirectoryNode       ││DirectoryNodeToDirectoryNod│
                                                                                       │                           ││             e             │
                                                                                       │        Projections:       ││                           │
                                                                                       │             id            ││        Projections:       │
                                                                                       │            path           ││         target_id         │
                                                                                       │            name           ││         source_id         │
                                                                                       │                           ││                           │
                                                                                       │          Filters:         ││                           │
                                                                                       │  id>=2 AND id IS NOT NULL ││                           │
                                                                                       │                           ││                           │
                                                                                       │        ~15340 Rows        ││        ~15318 Rows        │
                                                                                       └───────────────────────────┘└───────────────────────────┘

```

