#!/bin/bash

# Start Knowledge Graph HTTP Server in webserver mode
# This script runs only the webserver (queries) without the indexer/siphon

set -e

GDK_ROOT="/Users/angelo.rivera/gitlab/knowledge-graph-workspace/gdk"
GITLAB_SECRET_FILE="$GDK_ROOT/gitlab/.gitlab_shell_secret"

if [ ! -f "$GITLAB_SECRET_FILE" ]; then
    echo "Error: GitLab shell secret not found at $GITLAB_SECRET_FILE"
    exit 1
fi

export GITLAB_SHELL_SECRET=$(cat "$GITLAB_SECRET_FILE")
export GITLAB_BASE_URL="http://127.0.0.1:3000"
export RUST_LOG="info,http_server_deployed=debug"
export DELTA_LAKE_ROOT="${DELTA_LAKE_ROOT:-$HOME/.gkg/delta}"
export NAMESPACE_GRAPH_MCP_ENABLED="true"
export NAMESPACE_GRAPH_CLICKHOUSE_URL="${NAMESPACE_GRAPH_CLICKHOUSE_URL:-http://localhost:8123}"
export NAMESPACE_GRAPH_CLICKHOUSE_DATABASE="${NAMESPACE_GRAPH_CLICKHOUSE_DATABASE:-namespace_graph}"

echo "Starting Knowledge Graph HTTP Server (webserver mode)..."
echo "GITLAB_BASE_URL: $GITLAB_BASE_URL"
echo "MCP endpoint: http://0.0.0.0:8088/mcp"
echo ""

cargo run --bin http-server-deployed -- --mode webserver
