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

### Future Work: Advanced Unified Indexer Design

Currently, SDLC and code indexing are treated as separate concerns. A truly "unified" indexer would have a more integrated architecture. The successful completion of this epic will enable a follow-on design phase to formalize that architecture.

**Key Design Questions to Address:**
*   **Resource Management:** How to handle the different resource requirements of SDLC (I/O-heavy) and Code (CPU-heavy) indexing. Should they be handled by different worker pools or schedulers?
*   **Queue Management:** How to manage the indexing queue. Should there be separate, prioritized queues for the two types of indexing?
*   **Dependency Handling:** How to handle dependencies. For example, should code indexing wait for the project's metadata (from SDLC indexing) to be fully indexed first?
*   **Incremental Indexing:** Devising a strategy for incremental code indexing (using `commit_from` and `commit_to` SHAs from the push event payload) instead of a full re-index on every push, which is critical for large repositories.

The output of this future work will be a design document with diagrams that will guide the next iteration of the unified indexer.
