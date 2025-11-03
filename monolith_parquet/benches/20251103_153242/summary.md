# ClickHouse Query Benchmark Results

**Timestamp:** 2025-11-03T15:32:42.529217
**Database:** knowledge_graph
**Iterations per query:** 10
**Warmup iterations:** 2

## Summary Statistics

- Total queries executed: 10
- Successful queries: 10
- Failed queries: 0

### Overall Statistics

- Mean execution time: 93.59ms
- Median execution time: 35.26ms
- Mean P95: 114.32ms
- Mean P99: 114.32ms
- Min execution time: 9.72ms
- Max execution time: 468.45ms

## Results Table

| Query | Type | Mean (ms) | Median (ms) | P95 (ms) | P99 (ms) | Min (ms) | Max (ms) | Throughput (qps) | Rows | Status |
|-------|------|----------|-------------|----------|----------|----------|----------|------------------|------|--------|
| Q1: Files in Directory | basic | 16.22 | 13.53 | 38.18 | 38.18 | 9.72 | 38.18 | 61.65 | 13 | OK |
| Q2: Definitions in File | basic | 24.13 | 20.88 | 48.68 | 48.68 | 16.09 | 48.68 | 41.45 | 100 | OK |
| Q3: Imports in File | basic | 14.56 | 11.98 | 35.14 | 35.14 | 10.63 | 35.14 | 68.70 | 29 | OK |
| Q4: Definition Degree (In/Out) | basic | 65.79 | 61.74 | 96.25 | 96.25 | 59.34 | 96.25 | 15.20 | 50 | OK |
| Q5: File Definition Count | basic | 27.22 | 24.98 | 44.96 | 44.96 | 19.49 | 44.96 | 36.73 | 50 | OK |
| Q6: Recursive Directory Tree | recursive_cte | 36.94 | 34.79 | 54.78 | 54.78 | 31.56 | 54.78 | 27.07 | 100 | OK |
| Q7: Recursive Directory Hierarchy | recursive_cte | 19.83 | 15.38 | 56.18 | 56.18 | 12.80 | 56.18 | 50.44 | 100 | OK |
| Q8: Recursive Definition Dependencies | recursive_cte | 446.01 | 442.39 | 468.45 | 468.45 | 434.38 | 468.45 | 2.24 | 50 | OK |
| Q9: Recursive Dependency Tree | recursive_cte | 161.83 | 161.06 | 171.13 | 171.13 | 159.06 | 171.13 | 6.18 | 50 | OK |
| Q10: Recursive Neighborhood Query | recursive_cte | 123.41 | 124.02 | 129.47 | 129.47 | 116.56 | 129.47 | 8.10 | 50 | OK |
