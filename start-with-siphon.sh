#!/bin/bash

# Start Knowledge Graph HTTP Server with Siphon integration
# This script sets up the required environment variables and starts the server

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
export SIPHON_LISTENER_ENABLED="true"
export SIPHON_NATS_URL="nats://127.0.0.1:4222"
export SIPHON_STREAM_NAME="gkg_siphon_stream"
export SIPHON_SUBJECTS="projects,namespaces,project_repositories,routes,shards,events,push_event_payloads,users,issues,merge_requests,merge_requests_closing_issues,issue_links,notes,members,issue_assignees,merge_request_assignees,epics,epic_issues,related_epic_links"
export DELTA_LAKE_ROOT="${DELTA_LAKE_ROOT:-$HOME/.gkg/delta}"
export GKG_PARQUET_OUTPUT_DIR="${GKG_PARQUET_OUTPUT_DIR:-$HOME/.gkg/parquet}"

echo "Starting Knowledge Graph HTTP Server with Siphon integration..."
echo "GITLAB_BASE_URL: $GITLAB_BASE_URL"
echo "SIPHON_NATS_URL: $SIPHON_NATS_URL"
echo "SIPHON_STREAM_NAME: $SIPHON_STREAM_NAME"
echo ""

cargo run --bin http-server-deployed
