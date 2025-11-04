# DuckDB Query Benchmark Results

**Timestamp:** 2025-11-04T11:25:50.563429
**Database:** knowledge_graph.duckdb
**Iterations per query:** 10
**Warmup iterations:** 2

## Summary Statistics

- Total queries executed: 10
- Successful queries: 9
- Failed queries: 1

### Overall Statistics

- Mean execution time: 795.76ms
- Median execution time: 21.63ms
- Mean P95: 861.73ms
- Mean P99: 861.73ms
- Min execution time: 1.28ms
- Max execution time: 6713.60ms

## Results Table

| Query | Type | Mean (ms) | Median (ms) | P95 (ms) | P99 (ms) | Min (ms) | Max (ms) | Throughput (qps) | Rows | Status |
|-------|------|----------|-------------|----------|----------|----------|----------|------------------|------|--------|
| Q1: Files in Directory | basic | 2.09 | 1.77 | 4.39 | 4.39 | 1.28 | 4.39 | 478.19 | 13 | OK |
| Q2: Definitions in File | basic | 12.71 | 12.02 | 16.32 | 16.32 | 11.64 | 16.32 | 78.67 | 100 | OK |
| Q3: Imports in File | basic | 13.00 | 11.23 | 25.12 | 25.12 | 9.64 | 25.12 | 76.91 | 29 | OK |
| Q4: Definition Degree (In/Out) | basic | 325.85 | 325.04 | 335.44 | 335.44 | 318.49 | 335.44 | 3.07 | 50 | OK |
| Q5: File Definition Count | basic | 30.43 | 28.62 | 43.22 | 43.22 | 28.22 | 43.22 | 32.87 | 50 | OK |
| Q6: Recursive Directory Tree | recursive_cte | 22.72 | 21.25 | 32.76 | 32.76 | 20.78 | 32.76 | 44.02 | 100 | OK |
| Q7: Recursive Directory Hierarchy | recursive_cte | 10.06 | 8.49 | 20.40 | 20.40 | 7.29 | 20.40 | 99.40 | 100 | OK |
| Q8: Recursive Definition Dependencies | recursive_cte | 6241.98 | 6409.60 | 6713.60 | 6713.60 | 5646.45 | 6713.60 | 0.16 | 50 | OK |
| Q9: Recursive Dependency Tree | recursive_cte | 503.02 | 477.87 | 564.31 | 564.31 | 455.75 | 564.31 | 1.99 | 50 | OK |
| Q10: Recursive Neighborhood Query | recursive_cte | - | - | - | - | - | - | - | - | ERROR |
