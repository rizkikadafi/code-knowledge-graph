# Epic 2: Declarative Data Model

## Problem to Solve

The Knowledge Graph's data model needs to be robust, scalable, and adaptable to changes in the upstream GitLab database schema. Our current model is based on a set of tables replicated from PostgreSQL via Siphon, but we need a formal process for managing this schema and its evolution. This epic will establish a declarative data model and implement the necessary tooling to handle schema changes gracefully.

We will define the complete set of tables, columns, and relationships required for both SDLC and Code Indexing graphs. We will also address the challenges of keeping our data model in sync with GitLab's, including how to handle schema migrations, data backfills, and the impact of schema changes on the query layer and the graph construction process. This work will also involve decisions on the data replication strategy (e.g., slim vs. full replicas) and expanding the set of tables we ingest to achieve parity with other data consumers like ClickHouse.

The core of this epic is to move from a hand-maintained schema definition in Rust code to a declarative model managed in a manifest file, as proposed in the [Migration Analysis](../migration-analysis.md).

## Proposed Solution: A Declarative Schema Manifest

To manage the data model systematically, we will create a single source of truth for our schema in a YAML or TOML manifest file. This file will define every table ingested by the Knowledge Graph, including primary keys, columns (with types and nullability), partition strategies, and default values.

This manifest will be used to auto-generate the Rust `TableSpec` constants and other schema-related code, ensuring that our Rust code is always in sync with our declared schema. This moves schema reviews to the YAML layer, making them easier to manage and version control.

**Reference:** [Declarative Data Model Design](../migration-analysis.md#1-specification)

### Tooling and Automation

#### Schema Code Generation

A build script or `xtask` will be created to read the schema manifest and generate the necessary Rust code. This generator will produce:
*   The `TableSpec` arrays used by the Delta Lake writer.
*   Arrow schema builders.
*   Presence mask loops for handling sparse updates.
*   Unit tests to verify that the generated code matches the manifest's checksum.

This automation will prevent manual edits to the generated code and ensure that any changes to the schema are made exclusively through the manifest file.

**Reference:** [Code Generation](../migration-analysis.md#2-code-generation)

#### CI Enforcement for Schema Drift

To prevent our data model from drifting out of sync with the GitLab PostgreSQL database, we will add CI checks. These checks will:
1.  Compare the schema defined in our manifest against the live GitLab schema (from `information_schema.columns` or the Rails `schema.rb` file). If a column exists in GitLab but not in our manifest, the CI job will fail, forcing a developer to update the manifest.
2.  Verify that the auto-generated Rust code has been updated to reflect the latest changes in the manifest (e.g., by checking a checksum).

This enforces a strict workflow where schema changes are first declared in the manifest, then propagated to the Rust code via the generator.

```mermaid
flowchart TD
    A[Developer changes GitLab PG Schema] --> B{CI Job: PG Schema vs. Manifest Diff};
    B -->|Mismatch| C[Fail Build: "Manifest is out of date"];
    B -->|Match| D[Proceed];

    subgraph Developer Workflow
        E[1. Update schema.yml manifest] --> F[2. Run `cargo xtask generate-schema`];
        F --> G[3. Commit both `schema.yml` and `generated_schema.rs`];
    end

    G --> H{CI Job: Generated Code Checksum Verification};
    H -->|Mismatch| I[Fail Build: "Generated code is stale"];
    H -->|Match| J[Proceed];
```

**Reference:** [Migration Workflow](../migration-analysis.md#3-migration-workflow)

### Data Strategy

#### Data Replication Width (Slim/Hybrid/Full)

We need to decide on the "width" of the data we replicate. Do we need every column from every table (full replica), or can we be more selective (slim replica)? This has implications for storage costs, ingestion performance, and the complexity of the graph builder.

This work involves:
*   Analyzing query patterns to determine which columns are essential.
*   Testing the performance and storage impact of different replica sizes.
*   Making a decision on a default replication strategy.
*   Updating the ingestion pipeline and schema manifest to support this strategy. For example, the manifest could include a flag to mark columns for exclusion from the replica.

The primary bottleneck to consider is aggregates. We need to evaluate if we can support the necessary aggregations with a slimmed-down replica.

#### Table Expansion for ClickHouse Parity

The Knowledge Graph should eventually be able to serve all the use cases that are currently handled by direct queries to the ClickHouse replicas of GitLab data. To achieve this, we need to expand the set of tables we ingest from Siphon.

This work involves:
*   Identifying the full list of tables that are currently streamed to ClickHouse (see `docs/namespace-graph-tables.md` for a starting point).
*   Prioritizing the tables based on their importance for our target use cases.
*   Adding the new tables to our schema manifest.
*   Updating the Siphon configuration and our ingestion pipeline to handle the new tables.

The ultimate goal is to reach parity with ClickHouse, making the Knowledge Graph a viable replacement for it in many scenarios.
