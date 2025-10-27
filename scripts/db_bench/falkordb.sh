#!/bin/bash

set -e

# FalkorDB Benchmark Script with Resource Configuration
# 
# Docker Resource Limits (adjust based on your system):
# - Memory: 32GB (set to ~50% of your system RAM)
# - Swap: 48GB total (32GB mem + 16GB additional swap)
# - Shared Memory: 4GB (for large transactions)
# - CPUs: Unlimited (uses all available)
# - File Descriptors: 65536 (for many open files)
#
# To check your system resources:
#   - Total RAM: sysctl hw.memsize (macOS) or free -h (Linux)
#   - Available CPUs: sysctl -n hw.ncpu (macOS) or nproc (Linux)
#   - Docker resources: docker stats
#
# If you have less RAM, reduce --memory and --memory-swap proportionally:
#   - 16GB system: --memory="8g" --memory-swap="12g"
#   - 32GB system: --memory="16g" --memory-swap="24g"
#   - 64GB system: --memory="32g" --memory-swap="48g" (current)

# check if branch is falkordb-spike
if [ "$(git branch --show-current)" != "falkordb-spike-2" ]; then
    echo "Error: You are not on the falkordb-spike-2 branch"
    exit 1
fi

FALKORDB_CONTAINER="falkordb-bench"
LOGS_PID=""

# Cleanup function to ensure container and logs are stopped
cleanup() {
    echo ""
    echo "Cleaning up..."
    if [ -n "$LOGS_PID" ]; then
        kill $LOGS_PID 2>/dev/null || true
    fi
    docker rm -f "$FALKORDB_CONTAINER" 2>/dev/null || true
}

# Register cleanup on script exit (normal or interrupted)
trap cleanup EXIT INT TERM

# Navigate to project root 
cd ../..
CSV_DIR="$(pwd)/gitlab_test_data_large"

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

# # Step 1: Generate CSV files
# echo "Generating CSV files..."
# RUST_BACKTRACE=full cargo run --release --bin falkor_test --features="falkor-test" -- generate

# Step 2: Start FalkorDB with CSV directory mounted to FalkorDB's import directory
echo ""
echo "Starting FalkorDB with CSV directory mounted to /var/lib/FalkorDB/import..."
docker rm -f "$FALKORDB_CONTAINER" 2>/dev/null || true

# Configure Docker with generous resources for massive datasets
# - Memory: No hard limit (use all available system RAM)
# - Swap: Unlimited
# - Shared Memory: 8GB (increased for large graph transactions)
# - CPUs: Unlimited (uses all available)
# - File Descriptors: 262144 (increased for many open files)
# - OOM Kill: Disabled (prevent Docker from killing container on memory pressure)
docker run -d --name "$FALKORDB_CONTAINER" --rm \
  -p 6379:6379 \
  -v "$CSV_DIR:/var/lib/FalkorDB/import:ro" \
  --memory="0" \
  --memory-swap="-1" \
  --shm-size="8g" \
  --cpus="0" \
  --oom-kill-disable \
  --ulimit nofile=262144:262144 \
  -e REDIS_ARGS="--maxmemory 0 --maxmemory-policy noeviction --save \"\" --timeout 0" \
  falkordb/falkordb

echo "Waiting for FalkorDB to be ready..."
sleep 3

# Stream container logs in background
echo "Streaming FalkorDB logs..."
docker logs -f "$FALKORDB_CONTAINER" 2>&1 | sed 's/^/[FalkorDB] /' &
LOGS_PID=$!

# Give it a moment to start
sleep 2

# Step 3: Load data and run tests
echo ""
echo "Loading data into FalkorDB and running tests..."
RUST_BACKTRACE=full cargo run --release --bin falkor_test --features="falkor-test" -- load

# Cleanup handled by trap