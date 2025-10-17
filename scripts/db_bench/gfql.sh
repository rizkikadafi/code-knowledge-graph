#!/bin/bash

set -e  # Exit on any error

# check if branch is gfql-spike
if [ "$(git branch --show-current)" != "gfql-spike" ]; then
    echo "Error: You are not on the gfql-spike branch"
    exit 1
fi

if ! command -v mise &> /dev/null; then
    echo "Error: mise is not found in PATH."
    echo "Please install it globally with: curl https://mise.run | sh"
    exit 1
fi

echo "✓ mise found in PATH"

# Trust and install mise tools
echo "Setting up mise environment..."
mise trust
mise install

cargo run --release --bin gitlab_estimation --features gitlab-estimation -- generate

# Activate mise environment for this session
eval "$(mise activate bash)"

cd ../../packages/gfql-test

# Navigate to pipeline directory and install Python dependencies
echo "Installing Python dependencies..."
if [ ! -d ".venv" ]; then
    uv venv
else
    echo "✓ .venv already exists - skipping creation"
fi
source .venv/bin/activate
uv sync

# print current pwd
echo "Current pwd: $(pwd)"

# run the script
uv run python main.py ../../scripts/db_bench/gitlab_test_data ./gitlab_queries.json
