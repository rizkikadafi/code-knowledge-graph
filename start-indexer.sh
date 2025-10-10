#!/bin/bash

# Start Knowledge Graph HTTP Server in indexer mode
# This script runs only the indexer (siphon + namespace indexer) without the webserver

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
export SIPHON_SUBJECTS="projects,namespaces,project_repositories,routes,shards,events,push_event_payloads,users,issues,merge_requests,merge_request_reviewers,merge_requests_closing_issues,issue_links,notes,members,issue_assignees,merge_request_assignees,epics,epic_issues,related_epic_links,p_ci_pipelines,p_ci_stages,p_ci_builds,p_ci_pipeline_variables,p_ci_runner_machine_builds,ci_running_builds,ci_runners,ci_runner_machines,ci_runner_projects,ci_runner_namespaces,ci_pipeline_metadata,vulnerabilities,vulnerability_occurrences,vulnerability_scanners,vulnerability_identifiers,vulnerability_feedback,vulnerability_merge_request_links,vulnerability_issue_links"
export DELTA_LAKE_ROOT="${DELTA_LAKE_ROOT:-$HOME/.gkg/delta}"
export NAMESPACE_INDEXER_ENABLED="true"
export NAMESPACE_INDEXER_INTERVAL_SECS="${NAMESPACE_INDEXER_INTERVAL_SECS:-60}"

echo "Starting Knowledge Graph HTTP Server (indexer mode)..."
echo "GITLAB_BASE_URL: $GITLAB_BASE_URL"
echo "SIPHON_NATS_URL: $SIPHON_NATS_URL"
echo "SIPHON_STREAM_NAME: $SIPHON_STREAM_NAME"
echo "NAMESPACE_INDEXER_INTERVAL: ${NAMESPACE_INDEXER_INTERVAL_SECS}s"
echo ""

cargo run --release --bin http-server-deployed -- --mode indexer
