# Q7: Recursive Directory Hierarchy

**Type:** recursive_cte
**Status:** SUCCESS

## Performance Metrics

- **Mean:** 17.75ms
- **Median:** 13.49ms
- **P95:** 49.09ms
- **P99:** 49.09ms
- **Min:** 11.45ms
- **Max:** 49.09ms
- **Std Dev:** 11.46ms
- **Throughput:** 56.32 queries/sec
- **Data Throughput:** 5,632 rows/sec
- **Row Count:** 100
- **Executions:** 10

## SQL Query

```sql
WITH RECURSIVE dir_hierarchy AS (
                    SELECT
                        id,
                        path,
                        name,
                        0 as depth,
                        path as root_path
                    FROM knowledge_graph.DirectoryNode
                    WHERE path = 'ee'
                    
                    UNION ALL
                    
                    SELECT
                        d.id,
                        d.path,
                        d.name,
                        dh.depth + 1,
                        dh.root_path
                    FROM knowledge_graph.DirectoryNode d
                    JOIN knowledge_graph.DirectoryNodeToDirectoryNode rel ON d.id = rel.target_id
                    JOIN dir_hierarchy dh ON rel.source_id = dh.id
                    WHERE dh.depth < 5
                )
                SELECT
                    path,
                    name,
                    depth,
                    root_path
                FROM dir_hierarchy
                WHERE depth > 0
                ORDER BY depth, path
                LIMIT 100
```

## Cypher Equivalent

```cypher
MATCH (root:Directory)-[:DIR_CONTAINS_DIR*1..5]->(child:Directory) WHERE root.path = 'ee' RETURN child.path, child.name, length(path) as depth, root.path as root_path ORDER BY depth, child.path LIMIT 100
```

## EXPLAIN Output

```
Expression (Project names)
  Limit (preliminary LIMIT (without OFFSET))
    Sorting (Sorting for ORDER BY)
      Expression ((Before ORDER BY + Projection))
        Filter ((WHERE + Change column names to column identifiers))
          ReadFromRecursiveCTEStep ((WITH RECURSIVE dir_hierarchy AS ((SELECT __table3.id AS id, __table3.path AS path, __table3.name AS name, 0 AS depth, __table3.path AS root_path FROM knowledge_graph.DirectoryNode AS __table3 WHERE __table3.path = 'ee') UNION ALL (SELECT __table5.id AS `d.id`, __table5.path AS `d.path`, __table5.name AS `d.name`, __table7.depth + 1 AS `plus(depth, 1)`, __table7.root_path AS root_path FROM knowledge_graph.DirectoryNode AS __table5 ALL INNER JOIN knowledge_graph.DirectoryNodeToDirectoryNode AS __)
```

