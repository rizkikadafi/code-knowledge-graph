---
title: gkg clean
description: Remove all indexed data of the Knowledge Graph
sidebar:
  order: 4
---

Remove all indexed data of the Knowledge Graph.

## Synopsis

```bash
gkg clean
```

## Description

This command removes all indexed workspaces, projects, and their associated data from the Knowledge Graph. It is useful when you upgrade gkg or install a different version. Log files are still retained.

> **Note:** If you only want to remove specific workspaces or projects, use [`gkg remove`](/cli/remove) instead.

> **Note:** If the `gkg server` is running, you must stop it with `gkg server stop` before running `gkg clean`.

## Related Commands

- [`gkg remove`](/cli/remove) - Remove specific workspaces or projects
