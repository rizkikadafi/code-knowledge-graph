# ClickHouse Query Benchmark Results

**Timestamp:** 2025-11-03T15:28:01.519297
**Database:** knowledge_graph
**Iterations per query:** 10
**Warmup iterations:** 2

## Summary Statistics

- Total queries executed: 10
- Successful queries: 10
- Failed queries: 0

### Overall Statistics

- Mean execution time: 90.86ms
- Median execution time: 31.43ms
- Mean P95: 109.79ms
- Mean P99: 109.79ms
- Min execution time: 7.85ms
- Max execution time: 453.27ms

## Results Table

| Query | Type | Mean (ms) | Median (ms) | P95 (ms) | P99 (ms) | Min (ms) | Max (ms) | Throughput (qps) | Rows | Status |
|-------|------|----------|-------------|----------|----------|----------|----------|------------------|------|--------|
| Q1: Files in Directory | basic | 14.91 | 10.83 | 42.70 | 42.70 | 8.22 | 42.70 | 67.06 | 13 | OK |
| Q2: Definitions in File | basic | 20.12 | 16.52 | 47.37 | 47.37 | 15.08 | 47.37 | 49.71 | 100 | OK |
| Q3: Imports in File | basic | 13.24 | 9.20 | 38.57 | 38.57 | 7.85 | 38.57 | 75.56 | 29 | OK |
| Q4: Definition Degree (In/Out) | basic | 61.47 | 60.66 | 67.78 | 67.78 | 58.56 | 67.78 | 16.27 | 50 | OK |
| Q5: File Definition Count | basic | 25.26 | 20.64 | 62.25 | 62.25 | 18.29 | 62.25 | 39.59 | 50 | OK |
| Q6: Recursive Directory Tree | recursive_cte | 34.18 | 31.43 | 53.40 | 53.40 | 30.71 | 53.40 | 29.26 | 100 | OK |
| Q7: Recursive Directory Hierarchy | recursive_cte | 16.50 | 13.57 | 39.00 | 39.00 | 11.69 | 39.00 | 60.60 | 100 | OK |
| Q8: Recursive Definition Dependencies | recursive_cte | 444.30 | 444.34 | 453.27 | 453.27 | 438.08 | 453.27 | 2.25 | 50 | OK |
| Q9: Recursive Dependency Tree | recursive_cte | 160.58 | 159.28 | 169.49 | 169.49 | 157.22 | 169.49 | 6.23 | 50 | OK |
| Q10: Recursive Neighborhood Query | recursive_cte | 118.06 | 118.83 | 124.03 | 124.03 | 112.01 | 124.03 | 8.47 | 50 | OK |
