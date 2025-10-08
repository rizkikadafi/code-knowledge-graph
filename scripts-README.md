# HTTP Server Deployed - Startup Scripts

Three startup scripts are available for different operational modes:

## Scripts

### 1. `start-with-siphon.sh` - Both Mode (Indexer + Webserver)
Runs both the indexer and webserver together (default mode).

**Features:**
- ✅ Siphon listener (NATS integration)
- ✅ Namespace graph indexer (builds graphs from Delta Lake)
- ✅ Webserver with all API endpoints
- ✅ MCP endpoint at `/mcp`

**Usage:**
```bash
./start-with-siphon.sh
```

**Endpoints:**
- REST API: `http://0.0.0.0:8088/api/v1/*`
- MCP: `http://0.0.0.0:8088/mcp`

---

### 2. `start-webserver.sh` - Webserver Mode Only
Runs only the webserver for serving queries (no indexing).

**Features:**
- ✅ Webserver with all API endpoints
- ✅ MCP endpoint at `/mcp`
- ❌ No siphon listener
- ❌ No namespace indexer

**Usage:**
```bash
./start-webserver.sh
```

**Use case:** When you have a separate indexer process running and only need to serve queries.

**Endpoints:**
- REST API: `http://0.0.0.0:8088/api/v1/*`
- MCP: `http://0.0.0.0:8088/mcp`

---

### 3. `start-indexer.sh` - Indexer Mode Only
Runs only the indexer (siphon + namespace indexer) without the webserver.

**Features:**
- ✅ Siphon listener (NATS integration)
- ✅ Namespace graph indexer (builds graphs from Delta Lake)
- ❌ No webserver (only `/api/v1/tasks` endpoint for control)

**Usage:**
```bash
./start-indexer.sh
```

**Use case:** When you want to run the indexer separately from the query server (e.g., on different machines or for scaling).

**Endpoints:**
- Tasks API: `http://0.0.0.0:8088/api/v1/tasks` (for triggering indexing tasks)

---

## Architecture

```
┌─────────────────────────────────────────────────┐
│  start-with-siphon.sh (--mode both)             │
│                                                  │
│  ┌─────────────────┐    ┌──────────────────┐   │
│  │   Indexer       │    │   Webserver      │   │
│  │  - Siphon       │    │  - API endpoints │   │
│  │  - Namespace    │    │  - MCP endpoint  │   │
│  │    Indexer      │    │                  │   │
│  └─────────────────┘    └──────────────────┘   │
└─────────────────────────────────────────────────┘

┌─────────────────────────────────────────────────┐
│  start-webserver.sh (--mode webserver)          │
│                                                  │
│             ┌──────────────────┐                │
│             │   Webserver      │                │
│             │  - API endpoints │                │
│             │  - MCP endpoint  │                │
│             └──────────────────┘                │
└─────────────────────────────────────────────────┘

┌─────────────────────────────────────────────────┐
│  start-indexer.sh (--mode indexer)              │
│                                                  │
│  ┌─────────────────┐                            │
│  │   Indexer       │                            │
│  │  - Siphon       │                            │
│  │  - Namespace    │                            │
│  │    Indexer      │                            │
│  └─────────────────┘                            │
└─────────────────────────────────────────────────┘
```

## Environment Variables

All scripts support the following environment variables:

| Variable | Description | Default |
|----------|-------------|---------|
| `DELTA_LAKE_ROOT` | Root directory for Delta Lake tables | `$HOME/.gkg/delta` |
| `NAMESPACE_INDEXER_INTERVAL_SECS` | Interval between indexer cycles | `60` |
| `NAMESPACE_GRAPH_MCP_ENABLED` | Enable MCP endpoint | `true` |
| `SIPHON_LISTENER_ENABLED` | Enable siphon listener | `true` (indexer modes) |
| `SIPHON_NATS_URL` | NATS server URL | `nats://127.0.0.1:4222` |
| `SIPHON_STREAM_NAME` | NATS stream name | `gkg_siphon_stream` |
| `RUST_LOG` | Logging level | `info,http_server_deployed=debug` |

## Requirements

- GitLab Development Kit (GDK) at `/Users/angelo.rivera/gitlab/knowledge-graph-workspace/gdk`
- NATS server running (for indexer modes)
- Delta Lake storage configured

## MCP Integration

The MCP endpoint provides namespace graph query tools via the Model Context Protocol:

**Available Tools:**
- `get_graph_schema` - Introspect the graph schema
- `find_nodes` - Find nodes by label and filters
- `traverse_relationships` - Traverse relationships between nodes
- `explore_neighborhood` - Explore node neighborhoods
- `find_paths` - Find paths between nodes
- `aggregate_nodes` - Aggregate data across nodes

**MCP Clients:** Any MCP-compatible client can connect to `http://0.0.0.0:8088/mcp`
