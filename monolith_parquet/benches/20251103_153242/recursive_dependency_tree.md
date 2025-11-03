# Q9: Recursive Dependency Tree

**Type:** recursive_cte
**Status:** SUCCESS

## Performance Metrics

- **Mean:** 161.83ms
- **Median:** 161.06ms
- **P95:** 171.13ms
- **P99:** 171.13ms
- **Min:** 159.06ms
- **Max:** 171.13ms
- **Std Dev:** 3.42ms
- **Throughput:** 6.18 queries/sec
- **Data Throughput:** 309 rows/sec
- **Row Count:** 50
- **Executions:** 10

## SQL Query

```sql
WITH RECURSIVE dep_tree AS (
                    SELECT
                        def.id,
                        def.name,
                        def.fqn,
                        def.definition_type,
                        0 as depth
                    FROM knowledge_graph.DefinitionNode def
                    WHERE def.definition_type = 'Class'
                    
                    UNION ALL
                    
                    SELECT
                        d.id,
                        d.name,
                        d.fqn,
                        d.definition_type,
                        dt.depth + 1
                    FROM knowledge_graph.DefinitionNode d
                    JOIN knowledge_graph.DefinitionNodeToDefinitionNode rel ON d.id = rel.target_id
                    JOIN dep_tree dt ON rel.source_id = dt.id
                    WHERE dt.depth < 3
                )
                SELECT DISTINCT
                    name,
                    fqn,
                    definition_type,
                    min(depth) as min_depth
                FROM dep_tree
                GROUP BY id, name, fqn, definition_type
                ORDER BY min_depth, name
                LIMIT 50
```

## Cypher Equivalent

```cypher
MATCH (def1:Definition)-[:DEFINES_DEFINITION*1..3]->(def2:Definition) WHERE def1.definition_type = 'Class' RETURN DISTINCT def2.name, def2.fqn, def2.definition_type ORDER BY def2.name LIMIT 50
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
              Aggregating
                Expression ((Before GROUP BY + Change column names to column identifiers))
                  ReadFromRecursiveCTEStep ((WITH RECURSIVE dep_tree AS ((SELECT __table3.id AS id, __table3.name AS name, __table3.fqn AS fqn, __table3.definition_type AS definition_type, 0 AS depth FROM knowledge_graph.DefinitionNode AS __table3 WHERE __table3.definition_type = 'Class') UNION ALL (SELECT __table5.id AS `d.id`, __table5.name AS `d.name`, __table5.fqn AS `d.fqn`, __table5.definition_type AS `d.definition_type`, __table7.depth + 1 AS `plus(depth, 1)` FROM knowledge_graph.DefinitionNode AS __table5 ALL INNER JOIN knowledge_)
```

