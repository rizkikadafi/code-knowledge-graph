---
title: gkg remove
description: Remove workspaces or projects from the Knowledge Graph
sidebar:
  order: 3
---

Remove a workspace folder or an individual project from the Knowledge Graph. This command deletes all indexed data associated with the specified workspace or project.

## Synopsis

```bash
# Remove an entire workspace
gkg remove --workspace <WORKSPACE_PATH>

# Remove a specific project from a workspace
gkg remove --project <PROJECT_PATH> --workspace-folder <WORKSPACE_FOLDER_PATH>
```

## Description

The `gkg remove` command allows you to selectively delete workspaces or projects from the Knowledge Graph. Unlike `gkg clean`, which removes all indexed data, `gkg remove` lets you target specific workspaces or projects.

This is useful when:

- A project is no longer needed in the Knowledge Graph
- You want to clean up old or deleted projects
- You need to free up disk space by removing unused data
- A workspace folder has been moved or renamed

> **Note:** If the `gkg server` is running, you must stop it with `gkg server stop` before running `gkg remove`.

## Options

### `--workspace <PATH>`

Remove an entire workspace folder and all its projects.

- **Type**: String (path)
- **Conflicts with**: `--project`

**Example:**

```bash
gkg remove --workspace /path/to/workspace
```

This removes the workspace and all projects contained within it from the Knowledge Graph.

### `--project <PATH>`

Remove a specific project from a workspace.

- **Type**: String (path)
- **Requires**: `--workspace-folder`

**Example:**

```bash
gkg remove --project /path/to/workspace/my-project --workspace-folder /path/to/workspace
```

### `--workspace-folder <PATH>`

Specifies the workspace folder that contains the project to remove.

- **Type**: String (path)
- **Required when**: Using `--project`

## Examples

### Remove an Entire Workspace

```bash
# Remove a workspace and all its projects
gkg remove --workspace ~/projects/my-workspace

# Output:
# Successfully removed workspace: /Users/me/projects/my-workspace (3 project(s))
```

### Remove a Single Project

```bash
# Remove just one project from a workspace
gkg remove --project ~/projects/my-workspace/old-service \
           --workspace-folder ~/projects/my-workspace

# Output:
# Successfully removed project: /Users/me/projects/my-workspace/old-service
```

## Web Interface

You can also remove workspaces and projects through the web interface:

1. Start the server with `gkg server start`
2. Navigate to `http://localhost:27495`
3. Hover over a workspace or project in the sidebar
4. Click the actions menu (three dots icon)
5. Select "Delete Workspace" or "Delete Project"

## Related Commands

- [`gkg clean`](/cli/clean) - Remove all indexed data
- [`gkg index`](/cli/index-cmd) - Index repositories in a workspace


