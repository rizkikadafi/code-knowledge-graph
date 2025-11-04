# Q1: Files in Directory

**Type:** basic
**Status:** SUCCESS

## Performance Metrics

- **Mean:** 2.09ms
- **Median:** 1.77ms
- **P95:** 4.39ms
- **P99:** 4.39ms
- **Min:** 1.28ms
- **Max:** 4.39ms
- **Std Dev:** 0.98ms
- **Throughput:** 478.19 queries/sec
- **Data Throughput:** 6,216 rows/sec
- **Row Count:** 13
- **Executions:** 10

## SQL Query

```sql
SELECT
                    f.id,
                    f.name,
                    f.path,
                    f.language,
                    f.extension
                FROM DirectoryNode d
                JOIN DirectoryNodeToFileNode rel ON d.id = rel.source_id
                JOIN FileNode f ON rel.target_id = f.id
                WHERE d.path = 'ee/lib/analytics'
                ORDER BY f.name
                LIMIT 100
```

## Cypher Equivalent

```cypher
MATCH (d:Directory)-[:DIR_CONTAINS_FILE]->(f:File) WHERE d.path = 'ee/lib/analytics' RETURN f ORDER BY f.name LIMIT 100
```

## EXPLAIN Output

```
┌───────────────────────────┐
│           TOP_N           │
│    ────────────────────   │
│          Top: 100         │
│                           │
│         Order By:         │
│        f."name" ASC       │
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
│        ~14502 Rows        │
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
│        ~14502 Rows        │              │
└─────────────┬─────────────┘              │
┌─────────────┴─────────────┐┌─────────────┴─────────────┐
│         SEQ_SCAN          ││         HASH_JOIN         │
│    ────────────────────   ││    ────────────────────   │
│          FileNode         ││      Join Type: INNER     │
│                           ││                           │
│        Projections:       ││        Conditions:        │
│             id            ││       source_id = id      │
│            name           ││                           ├──────────────┐
│            path           ││        Build Min: 1       │              │
│          language         ││      Build Max: 15340     │              │
│         extension         ││                           │              │
│                           ││                           │              │
│        ~59299 Rows        ││        ~13466 Rows        │              │
└───────────────────────────┘└─────────────┬─────────────┘              │
                             ┌─────────────┴─────────────┐┌─────────────┴─────────────┐
                             │         SEQ_SCAN          ││           FILTER          │
                             │    ────────────────────   ││    ────────────────────   │
                             │  DirectoryNodeToFileNode  ││(path = 'ee/lib/analytics')│
                             │                           ││                           │
                             │        Projections:       ││                           │
                             │         source_id         ││                           │
                             │         target_id         ││                           │
                             │                           ││                           │
                             │        ~59288 Rows        ││         ~3068 Rows        │
                             └───────────────────────────┘└─────────────┬─────────────┘
                                                          ┌─────────────┴─────────────┐
                                                          │        INDEX_SCAN         │
                                                          │    ────────────────────   │
                                                          │       DirectoryNode       │
                                                          │                           │
                                                          │        Projections:       │
                                                          │             id            │
                                                          │            path           │
                                                          │                           │
                                                          │        ~15340 Rows        │
                                                          └───────────────────────────┘

```

