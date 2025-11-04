# Q3: Imports in File

**Type:** basic
**Status:** SUCCESS

## Performance Metrics

- **Mean:** 12.45ms
- **Median:** 9.11ms
- **P95:** 34.36ms
- **P99:** 34.36ms
- **Min:** 7.71ms
- **Max:** 34.36ms
- **Std Dev:** 8.12ms
- **Throughput:** 80.32 queries/sec
- **Data Throughput:** 2,329 rows/sec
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
                FROM knowledge_graph.FileNode f
                JOIN knowledge_graph.FileNodeToImportedSymbolNode rel ON f.id = rel.source_id
                JOIN knowledge_graph.ImportedSymbolNode imp ON rel.target_id = imp.id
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
Expression (Project names)
  Limit (preliminary LIMIT (without OFFSET))
    Sorting (Sorting for ORDER BY)
      Expression ((Before ORDER BY + (Projection + )))
        Expression (Post Join Actions)
          Join
            Expression (Left Pre Join Actions)
              Expression (Post Join Actions)
                Join
                  Expression (Left Pre Join Actions)
                    Expression ((WHERE + Change column names to column identifiers))
                      ReadFromMergeTree (knowledge_graph.FileNode)
                  Expression (Right Pre Join Actions)
                    Expression (Change column names to column identifiers)
                      ReadFromMergeTree (knowledge_graph.FileNodeToImportedSymbolNode)
            Expression (Right Pre Join Actions)
              Expression (Change column names to column identifiers)
                ReadFromMergeTree (knowledge_graph.ImportedSymbolNode)
```

