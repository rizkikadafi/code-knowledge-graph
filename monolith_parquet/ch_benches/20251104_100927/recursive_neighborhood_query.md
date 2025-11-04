# Q10: Recursive Neighborhood Query

**Type:** recursive_cte
**Status:** SUCCESS

## Performance Metrics

- **Mean:** 120.21ms
- **Median:** 119.51ms
- **P95:** 128.15ms
- **P99:** 128.15ms
- **Min:** 115.02ms
- **Max:** 128.15ms
- **Std Dev:** 4.60ms
- **Throughput:** 8.32 queries/sec
- **Data Throughput:** 416 rows/sec
- **Row Count:** 50
- **Executions:** 10

## SQL Query

```sql
WITH RECURSIVE neighborhood AS (
                    SELECT
                        id,
                        name,
                        fqn,
                        definition_type,
                        0 as distance
                    FROM knowledge_graph.DefinitionNode
                    WHERE definition_type = 'Method'
                    
                    UNION ALL
                    
                    SELECT DISTINCT
                        d.id,
                        d.name,
                        d.fqn,
                        d.definition_type,
                        n.distance + 1
                    FROM neighborhood n
                    JOIN knowledge_graph.DefinitionNodeToDefinitionNode rel ON
                        n.id = rel.source_id OR n.id = rel.target_id
                    JOIN knowledge_graph.DefinitionNode d ON
                        (d.id = rel.target_id AND n.id = rel.source_id) OR
                        (d.id = rel.source_id AND n.id = rel.target_id)
                    WHERE n.distance < 2
                )
                SELECT
                    name,
                    fqn,
                    definition_type,
                    min_distance
                FROM (
                    SELECT DISTINCT
                        id,
                        name,
                        fqn,
                        definition_type,
                        min(distance) as min_distance
                    FROM neighborhood
                    WHERE distance > 0
                    GROUP BY id, name, fqn, definition_type
                )
                ORDER BY min_distance, name
                LIMIT 50
```

## Cypher Equivalent

```cypher
MATCH (start:Definition {definition_type: 'Method'})-[*1..2]-(neighbor:Definition) RETURN DISTINCT neighbor.name, neighbor.fqn, neighbor.definition_type ORDER BY neighbor.name LIMIT 50
```

## EXPLAIN Output

```
Expression (Project names)
  Limit (preliminary LIMIT (without OFFSET))
    Sorting (Sorting for ORDER BY)
      Expression ((Before ORDER BY + (Projection + (Change column names to column identifiers + (Project names + Projection)))))
        Aggregating
          Expression (Before GROUP BY)
            Filter ((WHERE + Change column names to column identifiers))
              ReadFromRecursiveCTEStep ((WITH RECURSIVE neighborhood AS ((SELECT __table4.id AS id, __table4.name AS name, __table4.fqn AS fqn, __table4.definition_type AS definition_type, 0 AS distance FROM knowledge_graph.DefinitionNode AS __table4 WHERE __table4.definition_type = 'Method') UNION ALL (SELECT DISTINCT __table8.id AS `d.id`, __table8.name AS `d.name`, __table8.fqn AS `d.fqn`, __table8.definition_type AS `d.definition_type`, __table6.distance + 1 AS `plus(distance, 1)` FROM neighborhood AS __table6 ALL INNER JOIN knowl)
```

