# Q5: File Definition Count

**Type:** basic
**Status:** SUCCESS

## Performance Metrics

- **Mean:** 27.22ms
- **Median:** 24.98ms
- **P95:** 44.96ms
- **P99:** 44.96ms
- **Min:** 19.49ms
- **Max:** 44.96ms
- **Std Dev:** 8.32ms
- **Throughput:** 36.73 queries/sec
- **Data Throughput:** 1,837 rows/sec
- **Row Count:** 50
- **Executions:** 10

## SQL Query

```sql
SELECT
                    f.path,
                    f.name,
                    f.language,
                    count(def.id) as definition_count,
                    countIf(def.definition_type = 'Method') as function_count
                FROM knowledge_graph.FileNode f
                JOIN knowledge_graph.FileNodeToDefinitionNode rel ON f.id = rel.source_id
                JOIN knowledge_graph.DefinitionNode def ON rel.target_id = def.id
                GROUP BY f.id, f.path, f.name, f.language
                ORDER BY definition_count DESC
                LIMIT 50
```

## Cypher Equivalent

```cypher
MATCH (f:File)-[:FILE_DEFINES]->(def:Definition) RETURN f.path, f.name, f.language, count(def) as definition_count ORDER BY definition_count DESC LIMIT 50
```

## EXPLAIN Output

```
Expression (Project names)
  Limit (preliminary LIMIT (without OFFSET))
    Sorting (Sorting for ORDER BY)
      Expression ((Before ORDER BY + Projection))
        Aggregating
          Expression (Before GROUP BY)
            Expression (Post Join Actions)
              Join
                Expression (Left Pre Join Actions)
                  Expression (Post Join Actions)
                    Join
                      Expression (Left Pre Join Actions)
                        Expression (Change column names to column identifiers)
                          ReadFromMergeTree (knowledge_graph.FileNodeToDefinitionNode)
                      Expression (Right Pre Join Actions)
                        Expression (Change column names to column identifiers)
                          ReadFromMergeTree (knowledge_graph.FileNode)
                Expression (Right Pre Join Actions)
                  Expression (Change column names to column identifiers)
                    ReadFromMergeTree (knowledge_graph.DefinitionNode)
```

