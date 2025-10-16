#!/bin/bash

set -e

# check if branch is falkordb-spike
if [ "$(git branch --show-current)" != "falkordb-spike" ]; then
    echo "Error: You are not on the falkordb-spike branch"
    exit 1
fi

# cargo run --release --bin gitlab_estimation --features="gitlab-estimation" -- comprehensive

docker run --rm -p 6379:6379 falkordb/falkordb