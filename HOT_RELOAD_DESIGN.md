# Hot-Reload Design for Namespace Graph Database

## Overview

This document describes the hot-reload mechanism that allows the webserver to pick up new database files without downtime when the indexer completes building a new graph.

## Problem Statement

As documented in `KUZU_DATABASE_FILE_BEHAVIOR.md`, Kuzu databases cannot be safely swapped while connections are open because:
1. File handles remain pointing to old inode
2. Catalog (schema) is cached in memory
3. Buffer pool has cached pages from old database
4. No automatic file watching or reload mechanism

## Solution: NATS-Based Hot-Reload with Versioned Files

### Architecture

```
┌─────────────────────────────────────────────────────────────────┐
│                        NATS Message Broker                       │
│                    (gkg.namespace_graph.reload)                  │
└─────────────────┬───────────────────────────┬────────────────────┘
                  │                           │
                  │ publish                   │ subscribe
                  │                           │
        ┌─────────▼─────────┐       ┌────────▼──────────┐
        │     Indexer        │       │    Webserver      │
        │                    │       │                   │
        │ 1. Build graph     │       │ 1. Receive event  │
        │ 2. Save as         │       │ 2. Drain requests │
        │    namespace_      │       │ 3. Drop old DB    │
        │    graph_v123.kz   │       │ 4. Next query     │
        │ 3. Publish event   │       │    uses new file  │
        │ 4. Cleanup old     │       │                   │
        │    versions        │       │                   │
        └────────────────────┘       └───────────────────┘
```

### Key Components

#### 1. Versioned Database Files

**Pattern**: `{base_name}_v{timestamp}.{extension}`

**Example**:
- Base path: `/data/namespace_graph.kz`
- Versioned files:
  - `/data/namespace_graph_v1704067200.kz` (oldest)
  - `/data/namespace_graph_v1704153600.kz` (middle)
  - `/data/namespace_graph_v1704240000.kz` (newest)

**Benefits**:
- No file overwrite while connections are open
- Atomic creation of new database
- Automatic cleanup of old versions (keep last 2)
- Easy rollback if needed

#### 2. ReloadService (`crates/http-server-deployed/src/namespace_graph/reload.rs`)

**Responsibilities**:
- Subscribe to NATS reload events (webserver mode)
- Publish reload events (indexer mode)
- Track in-flight requests
- Coordinate graceful draining
- Drop old database instances

**Key Features**:
- **Request Tracking**: `RequestGuard` RAII pattern increments/decrements counter
- **Drain Timeout**: 30 seconds maximum wait for in-flight requests
- **Readiness Check**: `is_reloading()` returns false during reload

#### 3. Scheduler Updates (`crates/http-server-deployed/src/namespace_graph/scheduler.rs`)

**Changes**:
- Build database to versioned path
- Publish reload event via NATS after successful build
- Cleanup old versions (keep last 2)

#### 4. Database Path Resolution

**Helper Function**: `get_latest_database_path(base_path: &PathBuf) -> PathBuf`

**Logic**:
1. Scan directory for versioned files matching pattern
2. Parse version timestamps
3. Sort by version (newest first)
4. Return latest versioned path, or base path if none exist

**Usage**: MCP adapter calls this before every query to resolve the current database path

### Workflow

#### Indexer Cycle

```rust
// 1. Generate version
let version = chrono::Utc::now().timestamp();
let versioned_path = format!("namespace_graph_v{}.kz", version);

// 2. Build graph to versioned path
build_namespace_graph(delta_root, parquet_output, &versioned_path).await?;

// 3. Publish reload event
ReloadService::publish_reload_event(
    "nats://127.0.0.1:4222",
    &versioned_path,
    Some(format!("v{}", version))
).await?;

// 4. Cleanup old versions (keep last 2)
cleanup_old_versions(parent, base_name, extension, 2)?;
```

#### Webserver Reload

```rust
// 1. Receive reload event from NATS
ReloadEvent {
    database_path: "/data/namespace_graph_v1704240000.kz",
    timestamp: 1704240000,
    version: Some("v1704240000")
}

// 2. Wait for in-flight requests to complete (max 30s)
while in_flight > 0 && elapsed < 30s {
    sleep(100ms);
}

// 3. Drop all cached database instances
database.drop_database("/data/namespace_graph.kz");
database.drop_database("/data/namespace_graph_v*");

// 4. Next query resolves latest path and creates fresh instance
let latest_path = get_latest_database_path(&base_path);
database.get_or_create_database(&latest_path, config);
```

### Configuration

#### Environment Variables

| Variable | Description | Default | Used By |
|----------|-------------|---------|---------|
| `SIPHON_NATS_URL` | NATS server URL | `nats://127.0.0.1:4222` | Both |
| `NAMESPACE_INDEXER_ENABLED` | Enable indexer | `true` | Indexer |
| `NAMESPACE_INDEXER_INTERVAL_SECS` | Indexing interval | `60` | Indexer |
| `NAMESPACE_GRAPH_MCP_ENABLED` | Enable MCP endpoint | `true` | Webserver |

#### Startup Modes

**Indexer Mode** (`--mode indexer`):
- Runs siphon listener
- Runs namespace indexer scheduler
- Publishes reload events
- NO webserver endpoints (only `/api/v1/tasks`)
- NO reload subscriber

**Webserver Mode** (`--mode webserver`):
- Runs webserver with all endpoints
- Subscribes to reload events
- Drains and reloads on events
- NO indexer

**Both Mode** (`--mode both`, default):
- Runs both indexer and webserver
- NO reload mechanism (same process, no file swap needed)
- Uses proper Kuzu transactions

### Health Checks

#### `/health`
Always returns 200 OK if server is running.

```json
{
  "status": "ok",
  "service": "http-server-deployed"
}
```

#### `/health/ready`
Returns 503 SERVICE_UNAVAILABLE during reload, 200 OK otherwise.

**During reload**:
```json
{
  "status": "unavailable",
  "reason": "database_reloading",
  "ready": false
}
```

**Ready state**:
```json
{
  "status": "ready",
  "ready": true
}
```

### Deployment Patterns

#### Pattern 1: Separate Indexer + Webserver (Recommended for Production)

```bash
# Terminal 1: Start indexer
./start-indexer.sh

# Terminal 2: Start webserver
./start-webserver.sh
```

**Benefits**:
- Hot-reload enabled
- Can scale webserver independently
- Indexer doesn't impact query performance

**Flow**:
1. Indexer builds `namespace_graph_v1704240000.kz`
2. Indexer publishes reload event to NATS
3. Webserver receives event
4. Webserver drains in-flight requests (max 30s)
5. Webserver drops old database instances
6. Next query uses new versioned file

#### Pattern 2: Both Mode (Development)

```bash
./start-with-siphon.sh
```

**Benefits**:
- Simple single process
- No NATS coordination needed
- Proper Kuzu transactions (same Database instance)

**Limitations**:
- No hot-reload (both read and write in same process)
- Cannot scale independently

#### Pattern 3: Manual Reload (Testing)

```bash
# Build graph manually
cargo run --bin http-server-deployed -- --mode indexer

# In separate process
cargo run --bin http-server-deployed -- --mode webserver
```

### Safety Guarantees

1. **No File Handle Staleness**: Old database is dropped before file is accessed
2. **No Catalog Corruption**: Fresh Database instance loads new schema
3. **No Buffer Pool Corruption**: New Database has clean buffer pool
4. **Request Completion**: Drain ensures no queries interrupted mid-flight
5. **Atomic Versioning**: New file is completely built before being accessed

### Performance Characteristics

**Reload Time**: Typically < 100ms
- Drain time: 0-30s (depends on query duration)
- Drop operation: ~1ms
- Next query creates fresh DB: ~10-50ms

**Disk Space**: Temporary 2x usage
- Keep last 2 versions during transition
- Old version deleted after cleanup

**Query Impact**:
- Queries during drain: Complete normally
- New queries during reload: Blocked by readiness check (503 response)
- First query after reload: Slightly slower (fresh DB creation)

### Error Handling

#### NATS Connection Failure
- Indexer: Logs error, continues (reload not critical for indexing)
- Webserver: Retries connection every 5s

#### Drain Timeout
- Force reload after 30s
- Long-running queries may see errors
- Webserver logs warning with in-flight count

#### File Cleanup Failure
- Logs warning
- Continues operation
- Manual cleanup may be needed

### Monitoring

**Metrics to Track**:
- Reload event frequency
- Drain duration
- In-flight request count during reload
- Database file count
- Readiness check failures

**Log Messages**:
```
INFO  Starting database reload
INFO  Waiting for in-flight requests to complete (in_flight=3)
INFO  All in-flight requests drained
INFO  Dropping old database instances
INFO  Database reload complete - will use new versioned path
INFO  Deleting old versioned database (version=1704067200)
```

### Limitations

1. **Drain Timeout**: Long-running queries (>30s) may be interrupted
2. **Disk Space**: Requires 2x space during transition
3. **First Query Latency**: ~10-50ms slower after reload
4. **NATS Dependency**: Requires NATS for coordination

### Future Enhancements

1. **Configurable Drain Timeout**: Environment variable for timeout
2. **Progressive Rollout**: Blue/green deployment with gradual traffic shift
3. **Rollback Support**: Keep more versions and allow explicit rollback
4. **Metrics Export**: Prometheus metrics for reload events
5. **Admin API**: Manual trigger for reload (bypass NATS)

## Testing

### Manual Test

1. Start NATS server
2. Start webserver: `./start-webserver.sh`
3. Start indexer: `./start-indexer.sh`
4. Wait for indexer cycle (60s default)
5. Check logs for reload event
6. Verify new versioned file exists
7. Check readiness during reload

### Integration Test

```rust
#[tokio::test]
async fn test_hot_reload() {
    // Setup NATS, indexer, webserver
    // Trigger indexer cycle
    // Verify reload event published
    // Verify webserver drains and reloads
    // Verify queries use new database
    // Verify old version cleaned up
}
```

## References

- `KUZU_DATABASE_FILE_BEHAVIOR.md` - Detailed Kuzu file behavior analysis
- `crates/http-server-deployed/src/namespace_graph/reload.rs` - Reload service implementation
- `crates/http-server-deployed/src/namespace_graph/scheduler.rs` - Indexer scheduler with versioning
- `scripts-README.md` - Startup scripts documentation
