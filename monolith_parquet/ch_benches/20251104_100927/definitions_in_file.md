# Q2: Definitions in File

**Type:** basic
**Status:** SUCCESS

## Performance Metrics

- **Mean:** 19.09ms
- **Median:** 15.03ms
- **P95:** 48.40ms
- **P99:** 48.40ms
- **Min:** 14.10ms
- **Max:** 48.40ms
- **Std Dev:** 10.59ms
- **Throughput:** 52.37 queries/sec
- **Data Throughput:** 5,237 rows/sec
- **Row Count:** 100
- **Executions:** 10

## SQL Query

```sql
SELECT
                    def.id,
                    def.name,
                    def.fqn,
                    def.definition_type,
                    def.start_line,
                    def.end_line
                FROM knowledge_graph.FileNode f
                JOIN knowledge_graph.FileNodeToDefinitionNode rel ON f.id = rel.source_id
                JOIN knowledge_graph.DefinitionNode def ON rel.target_id = def.id
                WHERE f.path LIKE '%project.rb'
                ORDER BY def.start_line
                LIMIT 100
```

## Cypher Equivalent

```cypher
MATCH (f:File)-[:FILE_DEFINES]->(def:Definition) WHERE f.path =~ '.*project.rb' RETURN def ORDER BY def.start_line LIMIT 100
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
                      ReadFromMergeTree (knowledge_graph.FileNode)
                  Expression (Right Pre Join Actions)
                    Expression (Change column names to column identifiers)
                      ReadFromMergeTree (knowledge_graph.FileNodeToDefinitionNode)
            Expression (Right Pre Join Actions)
              Expression (Change column names to column identifiers)
                ReadFromMergeTree (knowledge_graph.DefinitionNode)
```

