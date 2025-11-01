#!/bin/bash

set -e

# Neo4j Benchmark Script with Resource Configuration
# 
# Docker Resource Limits (adjust based on your system):
# - Memory: Unlimited (uses all available system RAM)
# - Swap: Unlimited
# - Shared Memory: 8GB (for large graph operations)
# - CPUs: Unlimited (uses all available)
# - File Descriptors: 262144 (for many open files)
#
# Usage:
#   ./neo4j.sh [stage] [size]
#
# Stages:
#   generate - Generate Parquet data files
#   load     - Load data into Neo4j
#   query    - Run performance test queries
#   all      - Run all stages (default)
#   clean    - Remove persistent volume and generated data
#
# Dataset Sizes:
#   small    - 50 users, 20 projects, ~500 items
#   large    - 1K users, 500 projects, ~50K items (default)
#   huge     - 10K users, 6K projects, ~600K items
#   giant    - 100K users, 60K projects, ~60M items
#
# Examples:
#   ./neo4j.sh generate small
#   ./neo4j.sh load large
#   ./neo4j.sh query huge
#   ./neo4j.sh all large
#
# Persistence:
#   Data is persisted to Docker volumes:
#     - 'neo4j_bench_data' mounted to /data (database data)
#     - 'neo4j_bench_logs' mounted to /logs (log files)
#   This ensures data survives container restarts
#   Use 'clean' stage to remove the volumes and start fresh

# check if branch is neo4j-spike (adjust branch name as needed)
BRANCH_NAME="neo4j-analysis"
if [ "$(git branch --show-current)" != "$BRANCH_NAME" ]; then
    echo "Error: You are not on the $BRANCH_NAME branch"
    echo "Current branch: $(git branch --show-current)"
    exit 1
fi

STAGE="${1:-all}"
DATASET_SIZE="${2:-large}"

# Validate dataset size
case "$DATASET_SIZE" in
    small|large|huge|giant)
        ;;
    *)
        echo "Invalid dataset size: $DATASET_SIZE"
        echo "Must be one of: small, large, huge, giant"
        exit 1
        ;;
esac

NEO4J_CONTAINER="neo4j-bench"
DATA_VOLUME_NAME="neo4j_bench_data"
LOGS_VOLUME_NAME="neo4j_bench_logs"
LOGS_PID=""
STATS_PID=""
NEO4J_VERSION="2025.10.1-community-bullseye"

# Handle clean stage
if [ "$STAGE" == "clean" ]; then
    echo "=== CLEANING UP ==="
    echo "Stopping and removing Neo4j container..."
    docker rm -f "$NEO4J_CONTAINER" 2>/dev/null || true
    
    echo "Removing persistent data volume: $DATA_VOLUME_NAME"
    docker volume rm "$DATA_VOLUME_NAME" 2>/dev/null || echo "Data volume does not exist or already removed"
    
    echo "Removing persistent logs volume: $LOGS_VOLUME_NAME"
    docker volume rm "$LOGS_VOLUME_NAME" 2>/dev/null || echo "Logs volume does not exist or already removed"
    
    # Optional: Remove generated data directories
    # Uncomment to clean up all dataset sizes
    # for size in small large huge giant; do
    #     data_dir="$(pwd)/gitlab_estimation_${size}"
    #     if [ -d "$data_dir" ]; then
    #         rm -rf "$data_dir"
    #         echo "✓ Removed $data_dir"
    #     fi
    # done
    
    echo ""
    echo "✓ Cleanup complete"
    exit 0
fi

# Cleanup function to stop container and background processes (volumes persist for next run)
cleanup() {
    echo ""
    echo "Stopping container and background processes..."
    if [ -n "$LOGS_PID" ]; then
        kill $LOGS_PID 2>/dev/null || true
    fi
    if [ -n "$STATS_PID" ]; then
        kill $STATS_PID 2>/dev/null || true
    fi
    docker stop "$NEO4J_CONTAINER" 2>/dev/null || true
    docker rm -f "$NEO4J_CONTAINER" 2>/dev/null || true
    echo "✓ Container stopped and removed (volumes preserved for next run)"
    echo "  Data volume: $DATA_VOLUME_NAME (data persists)"
    echo "  Logs volume: $LOGS_VOLUME_NAME (logs persist)"
    echo "  To remove volumes and start fresh: ./neo4j.sh clean"
}

# Register cleanup on script exit (normal or interrupted)
trap cleanup EXIT INT TERM

# Navigate to project root 
cd ../..
DATA_DIR="$(pwd)/gitlab_estimation_${DATASET_SIZE}"

# Check if Docker has enough resources configured
echo "Checking Docker resources..."
DOCKER_INFO=$(docker info 2>/dev/null || echo "")
if [ -n "$DOCKER_INFO" ]; then
    echo "✓ Docker is running"
    # Note: Docker Desktop on macOS may not report accurate memory limits via 'docker info'
    # Users should verify in Docker Desktop settings: Preferences → Resources
else
    echo "⚠ Warning: Could not get Docker info. Ensure Docker is running."
fi

# # Step 1: Generate Parquet files (if requested)
# if [ "$STAGE" == "generate" ] || [ "$STAGE" == "all" ]; then
#     echo ""
#     echo "=== STAGE 1: GENERATING DATA (size: $DATASET_SIZE) ==="
#     RUST_BACKTRACE=full cargo run --release --bin neo4j_test --features="neo4j-test" -- generate "$DATASET_SIZE"
#     echo "✓ Data generation complete"
# fi

# # Exit if only generating
# if [ "$STAGE" == "generate" ]; then
#     echo "Exiting after data generation (no Neo4j needed)"
#     exit 0
# fi

# Step 2: Create persistent volumes and start Neo4j
echo ""
echo "=== STARTING NEO4J ==="

# Create persistent data volume if it doesn't exist
if ! docker volume inspect "$DATA_VOLUME_NAME" >/dev/null 2>&1; then
    echo "Creating persistent data volume: $DATA_VOLUME_NAME"
    docker volume create "$DATA_VOLUME_NAME"
else
    echo "Using existing persistent data volume: $DATA_VOLUME_NAME"
fi

# Create persistent logs volume if it doesn't exist
if ! docker volume inspect "$LOGS_VOLUME_NAME" >/dev/null 2>&1; then
    echo "Creating persistent logs volume: $LOGS_VOLUME_NAME"
    docker volume create "$LOGS_VOLUME_NAME"
else
    echo "Using existing persistent logs volume: $LOGS_VOLUME_NAME"
fi

echo "Starting Neo4j with persistent storage and data directory mounted..."

# Remove any existing container (we always create fresh, but reuse volumes)
docker rm -f "$NEO4J_CONTAINER" 2>/dev/null || true

# Configure Docker with generous resources for massive datasets
# - Memory: No hard limit (use all available system RAM)
# - Swap: Unlimited
# - Shared Memory: 8GB (increased for large graph transactions)
# - CPUs: Unlimited (uses all available)
# - File Descriptors: 262144 (increased for many open files)
# - OOM Kill: Disabled (prevent Docker from killing container on memory pressure)
# - Persistent Volumes:
#     - $DATA_VOLUME_NAME mounted to /data (database data persistence)
#     - $LOGS_VOLUME_NAME mounted to /logs (log file persistence)
# - Import Directory: $DATA_DIR mounted to /var/lib/neo4j/import (read-write, Neo4j needs write access for chown operations)
# Neo4j configuration (see https://neo4j.com/docs/operations-manual/current/docker/):
#   - NEO4J_AUTH: neo4j/password (sets initial password, only works on fresh database)
#   - NEO4J_PLUGINS: ["apoc"] (installs APOC plugin for advanced procedures)
#   - NEO4J_dbms_memory_heap_initial__size: 8G (initial Java heap size)
#   - NEO4J_dbms_memory_heap_max__size: 16G (maximum Java heap size)
#   - NEO4J_dbms_memory_pagecache_size: 8G (page cache size for data files)
#   - NEO4J_dbms_security_procedures_unrestricted: apoc.* (allows all APOC procedures)
#   - NEO4J_dbms_security_procedures_allowlist: apoc.* (whitelist for APOC procedures)
# Note: Parallel runtime is Enterprise-only (Neo4j 5.13+) and not available in Community edition.
#       Block storage format (Neo4j 5.17+) is enabled automatically for new databases in Enterprise edition.
docker run -d --name "$NEO4J_CONTAINER" \
  -p 7474:7474 \
  -p 7687:7687 \
  -v "$DATA_VOLUME_NAME:/data" \
  -v "$LOGS_VOLUME_NAME:/logs" \
  -v "$DATA_DIR:/var/lib/neo4j/import" \
  --memory="0" \
  --memory-swap="-1" \
  --shm-size="8g" \
  --cpus="0" \
  -e NEO4J_AUTH=neo4j/password \
  -e NEO4J_PLUGINS='["apoc"]' \
  -e NEO4J_dbms_memory_heap_initial__size=4G \
  -e NEO4J_dbms_memory_heap_max__size=16G \
  -e NEO4J_dbms_memory_pagecache_size=4G \
  -e NEO4J_dbms_security_procedures_unrestricted=apoc.* \
  -e NEO4J_dbms_security_procedures_allowlist=apoc.* \
  "neo4j:${NEO4J_VERSION}"

echo "Waiting for Neo4j to be ready..."
sleep 5

# Wait for Neo4j to actually be ready (check multiple endpoints)
# Try the browser endpoint first (most reliable), then fall back to root
MAX_RETRIES=60
RETRY_COUNT=0
while [ $RETRY_COUNT -lt $MAX_RETRIES ]; do
    # Check if Neo4j HTTP endpoint is responding
    # Try /browser endpoint which is more reliable than root
    if curl -s -f http://localhost:7474/browser/ >/dev/null 2>&1 || \
       curl -s -f http://localhost:7474/ >/dev/null 2>&1; then
        echo "✓ Neo4j HTTP endpoint is responding"
        
        # Additional check: try to verify Neo4j is actually ready (not just HTTP server)
        # Check if we can get database info (this requires auth, but endpoint should respond)
        if curl -s -o /dev/null -w "%{http_code}" http://localhost:7474/db/neo4j | grep -q "200\|401\|403"; then
            echo "✓ Neo4j is ready and accepting connections"
            break
        fi
    fi
    RETRY_COUNT=$((RETRY_COUNT + 1))
    echo "  Waiting for Neo4j... ($RETRY_COUNT/$MAX_RETRIES)"
    sleep 5
done

if [ $RETRY_COUNT -eq $MAX_RETRIES ]; then
    echo "⚠ Warning: Neo4j may not be fully ready after $MAX_RETRIES attempts"
    echo "  Check container logs: docker logs $NEO4J_CONTAINER"
    echo "  Continuing anyway..."
fi

# Stream container logs in background to both stdout and file
echo "Streaming Neo4j logs..."
echo "Neo4j logs will be written to: neo4j.log"
docker logs -f "$NEO4J_CONTAINER" 2>&1 | tee neo4j.log | sed 's/^/[Neo4j] /' &
LOGS_PID=$!

# Stream container stats to file (JSON format)
echo "Streaming container stats to stats.log..."
echo "" > stats.log
while true; do
    docker stats "$NEO4J_CONTAINER" --no-stream --format 'json' 2>/dev/null || break
    sleep 0.1
done >> stats.log &
STATS_PID=$!

# Give it a moment to start
sleep 2

# Step 3: Load data (if requested)
if [ "$STAGE" == "load" ] || [ "$STAGE" == "all" ]; then
    echo ""
    echo "=== STAGE 2: LOADING DATA (size: $DATASET_SIZE) ==="
    RUST_BACKTRACE=full cargo run --release --bin neo4j_test --features="neo4j-test" -- load "$DATASET_SIZE"
    echo "✓ Data loading complete"
fi

# Step 4: Run queries (if requested)
if [ "$STAGE" == "query" ] || [ "$STAGE" == "all" ]; then
    echo ""
    echo "=== STAGE 3: RUNNING QUERIES (size: $DATASET_SIZE) ==="
    RUST_BACKTRACE=full cargo run --release --bin neo4j_test --features="neo4j-test" -- query "$DATASET_SIZE"
    echo "✓ Query tests complete"
fi

echo ""
echo "=== ALL STAGES COMPLETE ==="

# Cleanup handled by trap
