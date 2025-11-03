# Q6: Recursive Directory Tree

**Type:** recursive_cte
**Status:** SUCCESS

## Performance Metrics

- **Mean:** 36.94ms
- **Median:** 34.79ms
- **P95:** 54.78ms
- **P99:** 54.78ms
- **Min:** 31.56ms
- **Max:** 54.78ms
- **Std Dev:** 7.10ms
- **Throughput:** 27.07 queries/sec
- **Data Throughput:** 2,707 rows/sec
- **Row Count:** 100
- **Executions:** 10

## SQL Query

```sql
WITH RECURSIVE dir_tree AS (
                    SELECT id, path, name
                    FROM knowledge_graph.DirectoryNode
                    WHERE path = 'ee'
                    
                    UNION ALL
                    
                    SELECT d.id, d.path, d.name
                    FROM knowledge_graph.DirectoryNode d
                    JOIN knowledge_graph.DirectoryNodeToDirectoryNode rel ON d.id = rel.target_id
                    JOIN dir_tree dt ON rel.source_id = dt.id
                )
                SELECT DISTINCT
                    f.id,
                    f.name,
                    f.path,
                    f.language,
                    f.extension
                FROM dir_tree dt
                JOIN knowledge_graph.DirectoryNodeToFileNode rel ON dt.id = rel.source_id
                JOIN knowledge_graph.FileNode f ON rel.target_id = f.id
                ORDER BY f.path
                LIMIT 100
```

## Cypher Equivalent

```cypher
MATCH (root:Directory)-[:DIR_CONTAINS_DIR*0..]->(d:Directory)-[:DIR_CONTAINS_FILE]->(f:File) WHERE root.path = 'ee' RETURN f ORDER BY f.path LIMIT 100
```

## EXPLAIN Output

```
Expression (Project names)
  Limit
    Distinct (DISTINCT)
      Sorting (Sorting for ORDER BY)
        Expression (Before ORDER BY)
          Distinct (Preliminary DISTINCT)
            Expression (Projection)
              Expression (Post Join Actions)
                Join
                  Expression (Left Pre Join Actions)
                    Expression (Post Join Actions)
                      Join
                        Expression (Left Pre Join Actions)
                          Expression (Change column names to column identifiers)
                            ReadFromRecursiveCTEStep ((WITH RECURSIVE dir_tree AS ((SELECT __table3.id AS id, __table3.path AS path, __table3.name AS name FROM knowledge_graph.DirectoryNode AS __table3 WHERE __table3.path = 'ee') UNION ALL (SELECT __table5.id AS `d.id`, __table5.path AS `d.path`, __table5.name AS `d.name` FROM knowledge_graph.DirectoryNode AS __table5 ALL INNER JOIN knowledge_graph.DirectoryNodeToDirectoryNode AS __table6 ON __table5.id = __table6.target_id ALL INNER JOIN dir_tree AS __table7 ON __table6.source_id = __table7.id)) S)
                        Expression (Right Pre Join Actions)
                          Expression (Change column names to column identifiers)
                            ReadFromMergeTree (knowledge_graph.DirectoryNodeToFileNode)
                  Expression (Right Pre Join Actions)
                    Expression (Change column names to column identifiers)
                      ReadFromMergeTree (knowledge_graph.FileNode)
```

