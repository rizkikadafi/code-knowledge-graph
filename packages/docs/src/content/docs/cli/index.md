---
title: gkg index
description: Index repositories in a workspace to create a knowledge graph
---

# gkg index

Index repositories in a workspace to create a structured, queryable knowledge graph.

## Synopsis

```bash
gkg index [WORKSPACE_PATH] [OPTIONS]
```

## Description

The `gkg index` command discovers Git repositories in the specified workspace directory (or current directory if not specified), analyzes the code structure, and stores the results in a local graph database.

This command:
- Recursively scans for Git repositories
- Parses source code using language-specific analyzers  
- Extracts entities (files, classes, functions, etc.)
- Identifies relationships (imports, calls, inheritance, etc.)
- Stores everything in a Kuzu graph database

## Arguments

### `[WORKSPACE_PATH]`

Directory to scan for repositories.

- **Type**: Path
- **Default**: `.` (current directory)
- **Example**: `/path/to/workspace`

The workspace path should contain one or more Git repositories. GitLab Knowledge Graph will recursively discover all `.git` directories and treat each as a separate project.

## Options

### `--threads, -t <THREADS>`

Number of worker threads for parallel processing.

- **Type**: Integer
- **Default**: `0` (auto-detect based on CPU cores)
- **Range**: 0 to system CPU count

Using more threads can significantly speed up indexing for large workspaces, but may increase memory usage.

**Examples:**
```bash
gkg index --threads 4      # Use 4 threads
gkg index -t 8            # Use 8 threads  
gkg index --threads 0     # Auto-detect (default)
```

### `--verbose, -v`

Enable verbose logging to see detailed progress information.

- **Type**: Flag
- **Default**: `false`

Useful for debugging issues or understanding what the indexer is processing.

**Examples:**
```bash
gkg index --verbose       # Verbose output
gkg index -v             # Short form
```

### `--stats-output[=FILE]`

Output indexing statistics, optionally to a specific file.

- **Type**: Optional file path
- **Default**: None (no statistics output)
- **Format**: JSON

When specified without a file path, statistics are printed to stdout. When a file path is provided, statistics are saved to that file in JSON format.

**Examples:**
```bash
gkg index --stats-output                    # Print to stdout
gkg index --stats-output=stats.json        # Save to file
gkg index --stats-output=/tmp/stats.json   # Save to specific path
```

## Examples

### Basic Usage

Index the current directory:
```bash
gkg index
```

Index a specific workspace:
```bash
gkg index /path/to/my/workspace
```

### Performance Tuning

Use maximum available CPU cores:
```bash
gkg index --threads 0
```

Use a specific number of threads:
```bash
gkg index --threads 8 /path/to/large/workspace
```

### Debugging

Enable verbose output to see detailed progress:
```bash
gkg index --verbose
```

Combine verbose output with statistics:
```bash
gkg index --verbose --stats-output
```

### CI/CD Integration

Generate statistics for automated reporting:
```bash
gkg index --stats-output=build-stats.json
```

Process a workspace with specific threading for CI:
```bash
gkg index --threads 4 --stats-output=ci-stats.json /workspace
```

## Output

### Success Output

On successful completion, you'll see:
```bash
✅ Workspace indexing completed in 23.45 seconds
```

### Statistics Output

When `--stats-output` is used, you'll see detailed statistics:
```json
{
  "workspace_path": "/path/to/workspace",
  "projects_indexed": 5,
  "total_files": 2547,
  "total_entities": 12834,
  "total_relationships": 28765,
  "indexing_duration_seconds": 23.45,
  "projects": [
    {
      "name": "project-a",
      "path": "/path/to/workspace/project-a",
      "files": 523,
      "entities": 2456,
      "relationships": 5431
    }
  ]
}
```

### Verbose Output

With `--verbose`, you'll see detailed progress:
```bash
INFO Discovering workspace: /path/to/workspace
INFO Found 3 repositories with 1247 files in workspace
INFO Processing project: my-app (/path/to/workspace/my-app)
INFO Parsed 245 TypeScript files
INFO Extracted 1234 entities and 2567 relationships
INFO Processing project: my-lib (/path/to/workspace/my-lib)
✅ Workspace indexing completed in 12.34 seconds
```

## Exit Codes

- **0**: Success
- **1**: Error (invalid arguments, indexing failure, etc.)

## Common Issues

### No Repositories Found

If no repositories are discovered:
```bash
Error: No Git repositories found in workspace
```

**Solutions:**
- Ensure the path contains directories with `.git` folders
- Check that you have read permissions
- Verify you're pointing to the correct workspace path

### Permission Errors

If you encounter permission issues:
```bash
Error: Permission denied reading repository
```

**Solutions:**
- Check file and directory permissions
- Ensure you have read access to all repository files
- Run with appropriate user permissions

### Out of Memory

For very large workspaces:
```bash
Error: Out of memory during indexing
```

**Solutions:**
- Reduce the number of threads: `--threads 2`
- Index projects individually instead of the entire workspace
- Increase system memory or use a machine with more RAM

## Data Storage

Indexed data is stored in your system's data directory:

- **Linux**: `~/.local/share/gkg/workspace_folders/`
- **macOS**: `~/Library/Application Support/gkg/workspace_folders/`  
- **Windows**: `%APPDATA%\gkg\workspace_folders\`

Each workspace gets its own subdirectory containing:
- Kuzu graph database files
- Project metadata and status
- Parquet files for data export

## Performance Tips

1. **Use appropriate threading**: Start with `--threads 0` (auto-detect) and adjust based on performance
2. **SSD storage**: Store data on SSD for better database performance
3. **Exclude large files**: Ensure your repositories don't include large binary files that aren't needed
4. **Incremental updates**: Use `gkg server` mode for ongoing development to get incremental re-indexing

## See Also

- [`gkg server`](/cli/server) - Start the HTTP server for ongoing development
- [Quick Start Guide](/getting-started/quick-start) - Get started with basic usage
- [HTTP Server API](/api/http-server) - Programmatic access to indexed data 