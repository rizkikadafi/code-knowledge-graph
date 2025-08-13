---
title: Debug
description: Debugging the gkg server and integrating with your IDE.
sidebar:
  order: 3
---

### CLI debugging

VS Code `.vscode/launch.json` configuration already contains settings to debug `gkg index` command.

1. Adjust path to the workspace you want to index while debugging in `.vscode/launch.json`.
2. Put the breakpoints if needed.
3. Open **Run and Debug** window (`Shift+CMD+D`) and select **Debug gkg index**.

Indexing of the specified project will start with a debugger attached.

### Server debugging

You can also debug any MCP or HTTP calls done from external clients e.g. [IDE Integration](/getting-started/ide-integration).
For that:

1. Make sure no gkg servers are already running.
2. Put the breakpoints if needed.
3. Open **Run and Debug** window (`Shift+CMD+D`) and select **Debug server**.
4. Trigger breakpoints by sending http requests or by starting you IDE with gkg integration.

Note: `gkg` should be on PATH for IDE's Language Server to connect to it.

The above works because `gkg` ensures only a single instance exists in a system. By starting gkg server in debug mode you
are making sure that all clients will connect to your instance with the debugger attached.
