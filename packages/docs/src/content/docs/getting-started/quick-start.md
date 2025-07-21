---
title: Quick Start
description: Get up and running with GitLab Knowledge Graph in minutes
---

# Quick Start

This guide will help you get GitLab Knowledge Graph up and running on your first project in just a few minutes.

## Prerequisites

- GitLab Knowledge Graph [installed](/getting-started/installation)
- A Git repository or workspace folder to index

## Basic Indexing

The simplest way to start is by indexing a single repository or workspace folder.

### Index Current Directory

Navigate to your project directory and run:

```bash
gkg index
```

This will:
1. Discover all Git repositories in the current directory
2. Parse and analyze the code structure
3. Store the results in a local graph database
4. Display progress and completion statistics

### Index Specific Directory

You can also specify a path to index:

```bash
gkg index /path/to/your/workspace
```

### Example Output

```bash
$ gkg index my-project
✅ Workspace indexing completed in 12.34 seconds

Workspace Statistics:
- Projects indexed: 3
- Files processed: 1,247
- Code entities extracted: 5,832
- Relationships found: 12,156
```

## Server Mode

For more advanced usage, you can start GitLab Knowledge Graph in server mode, which provides:
- Web-based interface
- HTTP API for programmatic access
- Real-time file watching and re-indexing
- Background job processing

### Start the Server

```bash
gkg server
```

The server will start on `http://localhost:3000` by default. You'll see output like:

```bash
INFO HTTP server listening on 127.0.0.1:3000
```

### Access the Web Interface

Open your web browser and navigate to `http://localhost:3000` to access the GitLab Knowledge Graph web interface. From here you can:

- View indexed workspaces and projects
- Browse the knowledge graph visually
- Search for code entities and relationships
- Monitor indexing progress in real-time

### Enable Auto-Reindexing

To automatically re-index files when they change:

```bash
gkg server --enable-reindexing
```

This will watch for file changes and queue re-indexing jobs automatically.

## Advanced Options

### Parallel Processing

Control the number of worker threads for faster indexing:

```bash
gkg index --threads 8  # Use 8 threads
gkg index --threads 0  # Auto-detect based on CPU cores
```

### Verbose Output

Get detailed logging during indexing:

```bash
gkg index --verbose
```

### Statistics Output

Save indexing statistics to a file:

```bash
gkg index --stats-output=stats.json
```

## Common Workflows

### Development Workflow

1. **One-time indexing** for exploration:
   ```bash
   gkg index my-project
   ```

2. **Server mode** for ongoing development:
   ```bash
   gkg server --enable-reindexing
   ```

3. **Access via browser** at `http://localhost:3000`

### CI/CD Integration

For automated analysis in CI/CD pipelines:

```bash
# Index and generate statistics
gkg index --stats-output=knowledge-graph-stats.json

# Use the statistics for reporting or analysis
cat knowledge-graph-stats.json
```

### Large Workspace

For workspaces with many repositories:

```bash
# Use more threads for faster processing
gkg index --threads 16 /path/to/large/workspace

# Or use server mode with background processing
gkg server --enable-reindexing
```

## Data Storage

GitLab Knowledge Graph stores data in your system's data directory:

- **Linux**: `~/.local/share/gkg/`
- **macOS**: `~/Library/Application Support/gkg/`
- **Windows**: `%APPDATA%\gkg\`

The data includes:
- **Graph database**: Kuzu database files containing the knowledge graph
- **Project metadata**: Indexing status and workspace information
- **Parquet files**: Structured data exports for analysis

## Understanding Output

### Project Status

Each project in your workspace can have one of these statuses:

- **Pending**: Not yet indexed
- **Indexing**: Currently being processed
- **Indexed**: Successfully processed
- **Reindexing**: Being updated after changes
- **Error**: Failed to process (check logs for details)

### Statistics

The indexing statistics include:

- **Projects**: Number of Git repositories found and processed
- **Files**: Total number of source code files analyzed
- **Entities**: Code elements like classes, functions, variables
- **Relationships**: Connections between entities (imports, calls, etc.)

## Next Steps

Now that you have GitLab Knowledge Graph running:

- **Explore the CLI**: Learn about all available [CLI commands](/cli/index)
- **Use the API**: Integrate with the [HTTP Server API](/api/http-server)
- **Understand workspaces**: Read about [Workspace Management](/api/workspace-management)

## Troubleshooting

### No repositories found
- Ensure you're in a directory containing Git repositories
- Check that `.git` directories are present in subdirectories

### Indexing fails
- Run with `--verbose` to see detailed error messages
- Check that you have read permissions for all files
- Ensure Git LFS is installed if working with large files

### Server won't start
- Check if another instance is already running
- Verify the port isn't in use by another application
- Try restarting with a different port (if supported)

### Permission errors
- Ensure the data directory is writable
- Check file permissions in your workspace
- Run with appropriate user permissions 