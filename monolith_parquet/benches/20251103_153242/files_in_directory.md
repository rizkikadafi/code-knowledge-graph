# Q1: Files in Directory

**Type:** basic
**Status:** SUCCESS

## Performance Metrics

- **Mean:** 16.22ms
- **Median:** 13.53ms
- **P95:** 38.18ms
- **P99:** 38.18ms
- **Min:** 9.72ms
- **Max:** 38.18ms
- **Std Dev:** 8.29ms
- **Throughput:** 61.65 queries/sec
- **Data Throughput:** 801 rows/sec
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

