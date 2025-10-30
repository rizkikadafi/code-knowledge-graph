# GKG Second Iteration - Indexing

## 1. Problem to Solve

Significant foundational work for the event-driven code indexer is complete. We have a production-ready GitLab API client for fetching repository connection info, complete data contracts for all event payloads, and a stateful mechanism for correlating the two separate Siphon streams that constitute a `git push` event.

However, the system is not yet production-ready. The final pieces of logic required to complete the end-to-end pipeline are missing. This epic covers the remaining work to:
1.  Implement the second half of the event correlation logic.
2.  Build the core code indexing service that fetches and processes repository data from Gitaly.
3.  Integrate and configure all components to create a fully functional, event-driven indexing system.

## 2. Action Items

*   **Complete the Event Correlation Handler**: Implement the logic in the `BranchPushHandler` to process the `push_event_payloads` stream, retrieve the `project_id` from the NATS KV store, and trigger the indexing workflow.

*   **Integrate and Configure the Siphon Service**: In the main service binary, wire up the completed `BranchPushHandler` and subscribe it to the `events` and `push_event_payloads` NATS subjects to activate the full pipeline.
*   **Deploy with Workload Isolation**: Ensure the final architecture is deployed with the necessary infrastructure configuration to route I/O-heavy SDLC indexing and CPU-heavy code indexing to separate, optimized Kubernetes pods.

## 3. Design and Implementation Details

For a detailed breakdown of the existing architecture, the status of completed components, and pseudocode for the remaining work, see the [Unified, Event-Driven Indexer Design Details](./design.md) document.
