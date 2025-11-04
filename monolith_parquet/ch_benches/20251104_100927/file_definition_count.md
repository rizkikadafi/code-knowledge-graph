# Q5: File Definition Count

**Type:** basic
**Status:** SUCCESS

## Performance Metrics

- **Mean:** 23.56ms
- **Median:** 19.62ms
- **P95:** 48.87ms
- **P99:** 48.87ms
- **Min:** 18.52ms
- **Max:** 48.87ms
- **Std Dev:** 9.33ms
- **Throughput:** 42.44 queries/sec
- **Data Throughput:** 2,122 rows/sec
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

