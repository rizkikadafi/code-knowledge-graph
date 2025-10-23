#!/bin/bash

set -e

# check if branch is falkordb-spike
if [ "$(git branch --show-current)" != "falkordb-spike-2" ]; then
    echo "Error: You are not on the falkordb-spike-2 branch"
    exit 1
fi

FALKORDB_CONTAINER="falkordb-bench"

# Navigate to project root 
cd ../..
CSV_DIR="$(pwd)/gitlab_test_data_large"

# Step 1: Generate CSV files
echo "Generating CSV files..."
RUST_BACKTRACE=full cargo run --release --bin falkor_test --features="falkor-test" -- generate

# Step 2: Start FalkorDB with CSV directory mounted to FalkorDB's import directory
echo ""
echo "Starting FalkorDB with CSV directory mounted to /var/lib/FalkorDB/import..."
docker rm -f "$FALKORDB_CONTAINER" 2>/dev/null || true

docker run -d --name "$FALKORDB_CONTAINER" --rm \
  -p 6379:6379 \
  -v "$CSV_DIR:/var/lib/FalkorDB/import:ro" \
  falkordb/falkordb

echo "Waiting for FalkorDB to be ready..."
sleep 3

# Step 3: Load data and run tests
echo ""
echo "Loading data into FalkorDB and running tests..."
RUST_BACKTRACE=full cargo run --release --bin falkor_test --features="falkor-test" -- load

# remove container
docker rm -f "$FALKORDB_CONTAINER"