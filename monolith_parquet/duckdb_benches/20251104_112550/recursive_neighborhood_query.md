# Q10: Recursive Neighborhood Query

**Type:** recursive_cte
**Status:** ERROR

## Error

```
Query interrupted
```

## SQL Query

```sql
WITH RECURSIVE neighborhood AS (
                    SELECT
                        id,
                        name,
                        fqn,
                        definition_type,
                        0 as distance,
                        [id] as visited_path
                    FROM DefinitionNode
                    WHERE definition_type = 'Method'
                    
                    UNION ALL
                    
                    SELECT DISTINCT
                        d.id,
                        d.name,
                        d.fqn,
                        d.definition_type,
                        n.distance + 1,
                        list_concat(n.visited_path, [d.id])
                    FROM neighborhood n
                    JOIN DefinitionNodeToDefinitionNode rel ON
                        n.id = rel.source_id OR n.id = rel.target_id
                    JOIN DefinitionNode d ON
                        (d.id = rel.target_id AND n.id = rel.source_id) OR
                        (d.id = rel.source_id AND n.id = rel.target_id)
                    WHERE n.distance < 2
                        AND NOT list_contains(n.visited_path, d.id)
                )
                SELECT
                    name,
                    fqn,
                    definition_type,
                    min_distance
                FROM (
                    SELECT DISTINCT
                        id,
                        name,
                        fqn,
                        definition_type,
                        min(distance) as min_distance
                    FROM neighborhood
                    WHERE distance > 0
                    GROUP BY id, name, fqn, definition_type
                )
                ORDER BY min_distance, name
                LIMIT 50
```

## Cypher Equivalent

```cypher
MATCH (start:Definition {definition_type: 'Method'})-[*1..2]-(neighbor:Definition) RETURN DISTINCT neighbor.name, neighbor.fqn, neighbor.definition_type ORDER BY neighbor.name LIMIT 50
```

## EXPLAIN Output

```
┌───────────────────────────┐
│           TOP_N           │
│    ────────────────────   │
│          Top: 50          │
│                           │
│         Order By:         │
│      unnamed_subquery     │
│     .min_distance ASC     │
│unnamed_subquery."name" ASC│
└─────────────┬─────────────┘
┌─────────────┴─────────────┐
│         PROJECTION        │
│    ────────────────────   │
│            name           │
│            fqn            │
│      definition_type      │
│        min_distance       │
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
│             #4            │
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
│        min_distance       │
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
│          distance         │
│                           │
│        ~298199 Rows       │
└─────────────┬─────────────┘
┌─────────────┴─────────────┐
│         PROJECTION        │
│    ────────────────────   │
│             #0            │
│             #1            │
│             #2            │
│             #3            │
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
│         CTE Name:         │
│        neighborhood       ├──────────────┐
│                           │              │
│       Table Index: 0      │              │
└─────────────┬─────────────┘              │
┌─────────────┴─────────────┐┌─────────────┴─────────────┐
│         PROJECTION        ││       HASH_GROUP_BY       │
│    ────────────────────   ││    ────────────────────   │
│             id            ││          Groups:          │
│            name           ││             #0            │
│            fqn            ││             #1            │
│      definition_type      ││             #2            │
│          distance         ││             #3            │
│        visited_path       ││             #4            │
│                           ││             #5            │
│                           ││                           │
│        ~16395 Rows        ││        ~298199 Rows       │
└─────────────┬─────────────┘└─────────────┬─────────────┘
┌─────────────┴─────────────┐┌─────────────┴─────────────┐
│         SEQ_SCAN          ││         PROJECTION        │
│    ────────────────────   ││    ────────────────────   │
│       DefinitionNode      ││             id            │
│                           ││            name           │
│        Projections:       ││            fqn            │
│      definition_type      ││      definition_type      │
│             id            ││      (n.distance + 1)     │
│            name           ││ list_concat(n.visited_path│
│            fqn            ││  , main.list_value(d.id)) │
│                           ││                           │
│          Filters:         ││                           │
│  definition_type='Method' ││                           │
│   AND definition_type IS  ││                           │
│          NOT NULL         ││                           │
│                           ││                           │
│        ~16395 Rows        ││        ~298199 Rows       │
└───────────────────────────┘└─────────────┬─────────────┘
                             ┌─────────────┴─────────────┐
                             │         PROJECTION        │
                             │    ────────────────────   │
                             │             id            │
                             │            name           │
                             │            fqn            │
                             │      definition_type      │
                             │       (distance + 1)      │
                             │ list_concat(visited_path, │
                             │       list_value(id))     │
                             │                           │
                             │        ~298199 Rows       │
                             └─────────────┬─────────────┘
                             ┌─────────────┴─────────────┐
                             │     BLOCKWISE_NL_JOIN     │
                             │    ────────────────────   │
                             │      Join Type: INNER     │
                             │                           │
                             │         Condition:        │
                             │  ((((id = target_id) AND  ├───────────────────────────────────────────┐
                             │ (id = source_id)) OR ((id │                                           │
                             │   = source_id) AND (id =  │                                           │
                             │    target_id))) AND (NOT  │                                           │
                             │        list_contains      │                                           │
                             │    (visited_path, id)))   │                                           │
                             └─────────────┬─────────────┘                                           │
                             ┌─────────────┴─────────────┐                             ┌─────────────┴─────────────┐
                             │     BLOCKWISE_NL_JOIN     │                             │         SEQ_SCAN          │
                             │    ────────────────────   │                             │    ────────────────────   │
                             │      Join Type: INNER     │                             │       DefinitionNode      │
                             │                           ├──────────────┐              │                           │
                             │         Condition:        │              │              │                           │
                             │ ((id = source_id) OR (id =│              │              │                           │
                             │         target_id))       │              │              │        ~213127 Rows       │
                             └─────────────┬─────────────┘              │              └───────────────────────────┘
                             ┌─────────────┴─────────────┐┌─────────────┴─────────────┐
                             │         SEQ_SCAN          ││         PROJECTION        │
                             │    ────────────────────   ││    ────────────────────   │
                             │DefinitionNodeToDefinitionN││             #0            │
                             │            ode            ││             #4            │
                             │                           ││             #5            │
                             │                           ││                           │
                             │        ~298199 Rows       ││          ~0 Rows          │
                             └───────────────────────────┘└─────────────┬─────────────┘
                                                          ┌─────────────┴─────────────┐
                                                          │           FILTER          │
                                                          │    ────────────────────   │
                                                          │       (distance < 2)      │
                                                          │                           │
                                                          │          ~0 Rows          │
                                                          └─────────────┬─────────────┘
                                                          ┌─────────────┴─────────────┐
                                                          │        REC_CTE_SCAN       │
                                                          │    ────────────────────   │
                                                          │        CTE Index: 0       │
                                                          │                           │
                                                          │          ~0 Rows          │
                                                          └───────────────────────────┘

```

