# Q4: Definition Degree (In/Out)

**Type:** basic
**Status:** SUCCESS

## Performance Metrics

- **Mean:** 60.26ms
- **Median:** 60.63ms
- **P95:** 66.61ms
- **P99:** 66.61ms
- **Min:** 55.55ms
- **Max:** 66.61ms
- **Std Dev:** 3.24ms
- **Throughput:** 16.59 queries/sec
- **Data Throughput:** 830 rows/sec
- **Row Count:** 50
- **Executions:** 10

## SQL Query

```sql
SELECT
                    def.name,
                    def.fqn,
                    def.definition_type,
                    count(DISTINCT out_rel.target_id) as out_degree,
                    count(DISTINCT in_rel.source_id) as in_degree
                FROM knowledge_graph.DefinitionNode def
                LEFT JOIN knowledge_graph.DefinitionNodeToDefinitionNode out_rel ON def.id = out_rel.source_id
                LEFT JOIN knowledge_graph.DefinitionNodeToDefinitionNode in_rel ON def.id = in_rel.target_id
                GROUP BY def.id, def.name, def.fqn, def.definition_type
                ORDER BY out_degree + in_degree DESC
                LIMIT 50
```

## Cypher Equivalent

```cypher
MATCH (def:Definition) OPTIONAL MATCH (def)-[out:DEFINES_DEFINITION]->() OPTIONAL MATCH ()-[in:DEFINES_DEFINITION]->(def) RETURN def.name, def.fqn, def.definition_type, count(DISTINCT out) as out_degree, count(DISTINCT in) as in_degree ORDER BY out_degree + in_degree DESC LIMIT 50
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
                          ReadFromMergeTree (knowledge_graph.DefinitionNodeToDefinitionNode)
                      Expression (Right Pre Join Actions)
                        Expression (Change column names to column identifiers)
                          ReadFromMergeTree (knowledge_graph.DefinitionNode)
                Expression (Right Pre Join Actions)
                  Expression (Change column names to column identifiers)
                    ReadFromMergeTree (knowledge_graph.DefinitionNodeToDefinitionNode)
```

