#!/bin/bash

set -e

# FalkorDB Benchmark Script with Resource Configuration
# 
# Docker Resource Limits (adjust based on your system):
# - Memory: Unlimited (uses all available system RAM)
# - Swap: Unlimited
# - Shared Memory: 8GB (for large graph transactions)
# - CPUs: Unlimited (uses all available)
# - File Descriptors: 262144 (for many open files)
#
# Usage:
#   ./falkordb.sh [stage] [size]
#
# Stages:
#   generate - Generate Parquet data files
#   load     - Load data into FalkorDB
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
#   ./falkordb.sh generate small
#   ./falkordb.sh load large
#   ./falkordb.sh query huge
#   ./falkordb.sh all large
#
# Persistence:
#   Data is persisted to Docker volume 'falkordb_bench_data' at /var/lib/falkordb/data
#   This ensures data survives container restarts
#   Use 'clean' stage to remove the volume and start fresh

# check if branch is falkordb-spike
if [ "$(git branch --show-current)" != "falkordb-spike-2" ]; then
    echo "Error: You are not on the falkordb-spike-2 branch"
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

FALKORDB_CONTAINER="falkordb-bench"
VOLUME_NAME="falkordb_bench_data"
LOGS_PID=""
STATS_PID=""

# Handle clean stage
if [ "$STAGE" == "clean" ]; then
    echo "=== CLEANING UP ==="
    echo "Stopping and removing FalkorDB container..."
    docker rm -f "$FALKORDB_CONTAINER" 2>/dev/null || true
    
    echo "Removing persistent volume: $VOLUME_NAME"
    docker volume rm "$VOLUME_NAME" 2>/dev/null || echo "Volume does not exist or already removed"
    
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

# Cleanup function to ensure container and logs are stopped (but keep volume for persistence)
cleanup() {
    echo ""
    echo "Stopping container and background processes..."
    if [ -n "$LOGS_PID" ]; then
        kill $LOGS_PID 2>/dev/null || true
    fi
    if [ -n "$STATS_PID" ]; then
        kill $STATS_PID 2>/dev/null || true
    fi
    docker rm -f "$FALKORDB_CONTAINER" 2>/dev/null || true
    echo "✓ Container stopped (persistent volume preserved: $VOLUME_NAME)"
    echo "  To remove the volume, run: docker volume rm $VOLUME_NAME"
    echo "  Or use: ./falkordb.sh clean"
}

# Register cleanup on script exit (normal or interrupted)
trap cleanup EXIT INT TERM

# Navigate to project root 
cd ../..
CSV_DIR="$(pwd)/gitlab_estimation_${DATASET_SIZE}"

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

# Step 1: Generate Parquet files (if requested)
if [ "$STAGE" == "generate" ] || [ "$STAGE" == "all" ]; then
    echo ""
    echo "=== STAGE 1: GENERATING DATA (size: $DATASET_SIZE) ==="
    RUST_BACKTRACE=full cargo run --release --bin falkor_test --features="falkor-test" -- generate "$DATASET_SIZE"
    echo "✓ Data generation complete"
fi

# Exit if only generating
if [ "$STAGE" == "generate" ]; then
    echo "Exiting after data generation (no FalkorDB needed)"
    exit 0
fi

# Step 2: Create persistent volume and start FalkorDB
echo ""
echo "=== STARTING FALKORDB ==="

# Create persistent volume if it doesn't exist
if ! docker volume inspect "$VOLUME_NAME" >/dev/null 2>&1; then
    echo "Creating persistent volume: $VOLUME_NAME"
    docker volume create "$VOLUME_NAME"
else
    echo "Using existing persistent volume: $VOLUME_NAME"
fi

echo "Starting FalkorDB with persistent storage and data directory mounted..."
docker rm -f "$FALKORDB_CONTAINER" 2>/dev/null || true

# Configure Docker with generous resources for massive datasets
# - Memory: No hard limit (use all available system RAM)
# - Swap: Unlimited
# - Shared Memory: 8GB (increased for large graph transactions)
# - CPUs: Unlimited (uses all available)
# - File Descriptors: 262144 (increased for many open files)
# - OOM Kill: Disabled (prevent Docker from killing container on memory pressure)
# - Persistent Volume: $VOLUME_NAME mounted to /var/lib/falkordb/data (for persistence)
# - Import Directory: $CSV_DIR mounted to /var/lib/FalkorDB/import (read-only, for CSV loading)
docker run -d --name "$FALKORDB_CONTAINER" --rm \
  -p 6379:6379 \
  -v "$VOLUME_NAME:/var/lib/falkordb/data" \
  -v "$CSV_DIR:/var/lib/FalkorDB/import:ro" \
  --memory="0" \
  --memory-swap="-1" \
  --shm-size="8g" \
  --cpus="0" \
  --oom-kill-disable \
  --ulimit nofile=262144:262144 \
  -e REDIS_ARGS="--maxmemory 0 --maxmemory-policy noeviction --appendonly yes --appendfsync everysec --timeout 300 --loglevel verbose" \
  falkordb/falkordb

echo "Waiting for FalkorDB to be ready..."
sleep 3

# Stream container logs in background to both stdout and file
echo "Streaming FalkorDB logs..."
echo "FalkorDB logs will be written to: falkordb.log"
docker logs -f "$FALKORDB_CONTAINER" 2>&1 | tee falkordb.log | sed 's/^/[FalkorDB] /' &
LOGS_PID=$!

# Stream container stats to file (JSON format)
echo "Streaming container stats to stats.log..."
echo "" > stats.log
while true; do
    docker stats "$FALKORDB_CONTAINER" --no-stream --format 'json' 2>/dev/null || break
    sleep 0.1
done >> stats.log &
STATS_PID=$!

# Give it a moment to start
sleep 2

# Step 3: Load data (if requested)
if [ "$STAGE" == "load" ] || [ "$STAGE" == "all" ]; then
    echo ""
    echo "=== STAGE 2: LOADING DATA (size: $DATASET_SIZE) ==="
    echo "Using CREATE mode (fast)"
    RUST_BACKTRACE=full cargo run --release --bin falkor_test --features="falkor-test" -- load "$DATASET_SIZE"
    echo "✓ Data loading complete"
fi

# Step 4: Run queries (if requested)
if [ "$STAGE" == "query" ] || [ "$STAGE" == "all" ]; then
    echo ""
    echo "=== STAGE 3: RUNNING QUERIES ==="
    RUST_BACKTRACE=full cargo run --release --bin falkor_test --features="falkor-test" -- query
    echo "✓ Query tests complete"
fi

echo ""
echo "=== ALL STAGES COMPLETE ==="

# Cleanup handled by trap