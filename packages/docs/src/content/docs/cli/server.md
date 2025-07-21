---
title: gkg server
description: Start the GitLab Knowledge Graph HTTP server with web interface and API
---

# gkg server

Start the GitLab Knowledge Graph HTTP server, providing a web interface, HTTP API, and optional file watching for automatic re-indexing.

## Synopsis

```bash
gkg server [OPTIONS]
```

## Description

The `gkg server` command starts a long-running HTTP server that provides:

- **Web Interface**: Browser-based UI for exploring the knowledge graph
- **HTTP API**: RESTful endpoints for programmatic access
- **Real-time Events**: WebSocket-based progress updates
- **File Watching**: Automatic re-indexing when files change (optional)
- **Background Jobs**: Queue-based processing for concurrent operations
- **MCP Integration**: Model Context Protocol support for AI tools

The server is designed for ongoing development workflows where you want continuous access to the knowledge graph and automatic updates as your code changes.

## Options

### `--register-mcp <FILE>`

Register the server with MCP (Model Context Protocol) configuration.

- **Type**: File path
- **Default**: None
- **Example**: `~/.gitlab/duo/mcp.json`

This option automatically registers the GitLab Knowledge Graph server with your MCP configuration file, enabling AI tools to discover and use the knowledge graph API.

**Example:**
```bash
gkg server --register-mcp ~/.gitlab/duo/mcp.json
```

### `--enable-reindexing`

Enable automatic file watching and re-indexing.

- **Type**: Flag
- **Default**: `false`

When enabled, the server monitors registered workspaces for file changes and automatically queues re-indexing jobs. This keeps the knowledge graph up-to-date as you develop.

**Example:**
```bash
gkg server --enable-reindexing
```

## Server Behavior

### Single Instance

Only one instance of `gkg server` can run at a time. If you try to start a second instance, you'll get an error:

```bash
Error: gkg server is already running on port 3000
```

### Port Assignment

The server automatically selects an available port, typically starting from port 3000. The selected port is displayed when the server starts:

```bash
INFO HTTP server listening on 127.0.0.1:3000
```

### Data Persistence

The server uses the same data directory as `gkg index`:
- **Linux**: `~/.local/share/gkg/`
- **macOS**: `~/Library/Application Support/gkg/`
- **Windows**: `%APPDATA%\gkg\`

## Web Interface

Once started, you can access the web interface at `http://localhost:PORT` where PORT is the port shown in the startup message.

The web interface provides:

### Workspace Management
- View all registered workspaces
- See indexing status for each project
- Trigger manual re-indexing
- Monitor progress in real-time

### Graph Visualization
- Interactive graph view of code entities
- Search and filter functionality
- Navigate relationships between code elements
- Explore dependencies and call graphs

### Project Browser
- Browse indexed projects and files
- View code structure and metadata
- Search for specific entities or patterns

## HTTP API Endpoints

The server exposes several RESTful API endpoints:

### `/api/info`
Get server information and status.

### `/api/workspace/list`
List all registered workspaces and their projects.

### `/api/workspace/index`
Trigger indexing of a new workspace.

### `/api/workspace/delete`
Remove a workspace and its data.

### `/api/graph/initial`
Get initial graph data for visualization.

### `/api/graph/neighbors`
Get neighboring nodes for graph exploration.

### `/api/graph/search`
Search for entities in the knowledge graph.

### `/api/events`
WebSocket endpoint for real-time progress updates.

For detailed API documentation, see [HTTP Server API](/api/http-server).

## File Watching

When `--enable-reindexing` is enabled, the server monitors:

- **File changes**: Modifications to source code files
- **New files**: Addition of new source files
- **Deleted files**: Removal of source files
- **Git changes**: New commits, branch switches

The file watcher uses efficient platform-specific mechanisms and respects `.gitignore` patterns to avoid unnecessary processing.

## Examples

### Basic Server

Start the server with minimal features:
```bash
gkg server
```

### Development Server

Start with auto-reindexing for active development:
```bash
gkg server --enable-reindexing
```

### MCP Integration

Register with MCP and enable file watching:
```bash
gkg server --register-mcp ~/.gitlab/duo/mcp.json --enable-reindexing
```

### CI/CD or Analysis

Start server for programmatic access (no file watching):
```bash
gkg server
# Use the API endpoints for analysis
```

## Startup Output

When the server starts successfully, you'll see:

```bash
INFO HTTP server listening on 127.0.0.1:3000
```

With MCP registration:
```bash
INFO Registering with MCP configuration: /home/user/.gitlab/duo/mcp.json
INFO HTTP server listening on 127.0.0.1:3000
INFO MCP registration completed
```

With file watching enabled:
```bash
INFO File watcher started for workspace monitoring
INFO HTTP server listening on 127.0.0.1:3000
```

## Graceful Shutdown

The server handles shutdown signals gracefully:

- **Ctrl+C**: Initiates shutdown process
- **SIGTERM**: Terminates background jobs and saves state
- **SIGINT**: Same as Ctrl+C

During shutdown:
```bash
^C
INFO Shutting down server...
INFO Background jobs stopped
INFO HTTP server shut down gracefully
```

## Common Workflows

### Active Development

For ongoing development with automatic updates:
```bash
# Start with file watching
gkg server --enable-reindexing

# Open browser to http://localhost:3000
# Edit code files - they'll be automatically re-indexed
```

### API Integration

For tools that need programmatic access:
```bash
# Start server
gkg server

# Use curl or other HTTP clients
curl http://localhost:3000/api/workspace/list
```

### AI Tool Integration

For AI tools using MCP:
```bash
# Register and start server
gkg server --register-mcp ~/.gitlab/duo/mcp.json

# AI tools can now discover and use the knowledge graph
```

## Performance Considerations

### Memory Usage
- Grows with workspace size and number of indexed projects
- File watching adds minimal overhead
- Consider available RAM for large workspaces

### CPU Usage
- Background re-indexing uses available CPU cores
- File watching is event-driven with minimal CPU impact
- Web interface uses client-side rendering to reduce server load

### Disk I/O
- Database updates happen incrementally
- File watching minimizes unnecessary disk reads
- Parquet exports are generated on-demand

## Troubleshooting

### Port Already in Use

If you see:
```bash
Error: Address already in use (os error 48)
```

**Solutions:**
- Check if another `gkg server` instance is running
- Kill any existing instances: `pkill gkg`
- Wait a moment for the port to be released

### Permission Errors

For file watching issues:
```bash
Error: Permission denied watching directory
```

**Solutions:**
- Ensure read permissions for all workspace directories
- Check that the workspace paths are accessible
- Run with appropriate user permissions

### High Memory Usage

If the server uses too much memory:

**Solutions:**
- Reduce the number of indexed workspaces
- Restart the server periodically for long-running instances
- Use `gkg index` for one-time analysis instead

### File Watching Not Working

If automatic re-indexing doesn't trigger:

**Solutions:**
- Verify `--enable-reindexing` is set
- Check that files are within registered workspaces
- Ensure the workspace is properly indexed initially
- Look for file permission issues

## Configuration

The server stores runtime configuration in:
- **Lock file**: `~/.gkg/gkg.lock` (prevents multiple instances)
- **Server info**: `~/.gkg/server.json` (port and status information)
- **Workspace state**: In the main data directory

## Exit Codes

- **0**: Successful shutdown
- **1**: Startup error or configuration issue
- **2**: Signal-based shutdown (Ctrl+C, SIGTERM)

## See Also

- [`gkg index`](/cli/index) - One-time indexing for analysis
- [HTTP Server API](/api/http-server) - Detailed API documentation  
- [Workspace Management](/api/workspace-management) - Understanding workspace concepts
- [Quick Start Guide](/getting-started/quick-start) - Getting started with server mode 