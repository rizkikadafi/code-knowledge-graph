---
title: Tools
description: Documentation for the gkg MCP tools.
sidebar:
  order: 2
---

### analyze_code_files

List the imports and definitions for a one or multiple code files.

Input:

- `project_absolute_path` (string): The absolute path to an indexed project.
- `files` (string[]): One or more file absolute path to search accross the code base.

Output: An array of file entries containing all their definitions and imports.

### search_codebase_definitions

Efficiently searches the codebase for functions, classes, methods, constants, interfaces that contain one or more search terms. Returns the definition information for definitions matching the search terms. Supports exact matches, partial matches, and case-sensitive/insensitive search modes. Use this tool for code exploration, refactoring, debugging, and understanding code structure.

Input:

- `project` (string): Absolute filesystem path to the project root directory where code definitions should be searched.
- `search_terms` (string[]): List of definition names to search for. Can be names of functions, classes, constants, etc.
- `page` (integer, optional) (default: 1): Page number starting from 1. If the response's next_page field is greater than 1, more results are available at that page. You can use this to retrieve more results if more context is needed.

Output: An object containing:

- `definitions` (array): Array of matching code definitions, each containing:
  - `name` (string): The name of the definition
  - `fqn` (string): Fully qualified name of the definition
  - `definition_type` (string): Type of definition (e.g., "Function", "Class", "Method", "Constant")
  - `location` (string): File path and line range where the definition is located (format: "file:LstartLine-endLine")
  - `context` (string, optional): Code snippet showing the definition signature and a few lines of context
- `next_page` (integer, optional): Next page number if more results are available, null if this is the last page
- `system_message` (string): Informational message about the search results and suggested next steps

### index_project

Creates new or rebuilds the Knowledge Graph index for a project to reflect recent changes.

Input:

- `project_absolute_path` (string): The absolute path to the current project directory to index synchronously.

Output: An object containing:

- `status` (string): "ok" when indexing completes successfully
- `stats` (object): Project indexing statistics including total files processed and project path

### get_symbol_references

Finds all locations where a symbol is referenced throughout the codebase to assess change impact. This tool is helpful for:

- Planning to modify, rename, or delete a function, class, variable, or other symbol
- Need to understand the blast radius of a potential change before implementing it
- Investigating which parts of the codebase depend on a specific symbol
- Performing impact analysis for refactoring or deprecation decisions
- Tracing usage patterns to understand how a symbol is being used across the project

Input:

- `absolute_file_path` (string): The absolute path to the file containing the symbol
- `symbol_name` (string): The name of the symbol to find references for
- `depth` (integer, optional) (default: 1, maximum: 3): Maximum depth to traverse for finding references
- `limit` (integer, optional) (default: 50, maximum: 100): The maximum number of results to return

Output: An object containing:

- `references` (array): Array of symbol references, each containing:
  - `name` (string): The name of the symbol
  - `location` (string): File path and line number where the symbol is defined (format: "file:line")
  - `fqn` (string): Fully qualified name of the symbol
  - `referenced_by` (array): Array of references that call this symbol, each containing:
    - `name` (string): Name of the calling symbol
    - `location` (string): File path and line number where the call occurs
    - `fqn` (string): Fully qualified name of the calling symbol
    - `referenced_by` (array): Recursive references (up to the specified depth)
