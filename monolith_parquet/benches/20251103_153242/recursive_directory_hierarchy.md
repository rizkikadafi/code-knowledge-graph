# Q7: Recursive Directory Hierarchy

**Type:** recursive_cte
**Status:** SUCCESS

## Performance Metrics

- **Mean:** 19.83ms
- **Median:** 15.38ms
- **P95:** 56.18ms
- **P99:** 56.18ms
- **Min:** 12.80ms
- **Max:** 56.18ms
- **Std Dev:** 13.01ms
- **Throughput:** 50.44 queries/sec
- **Data Throughput:** 5,044 rows/sec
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

