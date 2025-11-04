# Q5: File Definition Count

**Type:** basic
**Status:** SUCCESS

## Performance Metrics

- **Mean:** 30.43ms
- **Median:** 28.62ms
- **P95:** 43.22ms
- **P99:** 43.22ms
- **Min:** 28.22ms
- **Max:** 43.22ms
- **Std Dev:** 4.67ms
- **Throughput:** 32.87 queries/sec
- **Data Throughput:** 1,643 rows/sec
- **Row Count:** 50
- **Executions:** 10

## SQL Query

```sql
SELECT
                    f.path,
                    f.name,
                    f.language,
                    count(def.id) as definition_count,
                    SUM(CASE WHEN def.definition_type = 'Method' THEN 1 ELSE 0 END) as function_count
                FROM FileNode f
                JOIN FileNodeToDefinitionNode rel ON f.id = rel.source_id
                JOIN DefinitionNode def ON rel.target_id = def.id
                GROUP BY f.id, f.path, f.name, f.language
                ORDER BY definition_count DESC
                LIMIT 50
```

## Cypher Equivalent

```cypher
MATCH (f:File)-[:FILE_DEFINES]->(def:Definition) RETURN f.path, f.name, f.language, count(def) as definition_count ORDER BY definition_count DESC LIMIT 50
```

## EXPLAIN Output

```
┌───────────────────────────┐
│           TOP_N           │
│    ────────────────────   │
│          Top: 50          │
│                           │
│         Order By:         │
│     count(def.id) DESC    │
└─────────────┬─────────────┘
┌─────────────┴─────────────┐
│         PROJECTION        │
│    ────────────────────   │
│            path           │
│            name           │
│          language         │
│      definition_count     │
│       function_count      │
│                           │
│        ~55065 Rows        │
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
│             #4            │
│             #5            │
│                           │
│        ~55065 Rows        │
└─────────────┬─────────────┘
┌─────────────┴─────────────┐
│       HASH_GROUP_BY       │
│    ────────────────────   │
│          Groups:          │
│             #0            │
│             #1            │
│             #2            │
│             #3            │
│                           │
│        Aggregates:        │
│        count_star()       │
│          sum(#4)          │
│                           │
│        ~55065 Rows        │
└─────────────┬─────────────┘
┌─────────────┴─────────────┐
│         PROJECTION        │
│    ────────────────────   │
│             id            │
│            path           │
│            name           │
│          language         │
│        CASE  WHEN (       │
│ (definition_type = 'Method│
│  ')) THEN (1) ELSE 0 END  │
│                           │
│        ~341418 Rows       │
└─────────────┬─────────────┘
┌─────────────┴─────────────┐
│         PROJECTION        │
│    ────────────────────   │
│             #0            │
│             #1            │
│__internal_compress_integra│
│     l_usmallint(#2, 1)    │
│             #3            │
│__internal_compress_integra│
│     l_usmallint(#4, 1)    │
│             #5            │
│             #6            │
│__internal_compress_string_│
│        hugeint(#7)        │
│                           │
│        ~341418 Rows       │
└─────────────┬─────────────┘
┌─────────────┴─────────────┐
│         HASH_JOIN         │
│    ────────────────────   │
│      Join Type: INNER     │
│                           │
│        Conditions:        │
│       source_id = id      ├───────────────────────────────────────────┐
│                           │                                           │
│        Build Min: 1       │                                           │
│      Build Max: 59299     │                                           │
│                           │                                           │
│        ~341418 Rows       │                                           │
└─────────────┬─────────────┘                                           │
┌─────────────┴─────────────┐                             ┌─────────────┴─────────────┐
│         HASH_JOIN         │                             │         SEQ_SCAN          │
│    ────────────────────   │                             │    ────────────────────   │
│      Join Type: INNER     │                             │          FileNode         │
│                           │                             │                           │
│        Conditions:        │                             │        Projections:       │
│       id = target_id      ├──────────────┐              │             id            │
│                           │              │              │            path           │
│        Build Min: 3       │              │              │            name           │
│     Build Max: 213127     │              │              │          language         │
│                           │              │              │                           │
│        ~317040 Rows       │              │              │        ~59299 Rows        │
└─────────────┬─────────────┘              │              └───────────────────────────┘
┌─────────────┴─────────────┐┌─────────────┴─────────────┐
│         SEQ_SCAN          ││         SEQ_SCAN          │
│    ────────────────────   ││    ────────────────────   │
│       DefinitionNode      ││  FileNodeToDefinitionNode │
│                           ││                           │
│        Projections:       ││        Projections:       │
│             id            ││         source_id         │
│      definition_type      ││         target_id         │
│                           ││                           │
│          Filters:         ││                           │
│  id>=3 AND id IS NOT NULL ││                           │
│                           ││                           │
│        ~213127 Rows       ││        ~294449 Rows       │
└───────────────────────────┘└───────────────────────────┘

```

