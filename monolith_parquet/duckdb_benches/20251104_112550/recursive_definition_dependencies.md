# Q8: Recursive Definition Dependencies

**Type:** recursive_cte
**Status:** SUCCESS

## Performance Metrics

- **Mean:** 6241.98ms
- **Median:** 6409.60ms
- **P95:** 6713.60ms
- **P99:** 6713.60ms
- **Min:** 5646.45ms
- **Max:** 6713.60ms
- **Std Dev:** 401.14ms
- **Throughput:** 0.16 queries/sec
- **Data Throughput:** 8 rows/sec
- **Row Count:** 50
- **Executions:** 10

## SQL Query

```sql
WITH RECURSIVE def_paths AS (
                    SELECT
                        id,
                        name,
                        fqn,
                        [id] as path,
                        0 as distance
                    FROM DefinitionNode
                    WHERE definition_type = 'Method'
                    
                    UNION ALL
                    
                    SELECT
                        d.id,
                        d.name,
                        d.fqn,
                        list_concat(dp.path, [d.id]),
                        dp.distance + 1
                    FROM DefinitionNode d
                    JOIN DefinitionNodeToDefinitionNode rel ON d.id = rel.target_id
                    JOIN def_paths dp ON rel.source_id = dp.id
                    WHERE NOT list_contains(dp.path, d.id)
                        AND dp.distance < 3
                )
                SELECT DISTINCT
                    name,
                    fqn,
                    distance
                FROM def_paths
                WHERE distance > 0
                ORDER BY distance, name
                LIMIT 50
```

## Cypher Equivalent

```cypher
MATCH path = (def1:Definition)-[:DEFINES_DEFINITION*1..3]->(def2:Definition) WHERE def1.definition_type = 'Method' RETURN DISTINCT def2.name, def2.fqn, length(path) as distance ORDER BY distance, def2.name LIMIT 50
```

## EXPLAIN Output

```
┌───────────────────────────┐
│           TOP_N           │
│    ────────────────────   │
│          Top: 50          │
│                           │
│         Order By:         │
│   def_paths.distance ASC  │
│    def_paths."name" ASC   │
└─────────────┬─────────────┘
┌─────────────┴─────────────┐
│       HASH_GROUP_BY       │
│    ────────────────────   │
│          Groups:          │
│             #0            │
│             #1            │
│             #2            │
│                           │
│        ~298199 Rows       │
└─────────────┬─────────────┘
┌─────────────┴─────────────┐
│         PROJECTION        │
│    ────────────────────   │
│            name           │
│            fqn            │
│          distance         │
│                           │
│        ~298199 Rows       │
└─────────────┬─────────────┘
┌─────────────┴─────────────┐
│         PROJECTION        │
│    ────────────────────   │
│             #1            │
│             #2            │
│             #4            │
│                           │
│        ~298199 Rows       │
└─────────────┬─────────────┘
┌─────────────┴─────────────┐
│           FILTER          │
│    ────────────────────   │
│       (distance > 0)      │
│                           │
│        ~298199 Rows       │
└─────────────┬─────────────┘
┌─────────────┴─────────────┐
│          REC_CTE          │
│    ────────────────────   │
│    CTE Name: def_paths    ├──────────────┐
│       Table Index: 0      │              │
└─────────────┬─────────────┘              │
┌─────────────┴─────────────┐┌─────────────┴─────────────┐
│         PROJECTION        ││         PROJECTION        │
│    ────────────────────   ││    ────────────────────   │
│             id            ││             id            │
│            name           ││            name           │
│            fqn            ││            fqn            │
│            path           ││     list_concat(path,     │
│          distance         ││       list_value(id))     │
│                           ││       (distance + 1)      │
│                           ││                           │
│        ~16395 Rows        ││        ~298199 Rows       │
└─────────────┬─────────────┘└─────────────┬─────────────┘
┌─────────────┴─────────────┐┌─────────────┴─────────────┐
│         SEQ_SCAN          ││         PROJECTION        │
│    ────────────────────   ││    ────────────────────   │
│       DefinitionNode      ││             #0            │
│                           ││             #1            │
│        Projections:       ││             #2            │
│             id            ││             #6            │
│            name           ││             #7            │
│            fqn            ││                           │
│                           ││                           │
│          Filters:         ││                           │
│  definition_type='Method' ││                           │
│   AND definition_type IS  ││                           │
│          NOT NULL         ││                           │
│                           ││                           │
│        ~16395 Rows        ││        ~298199 Rows       │
└───────────────────────────┘└─────────────┬─────────────┘
                             ┌─────────────┴─────────────┐
                             │           FILTER          │
                             │    ────────────────────   │
                             │  (NOT list_contains(path, │
                             │            id))           │
                             │                           │
                             │        ~298199 Rows       │
                             └─────────────┬─────────────┘
                             ┌─────────────┴─────────────┐
                             │         HASH_JOIN         │
                             │    ────────────────────   │
                             │      Join Type: INNER     │
                             │                           │
                             │        Conditions:        ├───────────────────────────────────────────┐
                             │       source_id = id      │                                           │
                             │                           │                                           │
                             │        ~298199 Rows       │                                           │
                             └─────────────┬─────────────┘                                           │
                             ┌─────────────┴─────────────┐                             ┌─────────────┴─────────────┐
                             │         HASH_JOIN         │                             │         PROJECTION        │
                             │    ────────────────────   │                             │    ────────────────────   │
                             │      Join Type: INNER     │                             │             #0            │
                             │                           │                             │             #3            │
                             │        Conditions:        │                             │             #4            │
                             │       id = target_id      ├──────────────┐              │                           │
                             │                           │              │              │                           │
                             │        Build Min: 1       │              │              │                           │
                             │     Build Max: 213123     │              │              │                           │
                             │                           │              │              │                           │
                             │        ~298199 Rows       │              │              │          ~0 Rows          │
                             └─────────────┬─────────────┘              │              └─────────────┬─────────────┘
                             ┌─────────────┴─────────────┐┌─────────────┴─────────────┐┌─────────────┴─────────────┐
                             │         SEQ_SCAN          ││         SEQ_SCAN          ││           FILTER          │
                             │    ────────────────────   ││    ────────────────────   ││    ────────────────────   │
                             │       DefinitionNode      ││DefinitionNodeToDefinitionN││       (distance < 3)      │
                             │                           ││            ode            ││                           │
                             │        Projections:       ││                           ││                           │
                             │             id            ││        Projections:       ││                           │
                             │            name           ││         target_id         ││                           │
                             │            fqn            ││         source_id         ││                           │
                             │                           ││                           ││                           │
                             │          Filters:         ││                           ││                           │
                             │  id<=213123 AND id IS NOT ││                           ││                           │
                             │            NULL           ││                           ││                           │
                             │                           ││                           ││                           │
                             │        ~213127 Rows       ││        ~298199 Rows       ││          ~0 Rows          │
                             └───────────────────────────┘└───────────────────────────┘└─────────────┬─────────────┘
                                                                                       ┌─────────────┴─────────────┐
                                                                                       │        REC_CTE_SCAN       │
                                                                                       │    ────────────────────   │
                                                                                       │        CTE Index: 0       │
                                                                                       │                           │
                                                                                       │          ~0 Rows          │
                                                                                       └───────────────────────────┘

```

