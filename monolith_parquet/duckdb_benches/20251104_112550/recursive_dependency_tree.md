# Q9: Recursive Dependency Tree

**Type:** recursive_cte
**Status:** SUCCESS

## Performance Metrics

- **Mean:** 503.02ms
- **Median:** 477.87ms
- **P95:** 564.31ms
- **P99:** 564.31ms
- **Min:** 455.75ms
- **Max:** 564.31ms
- **Std Dev:** 46.57ms
- **Throughput:** 1.99 queries/sec
- **Data Throughput:** 99 rows/sec
- **Row Count:** 50
- **Executions:** 10

## SQL Query

```sql
WITH RECURSIVE dep_tree AS (
                    SELECT
                        def.id,
                        def.name,
                        def.fqn,
                        def.definition_type,
                        0 as depth
                    FROM DefinitionNode def
                    WHERE def.definition_type = 'Class'
                    
                    UNION ALL
                    
                    SELECT
                        d.id,
                        d.name,
                        d.fqn,
                        d.definition_type,
                        dt.depth + 1
                    FROM DefinitionNode d
                    JOIN DefinitionNodeToDefinitionNode rel ON d.id = rel.target_id
                    JOIN dep_tree dt ON rel.source_id = dt.id
                    WHERE dt.depth < 3
                )
                SELECT DISTINCT
                    name,
                    fqn,
                    definition_type,
                    min(depth) as min_depth
                FROM dep_tree
                GROUP BY id, name, fqn, definition_type
                ORDER BY min_depth, name
                LIMIT 50
```

## Cypher Equivalent

```cypher
MATCH (def1:Definition)-[:DEFINES_DEFINITION*1..3]->(def2:Definition) WHERE def1.definition_type = 'Class' RETURN DISTINCT def2.name, def2.fqn, def2.definition_type ORDER BY def2.name LIMIT 50
```

## EXPLAIN Output

```
┌───────────────────────────┐
│           TOP_N           │
│    ────────────────────   │
│          Top: 50          │
│                           │
│         Order By:         │
│  min(dep_tree.depth) ASC  │
│    dep_tree."name" ASC    │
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
│        ~149099 Rows       │
└─────────────┬─────────────┘
┌─────────────┴─────────────┐
│         PROJECTION        │
│    ────────────────────   │
│            name           │
│            fqn            │
│      definition_type      │
│         min_depth         │
│                           │
│        ~149099 Rows       │
└─────────────┬─────────────┘
┌─────────────┴─────────────┐
│         PROJECTION        │
│    ────────────────────   │
│            name           │
│            fqn            │
│      definition_type      │
│         min_depth         │
│                           │
│        ~149099 Rows       │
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
│    Aggregates: min(#4)    │
│                           │
│        ~149099 Rows       │
└─────────────┬─────────────┘
┌─────────────┴─────────────┐
│         PROJECTION        │
│    ────────────────────   │
│             id            │
│            name           │
│            fqn            │
│      definition_type      │
│           depth           │
│                           │
│        ~298199 Rows       │
└─────────────┬─────────────┘
┌─────────────┴─────────────┐
│          REC_CTE          │
│    ────────────────────   │
│     CTE Name: dep_tree    ├──────────────┐
│       Table Index: 0      │              │
└─────────────┬─────────────┘              │
┌─────────────┴─────────────┐┌─────────────┴─────────────┐
│         PROJECTION        ││         PROJECTION        │
│    ────────────────────   ││    ────────────────────   │
│             id            ││             id            │
│            name           ││            name           │
│            fqn            ││            fqn            │
│      definition_type      ││      definition_type      │
│           depth           ││        (depth + 1)        │
│                           ││                           │
│        ~16395 Rows        ││        ~298199 Rows       │
└─────────────┬─────────────┘└─────────────┬─────────────┘
┌─────────────┴─────────────┐┌─────────────┴─────────────┐
│         SEQ_SCAN          ││         HASH_JOIN         │
│    ────────────────────   ││    ────────────────────   │
│       DefinitionNode      ││      Join Type: INNER     │
│                           ││                           │
│        Projections:       ││        Conditions:        │
│      definition_type      ││       source_id = id      │
│             id            ││                           │
│            name           ││                           │
│            fqn            ││                           ├───────────────────────────────────────────┐
│                           ││                           │                                           │
│          Filters:         ││                           │                                           │
│  definition_type='Class'  ││                           │                                           │
│   AND definition_type IS  ││                           │                                           │
│          NOT NULL         ││                           │                                           │
│                           ││                           │                                           │
│        ~16395 Rows        ││        ~298199 Rows       │                                           │
└───────────────────────────┘└─────────────┬─────────────┘                                           │
                             ┌─────────────┴─────────────┐                             ┌─────────────┴─────────────┐
                             │         HASH_JOIN         │                             │         PROJECTION        │
                             │    ────────────────────   │                             │    ────────────────────   │
                             │      Join Type: INNER     │                             │             #0            │
                             │                           │                             │             #4            │
                             │        Conditions:        │                             │                           │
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
                             │       DefinitionNode      ││DefinitionNodeToDefinitionN││        (depth < 3)        │
                             │                           ││            ode            ││                           │
                             │        Projections:       ││                           ││                           │
                             │             id            ││        Projections:       ││                           │
                             │            name           ││         target_id         ││                           │
                             │            fqn            ││         source_id         ││                           │
                             │      definition_type      ││                           ││                           │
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

