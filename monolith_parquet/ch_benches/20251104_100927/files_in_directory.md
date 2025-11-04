# Q1: Files in Directory

**Type:** basic
**Status:** SUCCESS

## Performance Metrics

- **Mean:** 14.04ms
- **Median:** 9.75ms
- **P95:** 39.33ms
- **P99:** 39.33ms
- **Min:** 8.27ms
- **Max:** 39.33ms
- **Std Dev:** 9.47ms
- **Throughput:** 71.24 queries/sec
- **Data Throughput:** 926 rows/sec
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
                FROM knowledge_graph.DirectoryNode d
                JOIN knowledge_graph.DirectoryNodeToFileNode rel ON d.id = rel.source_id
                JOIN knowledge_graph.FileNode f ON rel.target_id = f.id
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
                      ReadFromMergeTree (knowledge_graph.DirectoryNode)
                  Expression (Right Pre Join Actions)
                    Expression (Change column names to column identifiers)
                      ReadFromMergeTree (knowledge_graph.DirectoryNodeToFileNode)
            Expression (Right Pre Join Actions)
              Expression (Change column names to column identifiers)
                ReadFromMergeTree (knowledge_graph.FileNode)
```

