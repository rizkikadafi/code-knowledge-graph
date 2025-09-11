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

Efficiently searches the codebase for functions, classes, methods, constants, interfaces that contain one or more search terms. Start your search with an overview of the signatures, then drill down into the full implementation bodies if needed. Returns the definition signatures with optional full implementation bodies. Supports exact matches, partial matches, and case-sensitive/insensitive search modes. Use this tool for code exploration, refactoring, debugging, and understanding code structure.

Input:

- `project_absolute_path` (string): Absolute filesystem path to the project root directory where code definitions should be searched. Must be a valid directory path.
- `search_terms` (string[]): List of code identifiers to search for definitions. Can include function names, class names, variable names, method names, constants, etc.
- `include_full_body` (boolean, optional) (default: false): Whether to include the complete implementation/body of found definitions. If true, returns full function bodies, class implementations, etc. If false, returns only signatures/declarations. Takes precedence over max_definition_lines.
- `max_definition_lines` (number, optional) (default: 3): Number of lines from the beginning of each definition to include. Use 3-5 for signature overview, 10-20 for implementation details. Ignored when include_full_body is true.
- `limit` (int, optional) (default: 10): The maximum amount of results to include in the response.

Output: An array containing the code entries matching any of the search terms.

### index_project

Creates new or rebuilds the Knowledge Graph index for a project to reflect recent changes.

Input:

- `project_absolute_path` (string): The absolute path to the current project directory to index synchronously.

Output: An object containing:

- `status` (string): "ok" when indexing completes successfully
- `stats` (object): Project indexing statistics including total files processed and project path

### get_references

Locate every reference to a given code definition—function, class, etc. across the entire codebase. Given a definition name and its file location, this tool identifies all call sites of a function, class, etc. Ideal for impact analysis, dependency mapping, and ensuring safe, confident refactoring. Use in tandem with search_codebase_definitions: first find the definition, then discover where it's used.

Input:

- `definition_name` (string): The exact identifier name to search for (e.g., 'myFunction', 'MyClass'). Must match the symbol name exactly as it appears in code, without namespace prefixes or file extensions.
- `absolute_file_path` (string): Absolute filesystem path to the file where the definition is declared.
- `surrounding_lines` (integer, optional) (default: 2, min: 0, max: 10): Number of lines to include before and after each call site to show surrounding code context.
- `offset` (integer, optional) (default: 0, min: 0): Number of results to skip from the beginning, useful for pagination through large result sets.
- `limit` (integer, optional) (default: 50, min: 1, max: 100): Maximum number of reference results to return in this request.

Output: An object containing:

- `references` (array): Array of symbol references, each containing:
  - `reference_type` (string): The type of reference (e.g., "CALLS").
  - `location` (string): File path and line number where the reference occurs.
  - `context` (string): The lines of code surrounding the reference.
  - `info` (object):
    - `referenced_by` (string): Name of the symbol that contains the reference.
    - `referenced_by_location` (string): File path and line number of the referencing symbol.
    - `referenced_by_type` (string): The type of the referencing symbol (e.g., "Method", "Constructor").
    - `referenced_by_fqn` (string): Fully qualified name of the referencing symbol.
- `summary` (object):
    - `total_found` (integer): The total number of references found.
    - `total_returned` (integer): The number of references returned in this response.
    - `has_more` (boolean): Whether there are more references available (useful for pagination).
