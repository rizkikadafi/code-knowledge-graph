---
title: Overview
description: Introduction to GitLab Knowledge Graph - a system for creating structured, queryable representations of code repositories
---

# GitLab Knowledge Graph

The GitLab Knowledge Graph is a system to create a structured, queryable representation of code repositories. It captures entities like files, directories, classes, functions, and their relationships (imports, calls, inheritance, etc.), enabling advanced code understanding and AI features.

## What is it?

GitLab Knowledge Graph processes your code repositories and extracts meaningful information about:

- **Code Structure**: Files, directories, classes, functions, and modules
- **Relationships**: Imports, function calls, inheritance hierarchies, and dependencies  
- **Git Information**: Commits, branches, and repository metadata
- **Cross-references**: How different parts of your codebase connect and depend on each other

This structured information is stored in a graph database that can be queried and analyzed to power AI features and enhance developer productivity.

## Key Features

### Multi-Language Support
- **Rust**: Full support for modules, structs, traits, implementations
- **TypeScript/JavaScript**: Classes, functions, imports, exports
- **Python**: Modules, classes, functions, decorators
- **Ruby**: Classes, modules, methods, mixins
- **And more**: Extensible parser framework supports additional languages

### Workspace Management
- **Project Discovery**: Automatically finds Git repositories in workspace folders
- **Status Tracking**: Monitors indexing progress for each project
- **Incremental Updates**: Re-indexes only changed files for efficiency
- **Data Persistence**: Maintains state across restarts

### Query Interface
- **Graph Database**: Powered by Kuzu for high-performance graph queries
- **HTTP API**: RESTful endpoints for programmatic access
- **Real-time Events**: WebSocket-based progress updates
- **MCP Integration**: Model Context Protocol support for AI tools

### CLI and Server Modes
- **Command Line**: Simple `gkg index` for one-time indexing
- **Server Mode**: Long-running service with web interface and API
- **File Watching**: Automatic re-indexing when files change
- **Background Processing**: Queue-based job system for concurrent operations

## Use Cases

- **Code Navigation**: Find all references, dependencies, and relationships
- **Impact Analysis**: Understand how changes affect other parts of the codebase
- **Architecture Visualization**: Generate graphs of system structure and dependencies
- **AI-Powered Features**: Enable context-aware code suggestions and analysis
- **Documentation Generation**: Extract API documentation from code structure
- **Refactoring Support**: Identify safe refactoring opportunities

## Project Status

> **Note**: This project is not production ready and is still under active development.

Follow progress in the [Knowledge Graph First Iteration epic](https://gitlab.com/groups/gitlab-org/-/epics/17514).

## Architecture

The GitLab Knowledge Graph consists of several components:

- **Parser Core**: Language-agnostic parsing using tree-sitter
- **Indexer**: Processes repositories and extracts structured data
- **Database**: Kuzu graph database for storage and querying
- **Workspace Manager**: Tracks projects and their indexing status
- **HTTP Server**: Web API and frontend interface
- **Event Bus**: Real-time progress and status updates

## Next Steps

Ready to get started? Check out the [Installation](/getting-started/installation) guide to set up GitLab Knowledge Graph on your system. 