# Q4: Definition Degree (In/Out)

**Type:** basic
**Status:** SUCCESS

## Performance Metrics

- **Mean:** 325.85ms
- **Median:** 325.04ms
- **P95:** 335.44ms
- **P99:** 335.44ms
- **Min:** 318.49ms
- **Max:** 335.44ms
- **Std Dev:** 6.08ms
- **Throughput:** 3.07 queries/sec
- **Data Throughput:** 153 rows/sec
- **Row Count:** 50
- **Executions:** 10

## SQL Query

```sql
SELECT
                    def.name,
                    def.fqn,
                    def.definition_type,
                    count(DISTINCT out_rel.target_id) as out_degree,
                    count(DISTINCT in_rel.source_id) as in_degree
                FROM DefinitionNode def
                LEFT JOIN DefinitionNodeToDefinitionNode out_rel ON def.id = out_rel.source_id
                LEFT JOIN DefinitionNodeToDefinitionNode in_rel ON def.id = in_rel.target_id
                GROUP BY def.id, def.name, def.fqn, def.definition_type
                ORDER BY out_degree + in_degree DESC
                LIMIT 50
```

## Cypher Equivalent

```cypher
MATCH (def:Definition) OPTIONAL MATCH (def)-[out:DEFINES_DEFINITION]->() OPTIONAL MATCH ()-[in:DEFINES_DEFINITION]->(def) RETURN def.name, def.fqn, def.definition_type, count(DISTINCT out) as out_degree, count(DISTINCT in) as in_degree ORDER BY out_degree + in_degree DESC LIMIT 50
```

## EXPLAIN Output

```
┌───────────────────────────┐
│         PROJECTION        │
│    ────────────────────   │
│             #0            │
│             #1            │
│             #2            │
│             #3            │
│             #4            │
│                           │
│          ~50 Rows         │
└─────────────┬─────────────┘
┌─────────────┴─────────────┐
│           TOP_N           │
│    ────────────────────   │
│          Top: 50          │
│     Order By: #5 DESC     │
└─────────────┬─────────────┘
┌─────────────┴─────────────┐
│         PROJECTION        │
│    ────────────────────   │
│            name           │
│            fqn            │
│      definition_type      │
│         out_degree        │
│         in_degree         │
│  (out_degree + in_degree) │
│                           │
│        ~197940 Rows       │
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
│     count(DISTINCT #4)    │
│     count(DISTINCT #5)    │
│                           │
│        ~197940 Rows       │
└─────────────┬─────────────┘
┌─────────────┴─────────────┐
│         PROJECTION        │
│    ────────────────────   │
│             id            │
│            name           │
│            fqn            │
│      definition_type      │
│         target_id         │
│         source_id         │
│                           │
│        ~298199 Rows       │
└─────────────┬─────────────┘
┌─────────────┴─────────────┐
│         HASH_JOIN         │
│    ────────────────────   │
│      Join Type: LEFT      │
│                           │
│        Conditions:        ├───────────────────────────────────────────┐
│       id = target_id      │                                           │
│                           │                                           │
│        ~298199 Rows       │                                           │
└─────────────┬─────────────┘                                           │
┌─────────────┴─────────────┐                             ┌─────────────┴─────────────┐
│         HASH_JOIN         │                             │         SEQ_SCAN          │
│    ────────────────────   │                             │    ────────────────────   │
│      Join Type: LEFT      │                             │DefinitionNodeToDefinitionN│
│                           │                             │            ode            │
│        Conditions:        │                             │                           │
│       id = source_id      ├──────────────┐              │        Projections:       │
│                           │              │              │         target_id         │
│                           │              │              │         source_id         │
│                           │              │              │                           │
│        ~298199 Rows       │              │              │        ~298199 Rows       │
└─────────────┬─────────────┘              │              └───────────────────────────┘
┌─────────────┴─────────────┐┌─────────────┴─────────────┐
│         SEQ_SCAN          ││         SEQ_SCAN          │
│    ────────────────────   ││    ────────────────────   │
│       DefinitionNode      ││DefinitionNodeToDefinitionN│
│                           ││            ode            │
│        Projections:       ││                           │
│             id            ││        Projections:       │
│            name           ││         source_id         │
│            fqn            ││         target_id         │
│      definition_type      ││                           │
│                           ││                           │
│        ~213127 Rows       ││        ~298199 Rows       │
└───────────────────────────┘└───────────────────────────┘

```

