# Server-Side Migration Plan

## Executive Summary

This document outlines a comprehensive, minimal-change strategy to enable GitLab Knowledge Graph MCP tools and HTTP endpoints to work in **server mode** (using `project_id` + `branch` with Gitaly file access) while maintaining **100% backward compatibility** with local/desktop mode.

### Current State (✅ Completed)

The foundational infrastructure has been implemented in `http-server-deployed`:

1. **`project_resolver.rs`** - Types for project location resolution
   - `ProjectLocator` - Unified struct holding project metadata and access method (local vs Gitaly)
   - `ProjectResolverParams` - Flexible parameter handling for both modes

2. **`file_provider.rs`** - File access abstraction
   - `RepositoryFileProvider` trait for async file operations
   - `LocalFileProvider` - Tokio filesystem implementation
   - `GitalyFileProvider` - Gitaly RPC implementation
   - `create_file_provider()` - Factory function

3. **`querying/path.rs`** - Enhanced resolver
   - `resolve_project_locator()` - Returns complete `ProjectLocator` with Gitaly connection info
   - Integrates with existing JetStream/database path resolution

---

## Architecture Decision: Server-Side WorkspaceManager Adapter

### Problem Analysis

**WorkspaceManager** (crates/workspace-manager) is currently designed for desktop/local mode:
- Assumes local filesystem access
- Uses Gitalisk for repository discovery
- Stores state in local manifest files
- Provides `ProjectInfo` with local paths and `CoreGitaliskRepository`

**Key Challenge**: MCP tools and desktop endpoints all depend on `WorkspaceManager` to:
- Resolve `project_absolute_path` → `ProjectInfo`
- Get database paths
- Access repository metadata
- List projects

**Goal**: Enable these same tools to work in server mode with `project_id` + `branch` → Gitaly access.

### Recommended Solution: Trait-Based Adapter Pattern

Create a **trait abstraction** that both `WorkspaceManager` and a new `ServerProjectResolver` can implement, allowing tools to be mode-agnostic.

#### Implementation Strategy

```rust
// New file: crates/http-server-deployed/src/project_resolution_trait.rs

use anyhow::Result;
use std::path::PathBuf;
use std::sync::Arc;

/// Unified interface for resolving project information in both local and server modes
#[async_trait::async_trait]
pub trait ProjectResolver: Send + Sync {
    /// Resolve project location and metadata from input parameters
    async fn resolve_project(
        &self,
        params: &ProjectResolverParams,
    ) -> Result<ResolvedProject>;

    /// Get database path for a project
    async fn get_database_path(
        &self,
        params: &ProjectResolverParams,
    ) -> Result<PathBuf>;

    /// Create a file provider for accessing repository files
    async fn create_file_provider(
        &self,
        params: &ProjectResolverParams,
    ) -> Result<Box<dyn RepositoryFileProvider>>;
}

/// Unified project information (works for both modes)
pub struct ResolvedProject {
    pub project_id: u64,
    pub branch: String,
    pub database_path: PathBuf,
    pub locator: ProjectLocator,
}
```

#### Two Implementations

**1. LocalProjectResolver (wraps WorkspaceManager)**

```rust
// New file: crates/http-server-deployed/src/local_project_resolver.rs

pub struct LocalProjectResolver {
    workspace_manager: Arc<WorkspaceManager>,
}

#[async_trait::async_trait]
impl ProjectResolver for LocalProjectResolver {
    async fn resolve_project(
        &self,
        params: &ProjectResolverParams,
    ) -> Result<ResolvedProject> {
        let project_path = params.project_absolute_path
            .as_ref()
            .ok_or_else(|| anyhow!("project_absolute_path required in local mode"))?;

        let project_info = self.workspace_manager
            .get_project_for_path(project_path.to_str().unwrap())
            .ok_or_else(|| anyhow!("Project not found"))?;

        Ok(ResolvedProject {
            project_id: 0, // Not relevant in local mode
            branch: params.branch.clone().unwrap_or_else(|| "main".to_string()),
            database_path: project_info.database_path,
            locator: ProjectLocator::local(
                0,
                params.branch.clone().unwrap_or_else(|| "main".to_string()),
                project_info.database_path,
                project_path.clone(),
            ),
        })
    }

    async fn get_database_path(
        &self,
        params: &ProjectResolverParams,
    ) -> Result<PathBuf> {
        let resolved = self.resolve_project(params).await?;
        Ok(resolved.database_path)
    }

    async fn create_file_provider(
        &self,
        params: &ProjectResolverParams,
    ) -> Result<Box<dyn RepositoryFileProvider>> {
        let resolved = self.resolve_project(params).await?;
        create_file_provider(&resolved.locator).await
    }
}
```

**2. ServerProjectResolver (uses AppState + GitLab client)**

```rust
// New file: crates/http-server-deployed/src/server_project_resolver.rs

pub struct ServerProjectResolver {
    app_state: Arc<AppState>,
    gitlab_client: Option<Arc<GitLabClient>>,
}

#[async_trait::async_trait]
impl ProjectResolver for ServerProjectResolver {
    async fn resolve_project(
        &self,
        params: &ProjectResolverParams,
    ) -> Result<ResolvedProject> {
        let locator = resolve_project_locator(
            &self.app_state,
            self.gitlab_client.as_ref().map(|c| c.as_ref()),
            params,
        ).await.map_err(|e| anyhow!(e))?;

        Ok(ResolvedProject {
            project_id: locator.project_id,
            branch: locator.branch.clone(),
            database_path: locator.database_path.clone(),
            locator,
        })
    }

    async fn get_database_path(
        &self,
        params: &ProjectResolverParams,
    ) -> Result<PathBuf> {
        let resolved = self.resolve_project(params).await?;
        Ok(resolved.database_path)
    }

    async fn create_file_provider(
        &self,
        params: &ProjectResolverParams,
    ) -> Result<Box<dyn RepositoryFileProvider>> {
        let resolved = self.resolve_project(params).await?;
        create_file_provider(&resolved.locator).await
    }
}
```

---

## Migration Steps

### Phase 1: Shared Utilities (🎯 Start Here)

#### 1.1 Update `file_reader_utils.rs` to Accept File Provider

**File**: `crates/mcp/src/tools/file_reader_utils.rs`

**Current**: Reads from local filesystem directly
```rust
pub async fn read_file_chunks(
    chunks: Vec<(String, usize, usize)>,
) -> io::Result<Vec<io::Result<String>>>
```

**New**: Accept optional file provider
```rust
pub async fn read_file_chunks_with_provider(
    provider: &dyn RepositoryFileProvider,
    chunks: Vec<(String, usize, usize)>,
) -> Result<Vec<Result<String>>>

// Keep old signature for backward compatibility
pub async fn read_file_chunks(
    chunks: Vec<(String, usize, usize)>,
) -> io::Result<Vec<io::Result<String>>> {
    let provider = LocalFileProvider::new(PathBuf::from("/"));
    read_file_chunks_with_provider(&provider, chunks)
        .await
        .map_err(|e| io::Error::other(e.to_string()))
        .map(|results| {
            results.into_iter()
                .map(|r| r.map_err(|e| io::Error::other(e.to_string())))
                .collect()
        })
}
```

**Impact**: All existing tools continue to work; new tools can pass a provider.

#### 1.2 Create `mcp/src/tools/utils/project_resolution.rs`

**Purpose**: Shared helper for MCP tools to resolve project context

```rust
use http_server_deployed::project_resolver::{ProjectLocator, ProjectResolverParams};
use http_server_deployed::file_provider::{RepositoryFileProvider, create_file_provider};
use workspace_manager::WorkspaceManager;
use anyhow::Result;
use std::sync::Arc;

/// Helper for MCP tools to resolve project parameters
pub struct ProjectResolutionHelper {
    workspace_manager: Option<Arc<WorkspaceManager>>,
    // Future: server_resolver: Option<Arc<dyn ProjectResolver>>,
}

impl ProjectResolutionHelper {
    pub fn new_local(workspace_manager: Arc<WorkspaceManager>) -> Self {
        Self {
            workspace_manager: Some(workspace_manager),
        }
    }

    /// Resolve project parameters from JSON input
    pub fn extract_params(
        &self,
        json_params: &JsonObject,
    ) -> Result<ProjectResolverParams> {
        let project_id = json_params.get("project_id")
            .and_then(|v| v.as_str())
            .map(|s| s.to_string());

        let branch = json_params.get("branch")
            .and_then(|v| v.as_str())
            .map(|s| s.to_string());

        let project_absolute_path = json_params.get("project_absolute_path")
            .and_then(|v| v.as_str())
            .map(PathBuf::from);

        Ok(ProjectResolverParams {
            project_id,
            branch,
            project_absolute_path,
            workspace_path: None,
        })
    }

    /// Get database path (local mode only for now)
    pub fn get_database_path(
        &self,
        params: &ProjectResolverParams,
    ) -> Result<PathBuf> {
        let workspace_manager = self.workspace_manager.as_ref()
            .ok_or_else(|| anyhow!("WorkspaceManager required for local mode"))?;

        let project_path = params.project_absolute_path.as_ref()
            .ok_or_else(|| anyhow!("project_absolute_path required"))?;

        let project_info = workspace_manager
            .get_project_for_path(project_path.to_str().unwrap())
            .ok_or_else(|| anyhow!("Project not found"))?;

        Ok(project_info.database_path)
    }
}
```

**Impact**: Provides a stepping stone for tools to adopt new resolution logic incrementally.

---

### Phase 2: MCP Tool Updates (Per-Tool Changes)

Each tool needs **three minimal changes**:

1. **Schema**: Add optional `project_id` and `branch` fields (keep `project_absolute_path` required for now)
2. **Resolution**: Use `ProjectResolutionHelper` instead of direct `get_database_path`
3. **File Reading**: Pass file provider to `read_file_chunks_with_provider` where applicable

#### Example: `repo_map` Tool

**File**: `crates/mcp/src/tools/repo_map/tool.rs`

##### Change 1: Update Schema (line 41)

```rust
fn build_input_schema(&self) -> serde_json::Value {
    json!({
        "type": "object",
        "properties": {
            "project_absolute_path": {
                "type": "string",
                "description": "Absolute path to the project root directory."
            },
            // NEW: Optional server-mode parameters
            "project_id": {
                "type": "string",
                "description": "GitLab project ID (numeric or 'namespace/project'). Use with 'branch' for server mode."
            },
            "branch": {
                "type": "string",
                "description": "Git branch name (required when using project_id)."
            },
            // ... rest of schema unchanged
        },
        "required": ["project_absolute_path", "relative_paths"], // Keep for backward compat
        "additionalProperties": false
    })
}
```

##### Change 2: Add Resolution Helper (line 77-86)

```rust
async fn call(&self, params: JsonObject) -> Result<CallToolResult, rmcp::ErrorData> {
    // NEW: Use helper to resolve project
    let resolution_helper = ProjectResolutionHelper::new_local(
        Arc::clone(&self.workspace_manager)
    );
    let resolver_params = resolution_helper.extract_params(&params)
        .map_err(|e| rmcp::ErrorData::new(ErrorCode::INVALID_REQUEST, e.to_string(), None))?;

    let database_path = resolution_helper.get_database_path(&resolver_params)
        .map_err(|e| rmcp::ErrorData::new(ErrorCode::INVALID_REQUEST, e.to_string(), None))?;

    // OLD CODE (keep for now, but use resolved database_path):
    // let database_path = get_database_path(&self.workspace_manager, &input.project_absolute_path)?;
    let project_root = resolver_params.project_absolute_path.as_ref()
        .ok_or_else(|| rmcp::ErrorData::new(ErrorCode::INVALID_REQUEST, "project_absolute_path required".to_string(), None))?
        .canonicalize()
        .map_err(|e| rmcp::ErrorData::new(ErrorCode::INVALID_REQUEST, e.to_string(), None))?;

    // ... rest of logic unchanged
}
```

##### Change 3: Use File Provider (line 152-172)

```rust
// OLD: Direct filesystem read
// let file_contents = read_file_chunks(chunks).await ...

// NEW: Create file provider and use it
let file_provider = if resolver_params.is_server_mode() {
    // Server mode not yet implemented in repo_map; requires ServerProjectResolver
    return Err(rmcp::ErrorData::new(
        ErrorCode::INVALID_REQUEST,
        "Server mode not yet supported for repo_map".to_string(),
        None,
    ));
} else {
    // Local mode: use local root
    Box::new(LocalFileProvider::new(project_root.clone()))
        as Box<dyn RepositoryFileProvider>
};

let file_contents: Vec<Result<String>> = if chunks.is_empty() {
    Vec::new()
} else {
    match timeout(Duration::from_secs(10), read_file_chunks_with_provider(&*file_provider, chunks)).await {
        Ok(Ok(results)) => results,
        Ok(Err(e)) => { /* ... */ }
        Err(_) => { /* ... */ }
    }
};
```

**Impact**: Tool now accepts server-mode parameters but gracefully errors if used; can be enabled later.

---

#### Tools Requiring Updates

| Tool | File | File Reading? | Priority |
|------|------|---------------|----------|
| **repo_map** | `tools/repo_map/tool.rs` | ✅ Yes (`read_file_chunks`) | 🔴 High |
| **import_usage** | `tools/import_usage/input.rs` + `service.rs` | ✅ Yes | 🔴 High |
| **search_codebase_definitions** | `tools/search_codebase_definitions.rs` | ✅ Yes | 🟡 Medium |
| **get_references** | `tools/get_references/service.rs` | ✅ Yes | 🟡 Medium |
| **read_definitions** | `tools/read_definitions/service.rs` | ✅ Yes | 🟡 Medium |
| **get_definition** | `tools/get_definition/service.rs` | ✅ Yes | 🟡 Medium |
| **analyze_code_files** | `tools/analyze_code_files.rs` | ✅ Yes | 🟢 Low |
| **index_project** | `tools/index_project.rs` | ❌ No (triggers indexer) | 🟢 Low (separate plan) |

---

### Phase 3: Desktop HTTP Endpoints

**Files**: `crates/http-server-desktop/src/endpoints/graph_*.rs`

Each endpoint needs similar changes:

#### Change 1: Add Optional Query Parameters

```rust
// Example: graph_initial.rs:24

#[derive(Debug, Deserialize)]
pub struct GraphInitialQueryRequest {
    pub file_path: String,
    pub line: usize,
    // NEW: Optional server-mode parameters
    #[serde(default)]
    pub project_id: Option<String>,
    #[serde(default)]
    pub branch: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct GraphInitialPathParams {
    pub workspace_folder_path: String,
    pub project_path: String,
}
```

#### Change 2: Use ProjectResolver

```rust
pub async fn graph_initial_handler(
    State(state): State<AppState>,
    Path(path_params): Path<GraphInitialPathParams>,
    Query(query_params): Query<GraphInitialQueryRequest>,
) -> impl IntoResponse {
    // NEW: Build resolver params
    let resolver_params = ProjectResolverParams {
        project_id: query_params.project_id.clone(),
        branch: query_params.branch.clone(),
        project_absolute_path: Some(PathBuf::from(&path_params.project_path)),
        workspace_path: Some(PathBuf::from(&path_params.workspace_folder_path)),
    };

    // NEW: Resolve project
    let local_resolver = LocalProjectResolver {
        workspace_manager: Arc::clone(&state.workspace_manager),
    };

    let resolved_project = local_resolver.resolve_project(&resolver_params)
        .await
        .map_err(|e| /* convert to StatusResponse */)?;

    // Use resolved_project.database_path for queries
    // Use resolved_project.locator for file provider if needed

    // ... rest of logic unchanged
}
```

**Impact**: Endpoints accept server-mode parameters but still work with existing clients.

---

### Phase 4: Enable Full Server Mode

Once all tools and endpoints are updated to use `ProjectResolver` trait:

#### 4.1 Wire ServerProjectResolver into MCP Tools

Modify MCP tool constructors to optionally accept a `ProjectResolver`:

```rust
pub struct RepoMapTool {
    pub query_service: Arc<dyn QueryingService>,
    pub project_resolver: Arc<dyn ProjectResolver>, // Changed from workspace_manager
}

impl RepoMapTool {
    pub fn new(
        query_service: Arc<dyn QueryingService>,
        project_resolver: Arc<dyn ProjectResolver>,
    ) -> Self {
        Self {
            query_service,
            project_resolver,
        }
    }

    // Convenience constructor for local mode
    pub fn new_local(
        query_service: Arc<dyn QueryingService>,
        workspace_manager: Arc<WorkspaceManager>,
    ) -> Self {
        Self::new(
            query_service,
            Arc::new(LocalProjectResolver { workspace_manager }),
        )
    }
}
```

#### 4.2 Remove "Server mode not supported" Errors

Replace the placeholder errors with actual server resolution:

```rust
let file_provider = self.project_resolver
    .create_file_provider(&resolver_params)
    .await
    .map_err(|e| rmcp::ErrorData::new(ErrorCode::INTERNAL_ERROR, e.to_string(), None))?;
```

#### 4.3 Update Tests

Add new test fixtures that use `ServerProjectResolver` with mock AppState.

---

## Timeline Estimates

| Phase | Effort | Dependencies |
|-------|--------|--------------|
| **Phase 1**: Shared utilities | 1-2 days | ✅ Foundation already done |
| **Phase 2**: MCP tools (7 tools) | 3-5 days | Phase 1 |
| **Phase 3**: Desktop endpoints (4 handlers) | 2-3 days | Phase 1 |
| **Phase 4**: Enable server mode | 2-3 days | Phases 2 & 3 |
| **Testing & Integration** | 2-3 days | All phases |
| **Total** | ~2 weeks | |

---

## Testing Strategy

### Unit Tests

- **File Provider**: Test both Local and Gitaly providers with fixtures
- **Resolvers**: Mock WorkspaceManager and AppState to test resolution paths
- **Tools**: Extend existing tests to cover both modes

### Integration Tests

1. **Local Mode**: Use existing test suite (should pass without changes)
2. **Server Mode**: Create new test harness:
   - Mock JetStream (CodeIndexKv) with test project states
   - Mock Gitaly responses with fixture files
   - Test full flow: project_id + branch → resolved paths → file reads

### Backward Compatibility Tests

- Run **all existing tests** without modification
- Ensure no tool breaks when `project_id`/`branch` are omitted

---

## Deployment Strategy

### Stage 1: Local Mode Only (Immediate)

- Deploy Phase 1-3 changes
- All tools work as before
- New parameters are **accepted but ignored** (graceful degradation)

### Stage 2: Server Mode Beta (Controlled Rollout)

- Deploy Phase 4 with feature flag: `ENABLE_SERVER_MODE=true`
- Test with internal projects first
- Monitor Gitaly performance

### Stage 3: Full Server Mode (General Availability)

- Remove feature flags
- Update documentation
- Deprecate `project_absolute_path` in favor of `project_id` (schema still accepts both)

---

## Rollback Plan

At any point, the system can rollback to local-only mode because:
- `project_absolute_path` remains supported
- `WorkspaceManager` is never removed
- Server-mode parameters are optional

---

## Alternative Approaches Considered

### ❌ Option A: Duplicate Tools for Each Mode

**Pros**: Clear separation
**Cons**: Code duplication, harder to maintain

### ❌ Option B: Rewrite WorkspaceManager to Support Both Modes

**Pros**: Single implementation
**Cons**: Heavy refactoring, breaks existing usage patterns, mixes concerns

### ✅ Option C: Trait Adapter Pattern (Chosen)

**Pros**:
- Minimal per-tool changes
- Clear separation of concerns
- Full backward compatibility
- Testable in isolation

**Cons**:
- Adds abstraction layer
- Requires Phase 4 to fully enable server mode

---

## Open Questions

1. **Directory Listing**: `RepositoryFileProvider::list_directory` is not yet implemented for Gitaly. Is this needed for any tools?
   - **Answer**: Only `repo_map` uses it for `collect_paths_ignore`. For server mode, we can fetch directory structure from index metadata instead.

2. **Performance**: Should we cache file reads from Gitaly?
   - **Answer**: Start without caching; add LRU cache in Phase 4 if needed.

3. **Branch Resolution**: Should we support "default branch" lookup if `branch` is omitted?
   - **Answer**: Yes, fetch from GitLab API or use `main` as fallback.

---

## Success Criteria

✅ **Backward Compatibility**: All existing tests pass without modification
✅ **Server Mode**: New integration tests pass with project_id + branch
✅ **Performance**: Gitaly file reads complete in <500ms p95
✅ **Documentation**: Updated schemas and examples for both modes
✅ **Zero Downtime**: Can deploy incrementally without breaking clients

---

## Next Steps

1. **Review this plan** with team
2. **Approve architecture** (trait-based adapter)
3. **Start Phase 1**: Implement shared utilities
4. **Iterate on one tool** (repo_map) as proof-of-concept
5. **Roll out to remaining tools** once pattern is validated

---

## Appendix: Key Files Reference

### Foundation (Already Implemented)

- `crates/http-server-deployed/src/project_resolver.rs` - Types
- `crates/http-server-deployed/src/file_provider.rs` - File access abstraction
- `crates/http-server-deployed/src/querying/path.rs` - Resolution logic

### To Be Created

- `crates/http-server-deployed/src/project_resolution_trait.rs` - Trait definition
- `crates/http-server-deployed/src/local_project_resolver.rs` - WorkspaceManager adapter
- `crates/http-server-deployed/src/server_project_resolver.rs` - Server resolver
- `crates/mcp/src/tools/utils/project_resolution.rs` - MCP helper utilities

### To Be Modified

- `crates/mcp/src/tools/file_reader_utils.rs` - Accept file provider
- `crates/mcp/src/tools/repo_map/tool.rs` - Example tool migration
- `crates/mcp/src/tools/import_usage/*` - Similar updates
- `crates/http-server-desktop/src/endpoints/graph_*.rs` - Accept server params

---

**Document Version**: 1.0
**Last Updated**: 2025-01-09
**Author**: Claude Code
**Status**: 📋 Proposal / Ready for Review
