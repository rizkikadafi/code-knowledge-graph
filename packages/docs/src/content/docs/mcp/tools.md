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

### search_codebase

Search for specific terms accross the indexed content and get contextual results.

Input:

- `project_absolute_path` (string): The absolute path to an indexed project.
- `search_terms` (string[]): One or more terms to search accross the code base.
- `limit` (int, optional) (default: 50): The maximum amount of results to include in the response.

Output: An array containing the code entries matching any of the search terms.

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

### get_definition

Navigates directly to the definition of a function or method call on a specific line. This tool is useful for:

- Quickly understanding what a specific function or method does without manual searching.
- Verifying the implementation details of a symbol encountered in the code.
- Efficiently exploring the codebase by jumping from usage to definition.

Input:

- `file_path` (string): Absolute or project-relative path to the file containing the symbol usage.
- `line` (string): The exact line of code containing the symbol (whitespace must be preserved).
- `symbol_name` (string): The name of the callable symbol (method/function) to resolve.

Output: An object containing:

- `definitions` (array): A list of definitions found for the symbol. Each entry can be one of two types:
  - **Definition**: For symbols defined within the workspace.
  - **ImportedSymbol**: For symbols imported from external dependencies.
- Both types include the following fields:
  - `type` (string): The type of the definition ("Definition" or "ImportedSymbol").
  - `name` (string): The name of the symbol.
  - `fqn` (string): The fully qualified name of the symbol.
  - `primary_file_path` (string): The project-relative file path where the symbol is defined or imported.
  - `absolute_file_path` (string): The absolute file path.
  - `start_line` (integer): The starting line number of the definition.
  - `end_line` (integer): The ending line number of the definition.
  - `code` (string): A snippet of the code for the definition.
  - `isAmbiguos` (boolean): A flag indicating if the found reference is ambiguous.
- `system_message` (string, optional): A message provided if multiple lines or symbol occurrences were found, which may affect the results.
