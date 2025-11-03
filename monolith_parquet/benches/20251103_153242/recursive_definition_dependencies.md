# Q8: Recursive Definition Dependencies

**Type:** recursive_cte
**Status:** SUCCESS

## Performance Metrics

- **Mean:** 446.01ms
- **Median:** 442.39ms
- **P95:** 468.45ms
- **P99:** 468.45ms
- **Min:** 434.38ms
- **Max:** 468.45ms
- **Std Dev:** 10.87ms
- **Throughput:** 2.24 queries/sec
- **Data Throughput:** 112 rows/sec
- **Row Count:** 50
- **Executions:** 10

## SQL Query

```sql
WITH RECURSIVE def_paths AS (
                    SELECT
                        id,
                        name,
                        fqn,
                        [id] as path,
                        0 as distance
                    FROM knowledge_graph.DefinitionNode
                    WHERE definition_type = 'Method'
                    
                    UNION ALL
                    
                    SELECT
                        d.id,
                        d.name,
                        d.fqn,
                        arrayConcat(dp.path, [d.id]),
                        dp.distance + 1
                    FROM knowledge_graph.DefinitionNode d
                    JOIN knowledge_graph.DefinitionNodeToDefinitionNode rel ON d.id = rel.target_id
                    JOIN def_paths dp ON rel.source_id = dp.id
                    WHERE NOT has(dp.path, d.id)
                        AND dp.distance < 3
                )
                SELECT DISTINCT
                    name,
                    fqn,
                    distance
                FROM def_paths
                WHERE distance > 0
                ORDER BY distance, name
                LIMIT 50
```

## Cypher Equivalent

```cypher
MATCH path = (def1:Definition)-[:DEFINES_DEFINITION*1..3]->(def2:Definition) WHERE def1.definition_type = 'Method' RETURN DISTINCT def2.name, def2.fqn, length(path) as distance ORDER BY distance, def2.name LIMIT 50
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
              Filter ((WHERE + Change column names to column identifiers))
                ReadFromRecursiveCTEStep ((WITH RECURSIVE def_paths AS ((SELECT __table3.id AS id, __table3.name AS name, __table3.fqn AS fqn, [__table3.id] AS path, 0 AS distance FROM knowledge_graph.DefinitionNode AS __table3 WHERE __table3.definition_type = 'Method') UNION ALL (SELECT __table5.id AS `d.id`, __table5.name AS `d.name`, __table5.fqn AS `d.fqn`, arrayConcat(__table7.path, [__table5.id]) AS `arrayConcat(path, [d.id])`, __table7.distance + 1 AS `plus(distance, 1)` FROM knowledge_graph.DefinitionNode AS __table5 ALL INNER J)
```

