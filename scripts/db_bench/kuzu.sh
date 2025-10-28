#!/bin/bash

# check if branch is gfql-spike
if [ "$(git branch --show-current)" != "main" ]; then
    echo "Error: You are not on the main branch"
    exit 1
fi

cargo run --release --bin gitlab_estimation --features="gitlab-estimation" -- comprehensive
