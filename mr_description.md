This change introduces a comprehensive performance analysis and database size estimation pipeline for a GitLab-like graph schema using the Kuzu graph database.

The pipeline is designed to be scalable, enabling tests with very large datasets by streaming data generation directly to Parquet files, thus minimizing memory consumption.

## How the Pipeline Works

The process is managed by a command-line interface and broken down into distinct, sequential stages:

```mermaid
graph LR
    subgraph "Input"
        A[DatasetConfig]
    end

    subgraph "Pipeline Stages"
        B(Data Generation & Streaming Export) -- Uses --> A;
        B -- Generates --> C[Parquet Files];
        C -- Imported into --> D(Kuzu Schema Init & Bulk Import);
        D -- Populates --> E[Kuzu Database];
        E -- Is queried by --> F(Query Benchmarking);
    end

    subgraph "Output"
        F -- Produces --> G[Performance Report];
    end
```

### 1. Data Generation and Export

This is the first and most critical stage of the pipeline. It generates synthetic data that mimics a GitLab instance and exports it to a set of Parquet files.

- **Configuration**: The scale and characteristics of the generated data are controlled by the `DatasetConfig` struct. This allows for customization of the number of users, projects, groups, issues, merge requests, etc., as well as the size of text fields (like descriptions).

- **Streaming Export**: To handle datasets that are too large to fit in memory, the `export_dataset_streaming` function is used. It generates data in chunks and writes each chunk directly to Parquet files. This ensures that memory usage remains bounded regardless of the total dataset size.

- **Two-Pass Generation**: The data is generated in two passes to efficiently create relationships without holding all node IDs in memory simultaneously:
    1.  **Node Generation**: All node tables (`GitLabUser`, `GitLabProject`, etc.) are generated and written to their respective Parquet files.
    2.  **Relationship Generation**: A second pass iterates through the configured entity counts to generate relationship data, linking nodes based on deterministic rules. This relationship data is also streamed to Parquet files.

- **Parquet File Structure**: The output is a directory containing multiple Parquet files. There is one file for each node type (e.g., `gitlab_users.parquet`) and one file for each pair of connected node types in a relationship (e.g., `gitlabissue_to_gitlabuser_relationships.parquet` for both `AUTHORED_BY` and `ASSIGNED_TO`).

### 2. Schema Initialization

Before data can be imported, the database schema must be created in Kuzu.

- **Schema Definition**: The graph schema is defined statically in `crates/database/src/gitlab_estimation/schema.rs`. It includes node tables (e.g., `GitLabProject`) with their properties and a primary key, and relationship tables (e.g., `OWNS_PROJECT`) that define connections between node tables.

- **Table Creation**: The `initialize_gitlab_schema` function connects to the Kuzu database, and for each node and relationship table defined in the schema, it executes a `CREATE TABLE` query. This prepares the database to receive data.

### 3. Data Ingestion (Bulk Import)

With the schema in place and the data available in Parquet files, this stage loads the data into the database.

- **`COPY FROM`**: The `bulk_import_gitlab_data` function uses Kuzu's highly optimized `COPY FROM` command to perform a bulk import from the Parquet files generated in the first stage.
- **Performance Measurement**: The time taken for this entire import process is measured to evaluate the ingestion performance of the database.

## Data Schema and Generation Details

### Dataset Configuration

The `DatasetConfig` struct provides fine-grained control over the size and shape of the generated dataset. Its fields include:

-   `num_users`: The total number of `GitLabUser` nodes to generate.
-   `num_groups`: The total number of `GitLabGroup` nodes.
-   `num_projects`: The total number of `GitLabProject` nodes.
-   `num_issues_per_project`: The number of `GitLabIssue` nodes to generate for each project.
-   `num_mrs_per_project`: The number of `GitLabMergeRequest` nodes to generate for each project.
-   `num_epics_per_group`: The number of `GitLabEpic` nodes to generate for each group.
-   `num_milestones_per_project`: The number of `GitLabMilestone` nodes to generate for each project.
-   `long_description_ratio`: A float between `0.0` and `1.0` representing the fraction of nodes that should receive a long description.
-   `long_description_size_bytes`: The size, in bytes, of the long descriptions to be generated.

### Node Types and Fields

The generated data populates a graph with the following node types, each with its own set of fields:

| Node Type            | Fields                                                                                                                                                                                          |
| -------------------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `GitLabUser`         | `id`, `username`, `name`, `email`, `created_at`, `is_admin`, `is_bot`                                                                                                                             |
| `GitLabGroup`        | `id`, `name`, `path`, `description`, `visibility`, `created_at`, `updated_at`, `projects_count`, `members_count`                                                                                   |
| `GitLabProject`      | `id`, `name`, `description`, `visibility`, `created_at`, `updated_at`, `stars_count`, `forks_count`, `issues_count`, `merge_requests_count`                                                        |
| `GitLabIssue`        | `id`, `iid`, `project_id`, `author_id`, `assignee_id`, `title`, `description`, `state`, `created_at`, `updated_at`, `closed_at`, `labels`, `weight`, `milestone_id`, `epic_id`                      |
| `GitLabMergeRequest` | `id`, `iid`, `project_id`, `author_id`, `assignee_id`, `title`, `description`, `state`, `created_at`, `updated_at`, `merged_at`, `closed_at`, `source_branch`, `target_branch`, `labels`, `draft`, `changes_count`, `additions`, `deletions`, `commits_count` |
| `GitLabMilestone`    | `id`, `project_id`, `title`, `description`, `state`, `created_at`, `updated_at`, `due_date`, `start_date`                                                                                          |
| `GitLabEpic`         | `id`, `iid`, `group_id`, `author_id`, `title`, `description`, `state`, `created_at`, `updated_at`, `closed_at`, `start_date`, `due_date`, `labels`                                                  |

### Relationship Generation

Relationships between nodes are not random. They are created using a set of deterministic rules to ensure that the graph is well-connected and that test runs are repeatable.

-   **Deterministic Rules**: The core of this mechanism is the use of modulo arithmetic based on the nodes' primary IDs. For example, a project's parent group is chosen by calculating `(project_id % number_of_groups) + 1`. This simple but effective approach guarantees that each project is consistently assigned to the same group across different test runs with the same configuration. This principle is applied to create a variety of relationships, such as authors for issues, assignees for merge requests, and project ownership.

### Description Field Generation

The `description` fields in nodes like `GitLabIssue` and `GitLabProject` can be configured to test the database's handling of large text fields.

-   **Standard Descriptions**: By default, descriptions are short, realistic-looking sentences and paragraphs generated using the `fake` crate.
-   **Long Descriptions**: The `DatasetConfig` allows for specifying a `long_description_ratio` and `long_description_size_bytes`. For a fraction of the nodes determined by the ratio, the generator will create a long string of a specified size (e.g., 512 KB). This is used to simulate issues or MRs with extensive descriptions, such as those containing logs or detailed reports, and to analyze their impact on database size and query performance.

### 4. Query Benchmarking

Once the database is populated, its query performance is tested. Two types of benchmarks are available:

- **Single-Threaded Performance Queries**: The `run_performance_queries` function executes a predefined set of Cypher queries against the database. These queries are designed to test various access patterns, including:
    - Simple node counts.
    - Aggregations (e.g., counting issues per project).
    - Joins across multiple relationships.
    - Complex path traversals.
    The execution time and row count for each query are recorded.

- **Concurrent Query Benchmark**: The `run_concurrent_query_benchmark` function is designed to test the database's performance under concurrent load. It runs a suite of queries in parallel across multiple threads and collects detailed latency statistics (min, max, p50, p95, average).

## Command-Line Interface

A new binary, `gitlab_estimation`, is provided to drive the pipeline. It accepts several commands:

-   `generate`: Only performs the data generation and export to Parquet files.
-   `quick`: Runs the full pipeline (generate, import, query) with a small, predefined `DatasetConfig`.
-   `comprehensive`: Runs the full pipeline with a large `DatasetConfig`.
-   `suite`: Runs the full pipeline with a series of different `DatasetConfig`s to test performance at various scales.
-   `query`: Runs only the concurrent query benchmark on an existing database.

Here are some example commands:

```bash
# Run the full benchmark suite
cargo run -p database --release --bin gitlab_estimation --features gitlab-estimation -- suite 

# Run the concurrent query benchmark on a specific database file
cargo run -p database --release --bin gitlab_estimation --features gitlab-estimation -- query gitlab_estimation.db_suite_0.db
```

This tool provides a structured and repeatable way to measure and analyze the performance characteristics and on-disk size of the graph database for a GitLab-like workload.

## 72M Nodes / 268M Relationships Test Run

We ran a test using a large dataset with 72M nodes and 268M relationships to understand how Kuzu can handle a large graph. The configuration for this test included 100,000 users, 60,000 projects, and a high number of issues (12M) and merge requests (60M).

Here is dataset configuration:  
```rust
DatasetConfig {
    num_users: 100_000,
    num_groups: 2_000,
    num_projects: 60_000,
    num_issues_per_project: 200,
    num_mrs_per_project: 1000,
    num_epics_per_group: 100,
    num_milestones_per_project: 4,
    long_description_ratio: 0.05,
    long_description_size_bytes: 1 * 512 * 1024,
}
```

### Data Import Metrics

| Metric                        | Value                                        | Notes                                                              |
| ----------------------------- | -------------------------------------------- | ------------------------------------------------------------------ |
| **Total Records**             | ~341 Million (72.6M nodes, 268.4M rels)      | A very large graph, dominated by MRs and Issues.                     |
| **Parquet Export Time**       | ~32.4 minutes                                | Data generation is CPU-bound and streams at ~48.3 MB/s.            |
| **Bulk Import Time**          | ~5.5 minutes                                 | Kuzu's `COPY FROM` seems to be efficient, even with compression enabled.                              |
| **Import Throughput**         | ~219,562 records/sec                         | Memory utilization here never exceeded 1GB.               |
| **Parquet Export Size**       | ~91.6 GB                                     | The raw Parquet data size. This includes the long issue and MR descriptions.    |
| **Final Database Size**       | ~23.5 GB                                     | The on-disk size is ~25% of the raw Parquet data size (91.6 GB).    |

### Performance Observations

-   **Ingestion is Fast**: Kuzu's data import is fast, taking only a fraction of the total time. This is a good indicator for performance in the event we need to re-index a namespaced database.

-   **Efficient Storage**: The final database size is smaller than the Parquet files it was created from.

### Single-Threaded Query Performance


| Query Description                        | Execution Time |
| ---------------------------------------- | -------------- |
| Count all users                          | ~10.12 ms      |
| Count all projects                       | ~0.58 ms       |
| Count all issues                         | ~1.34 ms       |
| Count all merge requests                 | ~4.88 ms       |
| Issues per project (top 10)              | ~215.28 ms     |
| Most active users by issues authored (top 10) | ~245.89 ms     |
| Issues with assignees (count)            | ~64.30 ms      |
| Merge requests that close issues (count) | ~63.34 ms      |
| Issues in milestones (top 5)             | ~30.01 ms      |
| Epic to issues relationship (top 5)      | ~58.35 ms      |

-   **Query Performance**:
    -   Simple count queries seem to be under 100ms on average.
    -   More complex queries involving aggregations and joins typically execute in the 200-250ms range on average.
    -   This indicates strong performance for both simple lookups and more complex analytical queries.


### Concurrent Query Benchmark

The concurrent query benchmark provides a more detailed look at performance under load.

| Query Description                        | Avg. Latency (ms) | p95 Latency (ms) | Notes                                                 |
| ---------------------------------------- | ----------------- | ---------------- | ----------------------------------------------------- |
| Issues per project (top 10)              | 645.28            | 655.06           | High-level aggregation.                               |
| Most active users by authored issues     | 434.22            | 442.14           | Aggregation with `ORDER BY`.                            |
| Assigned issues count                    | 135.67            | 139.41           | Simple relationship count.                            |
| Merge requests closing issues            | 157.36            | 159.62           | Simple relationship count.                            |
| Issues in milestones (top 5)             | 27.33             | 27.41            | Fast, targeted aggregation.                           |
| Epic to issues relationship (top 5)      | 44.21             | 44.27            | Fast, targeted aggregation.                           |
| Project -> Issue -> Assignee chain       | 440.48            | 440.71           | 3-hop traversal with property access.                 |
| Issue neighbors within 2 hops            | 3951.06           | 4058.66          | Variable-length path query, more expensive.           |
| **Chain Query (Specific Fields)**        | **100.22**        | **100.89**       | Returns only small, specific string properties.       |
| **Chain Query (Full Nodes)**             | **18177.66**      | **18736.37**     | Returns full node objects, including large descriptions. |


### Observations


-   **Impact of Large Properties**: The specific selection of returned properties has a significant impact on latency. A query returning full node objects which includes a large `description` field seem to be slower than an identical query returning only specific, smaller fields (e.g., `title`, `username`).
    -   **Specific Fields (e.g., `issue.title`)**: Average latency was **~100ms**.
    -   **Full Nodes (e.g., `issue`)**: Average latency increased to **~18,200ms**.
    -   This highlights a consideration for optimal query speed: whe should think about the type of data stored in the database and only request the specific properties they need, avoiding the retrieval of large text fields unless absolutely necessary. It may make more sense to retrieve the full node from Rails upon returning results to the client.
-  **Performant Neighbors Query**: As shown in the video, the underlying query that Kuzu uses in its implementation of the "node click" functionality is retrieves neighbors in under 200ms on average.
