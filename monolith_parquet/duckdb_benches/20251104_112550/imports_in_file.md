# Q3: Imports in File

**Type:** basic
**Status:** SUCCESS

## Performance Metrics

- **Mean:** 13.00ms
- **Median:** 11.23ms
- **P95:** 25.12ms
- **P99:** 25.12ms
- **Min:** 9.64ms
- **Max:** 25.12ms
- **Std Dev:** 4.70ms
- **Throughput:** 76.91 queries/sec
- **Data Throughput:** 2,230 rows/sec
- **Row Count:** 29
- **Executions:** 10

## SQL Query

```sql
SELECT
                    imp.id,
                    imp.name,
                    imp.import_type,
                    imp.import_path,
                    imp.alias,
                    imp.start_line
                FROM FileNode f
                JOIN FileNodeToImportedSymbolNode rel ON f.id = rel.source_id
                JOIN ImportedSymbolNode imp ON rel.target_id = imp.id
                WHERE f.path LIKE '%tags_list_row_spec.js'
                ORDER BY imp.start_line
                LIMIT 100
```

## Cypher Equivalent

```cypher
MATCH (f:File)-[:FILE_IMPORTS]->(imp:ImportedSymbol) WHERE f.path =~ '.*tags_list_row_spec.js' RETURN imp ORDER BY imp.start_line LIMIT 100
```

## EXPLAIN Output

```
┌───────────────────────────┐
│           TOP_N           │
│    ────────────────────   │
│          Top: 100         │
│                           │
│         Order By:         │
│     imp.start_line ASC    │
└─────────────┬─────────────┘
┌─────────────┴─────────────┐
│         PROJECTION        │
│    ────────────────────   │
│             id            │
│            name           │
│        import_type        │
│        import_path        │
│           alias           │
│         start_line        │
│                           │
│        ~16375 Rows        │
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
│      Build Max: 67365     │              │
│                           │              │
│        ~16375 Rows        │              │
└─────────────┬─────────────┘              │
┌─────────────┴─────────────┐┌─────────────┴─────────────┐
│         SEQ_SCAN          ││         HASH_JOIN         │
│    ────────────────────   ││    ────────────────────   │
│     ImportedSymbolNode    ││      Join Type: INNER     │
│                           ││                           │
│        Projections:       ││        Conditions:        │
│             id            ││       source_id = id      │
│            name           ││                           ├──────────────┐
│        import_type        ││        Build Min: 1       │              │
│        import_path        ││      Build Max: 59299     │              │
│           alias           ││                           │              │
│         start_line        ││                           │              │
│                           ││                           │              │
│        ~67365 Rows        ││        ~14507 Rows        │              │
└───────────────────────────┘└─────────────┬─────────────┘              │
                             ┌─────────────┴─────────────┐┌─────────────┴─────────────┐
                             │         SEQ_SCAN          ││           FILTER          │
                             │    ────────────────────   ││    ────────────────────   │
                             │FileNodeToImportedSymbolNod││         (path ~~ '        │
                             │             e             ││  %tags_list_row_spec.js') │
                             │                           ││                           │
                             │        Projections:       ││                           │
                             │         source_id         ││                           │
                             │         target_id         ││                           │
                             │                           ││                           │
                             │        ~67365 Rows        ││        ~11859 Rows        │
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

