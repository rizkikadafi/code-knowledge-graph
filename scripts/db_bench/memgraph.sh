#!/bin/bash

set -e

MEMGRAPH_CONTAINER="memgraph-bench"

# Navigate to project root 
cd ../..
CSV_DIR="$(pwd)/gitlab_test_data_large"

# Step 1: Generate CSV files
echo "Generating CSV files..."
RUST_BACKTRACE=full cargo run --release --bin memgraph_test --features="memgraph-test" -- generate

# Step 2: Start Memgraph
# Note: Memgraph requires absolute paths in LOAD CSV, so we don't need to mount the directory
# The Rust code will handle the file paths directly
echo ""
echo "Starting Memgraph..."
docker rm -f "$MEMGRAPH_CONTAINER" 2>/dev/null || true

docker run -d --name "$MEMGRAPH_CONTAINER" \
  -p 7687:7687 \
  -p 7444:7444 \
  -v "$CSV_DIR:/data:ro" \
  memgraph/memgraph

echo "Waiting for Memgraph to be ready..."
sleep 5

# Step 3: Load data and run tests
echo ""
echo "Loading data into Memgraph and running tests..."
cargo run --release --bin memgraph_test --features="memgraph-test" -- load

# Step 4: Clean up
echo ""
echo "Cleaning up..."
docker rm -f "$MEMGRAPH_CONTAINER"

echo ""
echo "Memgraph benchmark completed successfully!"