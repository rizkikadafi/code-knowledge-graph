### What does this MR do and why?

This merge request introduces a centralized, real-time event bus to the Knowledge Graph system. This is a foundational architectural change that moves us from an inefficient polling and multi-stream approach to a unified, push-based model for state communication. The primary motivation, as outlined in #31, is to create a robust, scalable, and responsive system for consumers like the CLI, HTTP server, and ultimately, the frontend UI.

The core changes are:

1.  **New `event-bus` Crate**:
    *   A new crate, `event-bus`, is introduced. It provides a `EventBus` struct that wraps `tokio::sync::broadcast` for multi-consumer, fan-out event distribution.
    *   A structured `GkgEvent` enum is defined to represent key system events (`WorkspaceIndexing`, `ProjectIndexing`) with distinct states (`Started`, `Completed`, `Failed`).
    *   Event payloads are designed to carry the full, updated state of the relevant objects (e.g., `TSWorkspaceFolderInfo`, `TSProjectInfo`). This allows consumers to update their state directly without needing to re-fetch information.
    *   TypeScript types for all events and payloads are automatically generated using `ts-rs`, ensuring type safety between the backend and frontend consumers.

2.  **`IndexingExecutor` Refactoring**:
    *   The monolithic and difficult-to-test `crates/indexer/runner.rs` module has been deleted.
    *   It is replaced by a new, modular `crates/indexer/execution/executor.rs`. The `IndexingExecutor` is a stateful struct that encapsulates the logic for an entire indexing job.
    *   This new executor is explicitly designed to integrate with the event bus, emitting events at critical stages of the indexing lifecycle. This provides granular, real-time feedback that was previously unavailable.
    *   This refactoring also serves as a critical prerequisite for implementing the per-workspace FIFO job queue described in #30, as the executor can now be the unit of work managed by a future dispatcher.

3.  **Integration with Consumers**:
    *   **CLI (`gkg`)**: The `gkg index` command now subscribes to the event bus and prints a real-time stream of structured events to the console, providing the user with detailed progress information.
    *   **HTTP Server**: The `http-server` now accepts the `EventBus`. The `/workspace/index` endpoint is now non-blocking; it spawns a background indexing task via the `IndexingExecutor` and returns immediately, improving server responsiveness. The event bus is passed to the spawned task to provide progress updates to other connected clients.
    *   **Frontend**: A new `/api/events` Server-Sent Events (SSE) endpoint has been added to the `http-server`. The frontend application now connects to this endpoint to receive a real-time stream of `GkgEvent`s.

4.  **New `@gkg/ts-sdk` NPM Package**:
    *   A new internal npm package, `@gkg/ts-sdk`, has been created to house the TypeScript definitions generated from the Rust backend.
    *   The `event-bus` and `http-server` crates use `ts-rs` to automatically export their `GkgEvent` and API contract types directly into this package.
    *   The frontend application consumes this package, providing end-to-end type safety between the Rust backend and the Vue components. The `App.vue` component now imports `GkgEvent` and uses it to type the incoming SSE messages.

### Architecture


```mermaid
graph TD
    subgraph "Consumers"
        UI["Frontend App (Vue)"]
        CLI["gkg CLI"]
    end

    subgraph "TypeScript SDK"
        TSSDK["@gkg/ts-sdk"]
    end

    subgraph "HTTP Server"
        APIServer["http-server crate"]
        SSE["/api/events (SSE)"]
        APIServer -- Provides --> SSE
    end

    subgraph "Rust Backend"
        EventBus["event-bus crate"]
        Indexer["indexer crate (IndexingExecutor)"]
        WorkspaceManager["workspace-manager crate"]
        GKG["gkg crate"]
        TSRS["ts-rs"]
    end

    UI -- Consumes --> TSSDK

    GKG -- Triggers --> Indexer
    APIServer -- Triggers --> Indexer

    Indexer -- Uses --> WorkspaceManager
    Indexer -- Emits Events --> EventBus

    EventBus -- Broadcasts to --> GKG
    EventBus -- Broadcasts to --> APIServer

    GKG -- Prints events to console --> CLI
    SSE -- Streams events to --> UI

    TSRS -- Generates --> TSSDK
```


### Related Issues

-   **Implements**: #31 - This MR directly implements the "Unified Event Bus" solution proposed in this issue.
-   **Relates to**: #30 - The refactoring of the indexer into the `IndexingExecutor` is a foundational step that will allow for the implementation of the per-workspace FIFO job queue described in this issue.
-   **Part of Epic**: &1 - Contributes to the high-level goal of creating a decoupled, robust, and scalable architecture for the Knowledge Graph indexer and its clients.

### Testing 

The new, modular design of the `IndexingExecutor` allows for comprehensive unit and integration testing.

-   A new test suite has been added in `crates/indexer/src/execution/executor.rs`.
-   These tests cover:
    -   Successful workspace and project indexing scenarios.
    -   Handling of empty or non-existent workspaces.
    -   Correct emission and sequencing of `Started` and `Completed` events for both workspaces and projects.
    -   Error handling and emission of `Failed` events.
    -   Correct functionality of the cancellation token.
-   The CLI functionality was manually tested to ensure that the stream of events is correctly received and printed.

### Performance Analysis

This change is primarily architectural and is expected to improve the responsiveness and efficiency of the system, particularly under concurrent workloads.

-   The HTTP server's `/workspace/index` endpoint is now non-blocking, significantly improving its ability to handle multiple requests without tying up worker threads.
-   The use of a broadcast channel for the event bus is efficient for a "fan-out" to multiple consumers.

#### Performance Checklist
- [x] Have you reviewed your memory allocations to ensure you're optimizing correctly? Are you cloning or copying unnecessary data?
    -   *Event structs are cloned for each subscriber via the broadcast channel. This is by design, but means payload size should be monitored if subscriber counts become very large. The use of `Arc` for shared state like `WorkspaceManager` and `EventBus` is appropriate.*
- [ ] Have you profiled with `cargo bench` or `criterion` to measure performance impact?
    -   *N/A for this architectural change, as the core indexing logic's performance is not the focus. Responsiveness is improved.*
- [x] Are you using zero-copy operations where possible (e.g., `&str` instead of `String`, slice references)?
    -   *The code uses `&str` and `PathBuf` appropriately. String cloning occurs for event payloads and state management where ownership is required.*
- [ ] Have you considered using `Cow<'_, T>` for conditional ownership to avoid unnecessary clones?
    -   *Not used, but the current ownership model is clear and acceptable for this stage.*
- [x] Are iterator chains and lazy evaluation being used effectively instead of intermediate collections?
    -   *Yes, for example, `projects.iter().map(...)` is used to build lists for events without intermediate collections.*
- [x] Are you reusing allocations where possible (e.g., `Vec::clear()` and reuse vs new allocation)?
    -   *N/A in the core logic of this change.*
- [ ] Have you considered using `SmallVec` or similar for small, stack-allocated collections?
    -   *Not critical for this change, as the collections (e.g., list of projects) can vary in size.*
- [x] Are async operations properly structured to avoid blocking the executor?
    -   *Yes, the primary HTTP endpoint is now non-blocking. The indexing task itself is spawned as a blocking task, which is correct for CPU-intensive work.*
- [ ] Have you reviewed `unsafe` code blocks for both safety and performance implications?
    -   *No `unsafe` code was introduced.*
- [x] Are you using appropriate data structures (e.g., `HashMap` vs `BTreeMap` vs `IndexMap`)?
    -   *`tokio::sync::broadcast` is the correct choice for a multi-producer, multi-consumer event bus where subscribers can tolerate missing events if they lag.*
- [ ] Have you considered compile-time optimizations (e.g., `const fn`, generics instead of trait objects)?
    -   *N/A for this change.*
- [x] Are debug assertions (`debug_assert!`) used instead of runtime checks where appropriate?
    -   *No new assertions were needed.*

/label ~"type::feature" ~"devops::ai-powered" ~"section::dev" ~"knowledge graph" ~"section::data-science"
/assign me 