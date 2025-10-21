# Memgraph Docker Compose Setup

This guide explains how to use the `docker-compose.memgraph.yml` file to run Memgraph with the benchmark infrastructure.

## Quick Start

### 1. Start the Services

```bash
docker-compose -f docker-compose.memgraph.yml up -d
```

This will start:
- **Memgraph** (Graph database) on `localhost:7687`
- **Memgraph Lab** (Web UI) on `localhost:3000`

### 2. Verify Services are Running

```bash
docker-compose -f docker-compose.memgraph.yml ps
```

You should see:
```
NAME                          COMMAND                  SERVICE      STATUS
knowledge-graph-memgraph-1    "memgraph --bolt-ser"   memgraph     Up (healthy)
knowledge-graph-lab-1         "node /app/server/se"   lab          Up
```

### 3. Access Memgraph Lab

Open your browser and go to: http://localhost:3000

The Lab will automatically connect to Memgraph at `memgraph:7687` (the service name resolves inside Docker).

### 4. Run the Benchmark

```bash
cargo run --bin memgraph-benchmark -- \
  --dataset-size small \
  --concurrency 4 \
  --runs-per-query 10 \
  --output-file benchmark_results.csv
```

## Configuration

### Memory Limit

The docker-compose file sets `MEMGRAPH_MEMORY_LIMIT: "4096"` (4GB). Adjust this based on your system:

```yaml
environment:
  MEMGRAPH_MEMORY_LIMIT: "8192"  # For 8GB limit
```

### CSV Directory Mount

The CSV files are mounted at `/import` inside the container:

```yaml
volumes:
  - ./crates/database/gitlab_benchmark_csv:/import
```

This allows Memgraph to access CSV files generated on the host during benchmarking.

### Health Check

The setup includes a health check that waits for Memgraph to be ready:

```yaml
healthcheck:
  test: ["CMD", "mg_client", "--host", "localhost", "--port", "7687", "-c", "RETURN 1"]
  interval: 10s
  timeout: 5s
  retries: 5
```

The Lab service waits for this health check before starting, ensuring Memgraph is ready.

## Common Commands

### Stop Services

```bash
docker-compose -f docker-compose.memgraph.yml stop
```

### Restart Services

```bash
docker-compose -f docker-compose.memgraph.yml restart
```

### View Logs

```bash
# All services
docker-compose -f docker-compose.memgraph.yml logs -f

# Specific service
docker-compose -f docker-compose.memgraph.yml logs -f memgraph
docker-compose -f docker-compose.memgraph.yml logs -f lab
```

### Clean Up (Remove Containers)

```bash
docker-compose -f docker-compose.memgraph.yml down
```

To also remove volumes:

```bash
docker-compose -f docker-compose.memgraph.yml down -v
```

## Troubleshooting

### Connection Refused

If you get "Connection refused" when running the benchmark:

1. Check services are running:
   ```bash
   docker-compose -f docker-compose.memgraph.yml ps
   ```

2. Check Memgraph logs:
   ```bash
   docker-compose -f docker-compose.memgraph.yml logs memgraph
   ```

3. Wait a bit longer for the health check to pass, then retry.

### CSV File Not Found

This error means the volume mount isn't working. Verify:

1. CSV files exist:
   ```bash
   ls crates/database/gitlab_benchmark_csv/
   ```

2. Restart the container with proper volume mount:
   ```bash
   docker-compose -f docker-compose.memgraph.yml down
   docker-compose -f docker-compose.memgraph.yml up -d
   ```

### Out of Memory

If benchmarks fail with memory errors:

1. Increase the memory limit in the compose file
2. Or increase Docker Desktop memory limit (in settings)

### Port Already in Use

If ports 7687, 7444, or 3000 are already in use:

1. Option A: Stop the conflicting service
2. Option B: Change ports in the compose file (not recommended for benchmarking)

## Full Benchmark Workflow

```bash
# 1. Start services
docker-compose -f docker-compose.memgraph.yml up -d

# 2. Wait for health check (10-15 seconds)
sleep 15

# 3. Run benchmark
cargo run --bin memgraph-benchmark -- \
  --dataset-size medium \
  --concurrency 8 \
  --runs-per-query 50 \
  --output-file memgraph_benchmark.csv

# 4. View results
cat crates/database/memgraph_benchmark.csv

# 5. Optional: Open Lab UI for visualization
# Navigate to http://localhost:3000

# 6. Clean up when done
docker-compose -f docker-compose.memgraph.yml down
```

## Service Dependencies

The compose file defines that the Lab service depends on Memgraph being healthy:

```yaml
depends_on:
  memgraph:
    condition: service_healthy
```

This ensures:
1. Memgraph starts first
2. Lab waits for Memgraph to pass health check
3. Lab automatically connects to Memgraph when both are ready

## Network

Both services are on the same Docker network (default bridge network created by docker-compose). This allows them to communicate by service name:
- Memgraph can be reached at `memgraph:7687` from within Lab
- The benchmark tool on the host connects via `localhost:7687`
