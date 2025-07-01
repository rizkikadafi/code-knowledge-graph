### Problem to Solve

The current indexing logic, primarily located in `crates/indexer/src/indexer.rs` within the `RepositoryIndexer` struct, is monolithic. It encapsulates multiple distinct responsibilities, including:

1.  Discovering files in a repository.
2.  Managing a multi-threaded worker pool for parallel file parsing.
3.  Analyzing the parsed results to build a graph structure (`GraphData`).
4.  Writing the graph structure to persistent storage (Parquet files).
5.  Initializing a Kuzu database and loading the Parquet data into it.

This design leads to several challenges:

-   **Low Cohesion and High Coupling:** A single, large struct is responsible for too many concerns. This makes the code difficult to reason about, as changes to one phase (e.g., database loading) can have unintended consequences on another (e.g., parsing).
-   **Poor Testability:** It is difficult to unit-test a specific phase of the indexing process in isolation. For example, testing the analysis logic requires setting up the entire file processing pipeline, which is inefficient and brittle.
-   **Imperative Orchestration:** The `IndexingExecutor` in `crates/indexer/src/execution/executor.rs` orchestrates the indexing process by calling methods on `RepositoryIndexer` in a hardcoded, imperative sequence. This makes the pipeline rigid and hard to modify or extend.
-   **Maintenance Overhead:** As new indexing features or analysis steps are added, the complexity of `RepositoryIndexer` will continue to grow, making it a bottleneck for future development and increasing the risk of introducing bugs.

### Proposed Solution

To address these issues, we propose refactoring the indexing process into a declarative pipeline composed of smaller, single-responsibility executors. This involves creating a new `pipeline` module within the `indexer` crate to house the new, decoupled components.

The core of the solution is to break down the `RepositoryIndexer`'s logic into a series of specialized "Phase Executors," each handling one logical step of the process. A higher-level `ProjectIndexingPipeline` will then orchestrate these executors in a clear, declarative sequence.

---

#### 1. Specialized Phase Executors

Each executor will be responsible for a single phase of the indexing process.

```rust
// Proposed new module: `crates/indexer/src/pipeline/mod.rs`

/// --- Phase 1: Parsing Executor ---
/// Responsibility: Manages parallel file parsing.
pub struct ParsingExecutor { /* ... dependencies ... */ }
impl ParsingExecutor {
    pub fn execute<F: FileSource>(
        &self,
        file_source: F,
        config: &IndexingConfig
    ) -> Result<Vec<FileProcessingResult>, anyhow::Error> {
        // Encapsulates the multi-threaded logic from `RepositoryIndexer::index_files`.
    }
}

/// --- Phase 2: Analysis Executor ---
/// Responsibility: Analyzes parsed data to build a graph.
pub struct AnalysisExecutor { /* ... dependencies ... */ }
impl AnalysisExecutor {
    pub fn execute(
        &self,
        parse_results: &[FileProcessingResult]
    ) -> Result<GraphData, anyhow::Error> {
        // Encapsulates the logic from `AnalysisService`.
    }
}

/// --- Phase 3: Writing Executor ---
/// Responsibility: Writes graph data to persistent storage (e.g., Parquet).
pub struct WritingExecutor { /* ... dependencies ... */ }
impl WritingExecutor {
    pub fn execute(
        &self,
        graph_data: &GraphData,
        output_dir: &str
    ) -> Result<WriterResult, anyhow::Error> {
        // Encapsulates the logic from `WriterService`.
    }
}

/// --- Phase 4: Loading Executor ---
/// Responsibility: Loads the written data into the database.
pub struct LoadingExecutor { /* ... dependencies ... */ }
impl LoadingExecutor {
    pub fn execute(
        &self,
        parquet_dir: &str,
        db_path: &str
    ) -> Result<(), anyhow::Error> {
        // Encapsulates the database schema and import logic.
    }
}
```

---

#### 2. Declarative Pipeline Orchestrator

A new `ProjectIndexingPipeline` will orchestrate these specialized executors, making the process declarative and easy to follow.

```rust
// In `crates/indexer/src/pipeline/mod.rs`

/// Orchestrates the entire indexing process by chaining the phase executors.
pub struct ProjectIndexingPipeline {
    parsing: Arc<ParsingExecutor>,
    analysis: Arc<AnalysisExecutor>,
    writing: Arc<WritingExecutor>,
    loading: Arc<LoadingExecutor>,
    // Other shared dependencies like the EventBus can be held here.
}

impl ProjectIndexingPipeline {
    pub fn new(/* dependencies */) -> Self { /* ... */ }

    /// Executes the full indexing pipeline for a single project.
    pub fn run(
        &self,
        project_info: &ProjectInfo,
        config: &IndexingConfig
    ) -> Result<(), anyhow::Error> {
        // The process is now a clear, declarative sequence of steps.
        // Each step's output is the input for the next.

        // 1. PARSE
        let file_source = GitaliskFileSource::new(project_info.repository.clone());
        let parse_results = self.parsing.execute(file_source, config)?;

        // 2. ANALYZE
        let graph_data = self.analysis.execute(&parse_results)?;

        // 3. WRITE
        let parquet_dir = project_info.parquet_directory.to_string_lossy();
        let _writer_result = self.writing.execute(&graph_data, &parquet_dir)?;

        // 4. LOAD
        let db_path = project_info.database_path.to_string_lossy();
        self.loading.execute(&parquet_dir, &db_path)?;

        Ok(())
    }
}
```

---

#### 3. Architecture Diagram

This diagram illustrates the proposed flow, where the `IndexingExecutor` delegates to the `ProjectIndexingPipeline`, which in turn executes each phase in sequence.

```mermaid
graph TD
    subgraph "Workspace Level"
        WorkspaceExecutor["IndexingExecutor"]
    end

    subgraph "Project Level (New Pipeline)"
        Pipeline["ProjectIndexingPipeline"]
        Parse["ParsingExecutor"]
        Analyze["AnalysisExecutor"]
        Write["WritingExecutor"]
        Load["LoadingExecutor"]
    end

    WorkspaceExecutor -- Runs for each project --> Pipeline
    
    Pipeline --> Parse
    Parse --> Analyze
    Analyze --> Write
    Write --> Load

```

This refactoring will significantly improve the modularity, testability, and maintainability of the indexer codebase, creating a solid foundation for future enhancements.

/label ~"devops::ai-powered" ~"section::dev" ~"knowledge graph" ~"section::data-science" ~"type::refactor"

/assign me 