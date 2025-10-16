#!/bin/bash

set -e

# check if branch is falkordb-spike
if [ "$(git branch --show-current)" != "falkordb-spike" ]; then
    echo "Error: You are not on the falkordb-spike branch"
    exit 1
fi

FALKORDB_CONTAINER="falkordb-bench"

# remove old falkordb container and start new one
docker rm -f "$FALKORDB_CONTAINER"
docker run -d --name "$FALKORDB_CONTAINER" --rm -p 6379:6379 falkordb/falkordb

# Run data gen and falkor test
cargo run --release --bin falkor_test --features="falkor-test"

# remove container
docker rm -f "$FALKORDB_CONTAINER"