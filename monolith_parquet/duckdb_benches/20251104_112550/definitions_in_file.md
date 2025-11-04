# Q2: Definitions in File

**Type:** basic
**Status:** SUCCESS

## Performance Metrics

- **Mean:** 12.71ms
- **Median:** 12.02ms
- **P95:** 16.32ms
- **P99:** 16.32ms
- **Min:** 11.64ms
- **Max:** 16.32ms
- **Std Dev:** 1.50ms
- **Throughput:** 78.67 queries/sec
- **Data Throughput:** 7,867 rows/sec
- **Row Count:** 100
- **Executions:** 10

## SQL Query

```sql
SELECT
                    def.id,
                    def.name,
                    def.fqn,
                    def.definition_type,
                    def.start_line,
                    def.end_line
                FROM FileNode f
                JOIN FileNodeToDefinitionNode rel ON f.id = rel.source_id
                JOIN DefinitionNode def ON rel.target_id = def.id
                WHERE f.path LIKE '%project.rb'
                ORDER BY def.start_line
                LIMIT 100
```

## Cypher Equivalent

```cypher
MATCH (f:File)-[:FILE_DEFINES]->(def:Definition) WHERE f.path =~ '.*project.rb' RETURN def ORDER BY def.start_line LIMIT 100
```

## EXPLAIN Output

```
┌───────────────────────────┐
│           TOP_N           │
│    ────────────────────   │
│          Top: 100         │
│                           │
│         Order By:         │
│     def.start_line ASC    │
└─────────────┬─────────────┘
┌─────────────┴─────────────┐
│         PROJECTION        │
│    ────────────────────   │
│             id            │
│            name           │
│            fqn            │
│      definition_type      │
│         start_line        │
│          end_line         │
│                           │
│        ~68279 Rows        │
└─────────────┬─────────────┘
┌─────────────┴─────────────┐
│         HASH_JOIN         │
│    ────────────────────   │
│      Join Type: INNER     │
│                           │
│        Conditions:        │
│       id = target_id      ├──────────────┐
│                           │              │
│        Build Min: 3       │              │
│     Build Max: 213127     │              │
│                           │              │
│        ~68279 Rows        │              │
└─────────────┬─────────────┘              │
┌─────────────┴─────────────┐┌─────────────┴─────────────┐
│         SEQ_SCAN          ││         HASH_JOIN         │
│    ────────────────────   ││    ────────────────────   │
│       DefinitionNode      ││      Join Type: INNER     │
│                           ││                           │
│        Projections:       ││        Conditions:        │
│             id            ││       source_id = id      │
│            name           ││                           │
│            fqn            ││        Build Min: 1       │
│      definition_type      ││      Build Max: 59299     ├──────────────┐
│         start_line        ││                           │              │
│          end_line         ││                           │              │
│                           ││                           │              │
│          Filters:         ││                           │              │
│  id>=3 AND id IS NOT NULL ││                           │              │
│                           ││                           │              │
│        ~213127 Rows       ││        ~63413 Rows        │              │
└───────────────────────────┘└─────────────┬─────────────┘              │
                             ┌─────────────┴─────────────┐┌─────────────┴─────────────┐
                             │         SEQ_SCAN          ││           FILTER          │
                             │    ────────────────────   ││    ────────────────────   │
                             │  FileNodeToDefinitionNode ││ suffix(path, 'project.rb')│
                             │                           ││                           │
                             │        Projections:       ││                           │
                             │         source_id         ││                           │
                             │         target_id         ││                           │
                             │                           ││                           │
                             │        ~294449 Rows       ││        ~11859 Rows        │
                             └───────────────────────────┘└─────────────┬─────────────┘
                                                          ┌─────────────┴─────────────┐
                                                          │         SEQ_SCAN          │
                                                          │    ────────────────────   │
                                                          │          FileNode         │
                                                          │                           │
                                                          │        Projections:       │
                                                          │             id            │
                                                          │            path           │
                                                          │                           │
                                                          │        ~59299 Rows        │
                                                          └───────────────────────────┘

```

