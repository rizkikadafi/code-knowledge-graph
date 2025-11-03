# Q3: Imports in File

**Type:** basic
**Status:** SUCCESS

## Performance Metrics

- **Mean:** 14.56ms
- **Median:** 11.98ms
- **P95:** 35.14ms
- **P99:** 35.14ms
- **Min:** 10.63ms
- **Max:** 35.14ms
- **Std Dev:** 7.35ms
- **Throughput:** 68.70 queries/sec
- **Data Throughput:** 1,992 rows/sec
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

