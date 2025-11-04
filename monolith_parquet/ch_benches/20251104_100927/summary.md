# ClickHouse Query Benchmark Results

**Timestamp:** 2025-11-04T10:09:27.998876
**Database:** knowledge_graph
**Iterations per query:** 10
**Warmup iterations:** 2

## Summary Statistics

- Total queries executed: 10
- Successful queries: 10
- Failed queries: 0

### Overall Statistics

- Mean execution time: 89.92ms
- Median execution time: 30.26ms
- Mean P95: 107.83ms
- Mean P99: 107.83ms
- Min execution time: 7.71ms
- Max execution time: 445.28ms

## Results Table

| Query | Type | Mean (ms) | Median (ms) | P95 (ms) | P99 (ms) | Min (ms) | Max (ms) | Throughput (qps) | Rows | Status |
|-------|------|----------|-------------|----------|----------|----------|----------|------------------|------|--------|
| Q1: Files in Directory | basic | 14.04 | 9.75 | 39.33 | 39.33 | 8.27 | 39.33 | 71.24 | 13 | OK |
| Q2: Definitions in File | basic | 19.09 | 15.03 | 48.40 | 48.40 | 14.10 | 48.40 | 52.37 | 100 | OK |
| Q3: Imports in File | basic | 12.45 | 9.11 | 34.36 | 34.36 | 7.71 | 34.36 | 80.32 | 29 | OK |
| Q4: Definition Degree (In/Out) | basic | 60.26 | 60.63 | 66.61 | 66.61 | 55.55 | 66.61 | 16.59 | 50 | OK |
| Q5: File Definition Count | basic | 23.56 | 19.62 | 48.87 | 48.87 | 18.52 | 48.87 | 42.44 | 50 | OK |
| Q6: Recursive Directory Tree | recursive_cte | 32.93 | 30.26 | 51.56 | 51.56 | 29.23 | 51.56 | 30.36 | 100 | OK |
| Q7: Recursive Directory Hierarchy | recursive_cte | 17.75 | 13.49 | 49.09 | 49.09 | 11.45 | 49.09 | 56.32 | 100 | OK |
| Q8: Recursive Definition Dependencies | recursive_cte | 438.52 | 437.92 | 445.28 | 445.28 | 432.22 | 445.28 | 2.28 | 50 | OK |
| Q9: Recursive Dependency Tree | recursive_cte | 160.42 | 159.78 | 166.66 | 166.66 | 157.14 | 166.66 | 6.23 | 50 | OK |
| Q10: Recursive Neighborhood Query | recursive_cte | 120.21 | 119.51 | 128.15 | 128.15 | 115.02 | 128.15 | 8.32 | 50 | OK |
