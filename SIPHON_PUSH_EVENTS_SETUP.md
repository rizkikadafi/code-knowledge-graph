# Siphon Branch Push Events - Setup and Testing Guide

This guide walks you through setting up and testing the branch push event integration with Siphon.

## Prerequisites

1. GDK running with PostgreSQL configured for logical replication (`wal_level = logical`)
2. NATS JetStream running (`gdk start nats`)
3. Siphon configured and running
4. Knowledge Graph HTTP server built

## Setup Steps

### 1. Grant Database Permissions

Connect to PostgreSQL and grant permissions for the new tables:

```bash
cd /Users/angelo.rivera/gitlab/knowledge-graph-workspace/gdk
psql -h postgresql -d gitlabhq_development << EOF
-- Grant SELECT on new tables
GRANT SELECT ON public.events TO siphon;
GRANT SELECT ON public.push_event_payloads TO siphon;

-- Add tables to publication
ALTER PUBLICATION siphon_publication_main_1 
  ADD TABLE public.events,
  ADD TABLE public.push_event_payloads;
EOF
```

### 2. Set Environment Variables

Set up the GitLab API token for the Knowledge Graph server:

```bash
# Get the internal API token
export GITLAB_INTERNAL_API_TOKEN=$(cat /Users/angelo.rivera/gitlab/knowledge-graph-workspace/gdk/.gitlab_shell_secret)

# Set GitLab base URL
export GITLAB_BASE_URL="http://127.0.0.1:3000"

# Verify
echo "GITLAB_INTERNAL_API_TOKEN: ${GITLAB_INTERNAL_API_TOKEN:0:10}..."
```

Add these to your shell profile or create a `.env` file.

### 3. Restart Siphon

The Siphon config has been updated to include `events` and `push_event_payloads` tables:

```bash
cd /Users/angelo.rivera/gitlab/knowledge-graph-workspace/siphon

# Stop if running
pkill -f siphon

# Start Siphon
GOCACHE=$(pwd)/.gocache/build ./bin/siphon -config config.yml
```

Look for log messages indicating subscription to the new subjects:
```
INFO subscribing to subject gkg_siphon_stream.events
INFO subscribing to subject gkg_siphon_stream.push_event_payloads
```

### 4. Build and Start Knowledge Graph Server

```bash
cd /Users/angelo.rivera/gitlab/knowledge-graph-workspace/knowledge-graph

# Build the server
cargo build --bin server --release

# Start with environment variables
export GITLAB_INTERNAL_API_TOKEN=$(cat /Users/angelo.rivera/gitlab/knowledge-graph-workspace/gdk/.gitlab_shell_secret)
export GITLAB_BASE_URL="http://127.0.0.1:3000"
export RUST_LOG=info,http_server_deployed=debug
export SIPHON_LISTENER_ENABLED=true

./target/release/server
```

Expected startup logs:
```
INFO Initialized GitLab client base_url=http://127.0.0.1:3000
INFO Initialized BranchPushProcessor
INFO listening for Siphon events subject=gkg_siphon_stream.events
INFO listening for Siphon events subject=gkg_siphon_stream.push_event_payloads
```

## Testing

### Test 1: Verify GitLab API Endpoint

Test the new internal API endpoint directly:

```bash
# Get a project ID from your GitLab instance
PROJECT_ID=1

# Get the internal token
INTERNAL_TOKEN=$(cat /Users/angelo.rivera/gitlab/knowledge-graph-workspace/gdk/.gitlab_shell_secret)

# Call the API
curl -H "Gitlab-Shell-Api-Request: $INTERNAL_TOKEN" \
  "http://127.0.0.1:3000/api/v4/internal/knowledge_graph/gitaly_connection_info?project_id=$PROJECT_ID" | jq
```

Expected response:
```json
{
  "GitalyConnectionInfo": {
    "Address": "unix:/Users/angelo.rivera/gitlab/knowledge-graph-workspace/gdk/gitaly.socket",
    "Token": null,
    "Storage": "default",
    "Path": "@hashed/6b/86/6b86b273ff34fce19d6b804eff5a3f5747ada4eaa22f1d49c01e52ddb7875b4b.git"
  }
}
```

### Test 2: Trigger a Push Event

Create a test push to trigger the full flow:

```bash
cd /Users/angelo.rivera/gitlab/knowledge-graph-workspace/gdk/gitlab

# Create a test branch
git checkout -b test-siphon-push-$(date +%s)

# Make a change
echo "# Test Siphon Push Event" > SIPHON_TEST.md
git add SIPHON_TEST.md
git commit -m "Test: Siphon push event integration"

# Push to trigger the event
git push origin HEAD
```

### Test 3: Monitor Logs

Watch for the following sequence in your logs:

**Siphon logs** (showing event replication):
```
INFO received Siphon event package subject=gkg_siphon_stream.events table=events operations:INSERT=1
INFO received Siphon event package subject=gkg_siphon_stream.push_event_payloads table=push_event_payloads operations:INSERT=1
```

**Knowledge Graph server logs** (showing processing):
```
DEBUG Cached push event event_id=12345
INFO Fetching Gitaly connection info from GitLab project_id=1 branch="test-siphon-push-..."
DEBUG Successfully fetched Gitaly connection info project_id=1
INFO Triggering knowledge graph re-index for branch push project_id=1 gitaly_address="unix:/path/to/gitaly.socket"
INFO Starting knowledge graph re-index project_id=1
INFO Successfully completed knowledge graph re-index project_id=1
```

### Test 4: Verify Database Query

Check that the events were recorded in PostgreSQL:

```bash
psql -h /Users/angelo.rivera/gitlab/knowledge-graph-workspace/gdk/postgresql -d gitlabhq_development << EOF
SELECT 
  e.id as event_id,
  e.project_id,
  e.author_id,
  e.action,
  p.ref as branch_name,
  p.ref_type,
  p.action as push_action,
  p.commit_count,
  e.created_at
FROM events e
JOIN push_event_payloads p ON e.id = p.event_id
WHERE e.action = 5  -- pushed action
  AND p.ref_type = 0  -- branch
ORDER BY e.created_at DESC
LIMIT 5;
EOF
```

## Troubleshooting

### Issue: "GITLAB_INTERNAL_API_TOKEN environment variable not set"

**Solution**: Set the token from `.gitlab_shell_secret`:
```bash
export GITLAB_INTERNAL_API_TOKEN=$(cat /Users/angelo.rivera/gitlab/knowledge-graph-workspace/gdk/.gitlab_shell_secret)
```

### Issue: "GitLab API returned error status 404"

**Possible causes**:
1. API endpoint not mounted - check `/Users/angelo.rivera/gitlab/knowledge-graph-workspace/gdk/gitlab/lib/api/api.rb`
2. GitLab server not running - verify with `gdk status rails-web`

**Solution**: Restart GitLab:
```bash
cd /Users/angelo.rivera/gitlab/knowledge-graph-workspace/gdk
gdk restart rails-web
```

### Issue: No events being received by Knowledge Graph server

**Check**:
1. NATS is running: `gdk status nats`
2. Siphon is running and publishing: Check Siphon logs for "received Siphon event package"
3. Subjects are configured: Verify `SIPHON_SUBJECTS` includes `events,push_event_payloads`

### Issue: "Project not found or not accessible"

**Possible causes**:
1. Project ID doesn't exist
2. Repository not initialized

**Solution**: Use a valid project with an initialized repository

### Issue: Linter errors in Ruby files

**Solution**: Run Rubocop to fix:
```bash
cd /Users/angelo.rivera/gitlab/knowledge-graph-workspace/gdk/gitlab
bundle exec rubocop -A ee/lib/api/internal/knowledge_graph.rb
bundle exec rubocop -A ee/lib/api/entities/gitaly_connection_info.rb
```

## Verification

After successful setup, you should see:

1. ✅ Siphon publishing events to NATS for `events` and `push_event_payloads`
2. ✅ Knowledge Graph server receiving and processing push events
3. ✅ Gitaly connection info fetched from GitLab API
4. ✅ Repository re-indexed automatically on push
5. ✅ Updated knowledge graph database in `~/.gkg/repos/{project_id}/`

## Next Steps

- Configure branch filtering (e.g., only index `main` branch pushes)
- Add debouncing for rapid consecutive pushes
- Implement incremental indexing based on `commit_from` → `commit_to` diff
- Add metrics/monitoring for push event processing
- Set up alerting for failed re-indexing attempts

## Architecture Diagram

```
Git Push → GitLab Rails
    ↓
PostgreSQL (events + push_event_payloads INSERT)
    ↓
Logical Replication
    ↓
Siphon → NATS JetStream
    ↓
Knowledge Graph Server (Rust)
    ├─ Detect branch push event
    ├─ Call GitLab Internal API (get Gitaly info)
    └─ Trigger fetch_and_index_full()
         ↓
    Gitaly → Clone repo at commit_sha
         ↓
    Index & store in KuzuDB
```



