# Epic 3: Unified, Event-Driven Indexer

## Problem to Solve

The Knowledge Graph needs a unified indexing strategy that can handle both SDLC metadata from the GitLab database and code intelligence data from Gitaly repositories. Currently, we have a robust system for ingesting SDLC data via Siphon, but we lack a mechanism to trigger code indexing in response to repository changes. This epic will bridge that gap by creating an event-driven system that listens for branch push events and triggers the appropriate indexing jobs.

This involves two main challenges:
1.  **Event Detection:** Subscribing to the correct Siphon streams to reliably detect branch push events.
2.  **Data Fetching:** When a push event is detected, we only receive a `project_id`. We need to enrich this event with the Gitaly connection information required to fetch the repository content.

This epic will also lay the groundwork for a more sophisticated indexer that can differentiate between I/O-heavy SDLC indexing and CPU-heavy code indexing, potentially routing them to different processing resources.

The implementation will be guided by the analysis in the [Siphon Branch Push Events Analysis](../siphon-branch-push-events-analysis.md).

## Proposed Architecture: Event-Driven Indexing

The proposed architecture uses Siphon to create an event-driven pipeline. A `git push` event in GitLab triggers a series of actions that result in the repository being indexed automatically, without manual intervention.

```mermaid
flowchart TD
    subgraph GitLab
        A[User performs git push] --> B[PostgreSQL: INSERT to `events` and `push_event_payloads` tables];
        C[Internal API Endpoint<br/>`/api/.../gitaly_connection_info`]
    end

    subgraph Siphon
        B --> D[Logical Replication WAL];
        D --> E[Siphon Producer];
        E --> F[NATS JetStream];
    end

    subgraph "Knowledge Graph Service"
        F --> G[Siphon Listener];
        G --> H{Detect Branch Push Event};
        H -->|project_id| I[GitLab API Client];
        I -->|GET request| C;
        C -->|Gitaly Connection Info| I;
        I --> J[Indexing Trigger];
        J --> K[Call `fetch_and_index_full`];
    end

    subgraph Gitaly & Indexing
        K --> L[Gitaly: Fetch Repository];
        L --> M[Code Parser & Indexer];
        M --> N[(Kuzu Graph DB)];
    end
```

### Implementation Phases

#### Phase 1: Siphon Integration for Push Events

The first step is to get the push event data into our system. This requires configuration changes in both the GitLab environment and the Knowledge Graph service.

*   **GitLab Side:**
    *   Ensure the `push_event_payloads` table is configured for replication to ClickHouse and Siphon.
    *   Update the Siphon configuration (`siphon/config.yml`) to subscribe to the `events` and `push_event_payloads` tables.
    *   Grant the `siphon` user the necessary `SELECT` permissions on these tables in PostgreSQL and add them to the publication.

*   **Knowledge Graph Side:**
    *   Update the Siphon listener to subscribe to the `events` and `push_event_payloads` NATS subjects.

**Reference:** [Phase 1: Add Push Event Payloads to Siphon](../siphon-branch-push-events-analysis.md#phase-1-add-push-event-payloads-to-siphon-gitlab-side)

#### Phase 2: Gitaly Connection Info API

The Siphon push event only provides a `project_id`. To index the code, we need Gitaly connection info (address, token, storage, and repository path), which is only available from the Rails configuration.

This phase involves creating a new internal API endpoint in GitLab (e.g., `/api/v4/internal/knowledge_graph/gitaly_connection_info`) that takes a `project_id` and returns the necessary Gitaly connection data. This endpoint will reuse the existing logic from `Gitlab::GitalyClient.connection_data()` to ensure consistency with other parts of GitLab that interact with Gitaly (like Zoekt).

**Reference:** [Phase 3: Get Gitaly Connection Info from GitLab API](../siphon-branch-push-events-analysis.md#phase-3-get-gitaly-connection-info-from-gitlab-api)

#### Phase 3: Push Event Handler and Indexing Trigger

With the event data and a way to get Gitaly info, we can now implement the core logic in the Knowledge Graph server. A `BranchPushProcessor` will be created to:
1.  Listen for events from both the `events` and `push_event_payloads` streams.
2.  Correlate the two events using the `event_id`.
3.  When a branch push event is detected (as opposed to tag push or branch creation/deletion), extract the `project_id`.
4.  Call the new GitLab internal API to fetch the `GitalyConnectionInfo`.
5.  With all the necessary information, trigger a full re-indexing of the project's repository by calling the existing `fetch_and_index_full` function.

This process will run asynchronously, spawning a new task for each re-indexing job to avoid blocking the main event listener loop.

**Reference:** [Step 2.2: Add Branch Push Event Handler](../siphon-branch-push-events-analysis.md#step-22-add-branch-push-event-handler) and [Step 3.3: Update Branch Push Processor](../siphon-branch-push-events-analysis.md#step-33-update-branch-push-processor)

### Implementation Status

A deep dive into the codebase reveals a more detailed picture. Significant foundational work is in place, centered around a stateful, event-correlation mechanism, while the core indexing logic and final integration steps remain to be implemented.

#### Completed Foundational Work (The Details)

The groundwork is more substantial than a simple collection of stubs; the components are designed to work together in a specific, stateful way to solve the core challenges of this epic.

1.  **Stateful Event Correlation via NATS Key-Value Store**: The most critical piece of implemented logic is the use of a NATS Key-Value store (`NatsKv`) to correlate two separate, asynchronous event streams.
    *   **Problem**: The Siphon event for a `git push` is split into two messages. The first, from the `events` table, contains the `project_id`. The second, from `push_event_payloads`, contains the detailed commit information. The handler must be able to link these two messages together.
    *   **Implementation**: The `BranchPushHandler` is designed to be stateful. Its current logic handles the first part of this sequence. It subscribes to the `events` stream, and upon receiving an `EventPayload`, it persists the `project_id` to a NATS KV bucket, using the `event_id` as the key. This temporarily stores the state needed to enrich the second event when it arrives.

2.  **Production-Ready GitLab API Client**: The `GitlabClient` is a complete and production-ready component for communicating with the internal GitLab API.
    *   **Problem**: The push event only contains a `project_id`. The indexer needs the Gitaly connection info (address, token, etc.) to fetch the repository, and this information is only available from the GitLab Rails application.
    *   **Implementation**: The `fetch_gitaly_connection_info` function in `gitlab_client.rs` is fully implemented. It correctly constructs the URL for the internal API, authenticates using the `PRIVATE-TOKEN`, executes the request, and includes robust error handling for both network failures and non-200 HTTP status codes.

3.  **Comprehensive and Forward-Looking Data Contracts**: The `contract` module provides complete and accurate Rust structs for deserializing all required JSON payloads.
    *   **Problem**: The service needs to safely and correctly parse the complex, nested JSON data coming from Siphon and the GitLab API.
    *   **Implementation**: The structs (e.g., `EventPayload`, `PushEventPayload`, `GitalyConnectionInfo`) use `serde` with `#[derive(Deserialize)]` to map the JSON structure to type-safe Rust.

#### Remaining Implementation (The Details)

The missing pieces are the specific logic that uses these foundational components and, most importantly, the code-indexing engine itself. The following steps will connect the existing pieces and build out the final parts of the feature.

1.  **Activate the `BranchPushHandler`'s Second Half**: The current implementation only handles the `events` stream. The second half of the correlation logic, which consumes the `push_event_payloads` stream, is missing.
    *   **Problem**: The service receives two separate messages for a single push event. The handler must combine the information from both to get the complete picture (`project_id` + commit info).
    *   **Missing Logic**: The `BranchPushHandler` must be updated to also handle messages from the `push_event_payloads` subject. This new logic will be the trigger for the entire indexing workflow.
        ```rust
        // Pseudocode for the missing logic in gitlab_siphon/handlers/branch_push_handler.rs
        async fn handle_push_event_payload(&self, payload: &[u8]) -> Result<()> {
            let push_payload: PushEventPayload = serde_json::from_slice(payload)?;
            let key = push_payload.event_id.to_string();

            // 1. Retrieve the project_id from the KV store.
            if let Some(project_id_bytes) = self.kv_store.get(&key).await? {
                let project_id_str = String::from_utf8(project_id_bytes)?;
                let project_id: u64 = project_id_str.parse()?;

                // 2. We now have the complete, correlated event data.
                // Fetch the Gitaly connection info from the GitLab API.
                let gitaly_info = self.gitlab_client.fetch_gitaly_connection_info(project_id).await?;

                // 3. Trigger the asynchronous indexing job.
                let indexer = self.code_indexer.clone();
                tokio::spawn(async move {
                    if let Err(e) = indexer.fetch_and_index_full(gitaly_info, push_payload).await {
                        // Add proper error logging here
                        eprintln!("Indexing failed: {}", e);
                    }
                });

                // 4. Clean up the KV store to prevent reprocessing.
                self.kv_store.delete(&key).await?;
            }
            // If the key is not found, it's an orphan event; we can ignore it.
            
            Ok(())
        }
        ```
    *   **Significance**: Implementing this is the final step in activating the event-detection and data-enrichment pipeline.

2.  **Configure the Siphon Service**: The `Siphon` listener service is generic and must be explicitly configured to use the `BranchPushHandler` for the correct subjects.
    *   **Problem**: The main service binary does not yet wire up the `BranchPushHandler` or subscribe it to the required NATS subjects.
    *   **Missing Logic**: In the main service entrypoint (`main.rs` or equivalent), the `Siphon` service must be instantiated with the handler and its dependencies.
        ```rust
        // Conceptual pseudocode for main.rs
        async fn run_service() -> Result<()> {
            // Initialize all dependencies
            let gitlab_client = Arc::new(GitlabClient::new(...));
            let kv_store = Arc::new(NatsKv::new(...));
            let code_indexer = Arc::new(CodeIndexer::new(...));

            // Instantiate the handler
            let push_handler = Arc::new(BranchPushHandler::new(gitlab_client, kv_store, code_indexer));

            // Create the Siphon listener and subscribe the handler to both subjects
            let mut siphon = Siphon::new(...);
            siphon.subscribe("events", push_handler.clone()).await?;
            siphon.subscribe("push_event_payloads", push_handler).await?;

            // Start listening for events
            siphon.listen().await?;
            Ok(())
        }
        ```
    *   **Significance**: This configuration is what activates the entire event-driven workflow in production.

3.  **Build the Code Indexer**: This remains the largest piece of unimplemented work. The `fetch_and_index_full` function is conceptual and the entire subsystem behind it needs to be built.
    *   **Problem**: The service can detect a push and get the connection info, but the core logic to act on that information—indexing the code—does not exist.
    *   **Missing Logic**: A new `CodeIndexer` service needs to be created. Its primary function, `fetch_and_index_full`, will orchestrate the code indexing process.
        ```rust
        // Pseudocode for the conceptual CodeIndexer
        struct CodeIndexer {
            gitaly_client_factory: GitalyClientFactory,
            parser: CodeParser,
            graph_client: GraphClient,
        }

        impl CodeIndexer {
            async fn fetch_and_index_full(&self, gitaly_info: GitalyConnectionInfo, payload: PushEventPayload) -> Result<()> {
                // 1. Use the Gitaly info to connect to the correct Gitaly server.
                let gitaly_client = self.gitaly_client_factory.create(gitaly_info.address, gitaly_info.token)?;
                
                // 2. Request a snapshot of the repository's content (e.g., GetArchive).
                // This would likely stream the repository data as a tarball.
                let repo_stream = gitaly_client.get_archive(
                    gitaly_info.repository,
                    payload.commit_to // Use the latest commit SHA
                ).await?;

                // 3. Process the stream: untar, parse files, and generate graph data.
                let graph_data = self.parser.parse_stream(repo_stream).await?;

                // 4. Use a graph client to write the data to the database.
                self.graph_client.import_data(graph_data).await?;

                Ok(())
            }
        }
        ```
    *   **Significance**: This is the core value-delivery component of the epic. Building this subsystem, including Gitaly communication, code parsing, and graph import, represents the most substantial remaining engineering effort.

### Future Work: Advanced Unified Indexer Design

Currently, SDLC and code indexing are treated as separate concerns. A truly "unified" indexer would have a more integrated architecture. The successful completion of this epic will enable a follow-on design phase to formalize that architecture.

**Key Design Questions to Address:**
*   **Resource Management:** How to handle the different resource requirements of SDLC (I/O-heavy) and Code (CPU-heavy) indexing. Should they be handled by different worker pools or schedulers?
*   **Queue Management:** How to manage the indexing queue. Should there be separate, prioritized queues for the two types of indexing?
*   **Dependency Handling:** How to handle dependencies. For example, should code indexing wait for the project's metadata (from SDLC indexing) to be fully indexed first?
*   **Incremental Indexing:** Devising a strategy for incremental code indexing (using `commit_from` and `commit_to` SHAs from the push event payload) instead of a full re-index on every push, which is critical for large repositories.

The output of this future work will be a design document with diagrams that will guide the next iteration of the unified indexer.
