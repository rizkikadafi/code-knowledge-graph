# Knowledge Graph Schema & Migration Strategy

## What Siphon Does Today

While reviewing `/Users/angelo.rivera/gitlab/knowledge-graph-workspace/gdk/gitlab` the Siphon integration stands out in three places:

1. **ClickHouse migrations** live under `db/click_house/migrate/main/…`. Every table that Siphon replicates from PostgreSQL has a matching `siphon_*` ClickHouse table managed through Rails migrations (for example `20250117145820_create_siphon_merge_requests.rb`, `20250625053417_adjust_siphon_issues.rb`).
2. **The generator** `lib/generators/gitlab/click_house/siphon_generator.rb` clones a PG table definition into ClickHouse. It inspects `information_schema.columns`, maps PostgreSQL OIDs to ClickHouse types through `PG_TYPE_MAP`, carries over defaults via `PG_TO_CH_DEFAULT_MAP`, and always appends the `_siphon_replicated_at` / `_siphon_deleted` bookkeeping columns.
3. **Guard rails in tests**: when a developer alters a PG table that Siphon tracks but forgets to create the mirror migration, CI fails with the message “This table is synchronised to ClickHouse and you've added a new column!”. The developer must then create a ClickHouse migration (often via `rails generate gitlab:click_house:siphon …`) to keep the pipeline in sync.

Key observations:

- Schema parity is enforced **per table**, not through a declarative manifest. The generator simply snapshots the current PG schema.
- Migrations are ordered, audited files; they can express type tweaks (`AdjustSiphonIssues`), new tables, etc., just like regular Rails migrations.
- There is no automatic compatibility layer; the developer must choose the correct ClickHouse type, default, nullability, and the migration runs independently of the streaming job.

## Knowledge Graph Requirements

The Knowledge Graph ingest path now writes directly into Delta Lake via `MERGE`. We still face the same class of problems when PostgreSQL evolves:

1. **Raw Delta tables** must recognise new columns (or handle renames/removals) or the MERGE will start emitting nulls / masking values incorrectly.
2. **Derived graph builders** rely on stable schemas; when schema changes, we may need to recompute the Kùzu export or migrate existing graph stores.
3. **Streaming transformations** (presence masks, default values, type conversions) should be defined in one place so both ingestion and downstream consumers agree on semantics.

A hand-maintained Rust constant per table (the current `TableSpec`) will quickly drift without tooling. Instead, we can borrow Siphon’s philosophy—“make the schema explicit and fail early”—but expose it declaratively and generate the Rust code.

## Declarative Data Model Design

### 1. Specification

Create a manifest (YAML or TOML) under `docs/` or `schema/` describing every table the Knowledge Graph ingests:

```yaml
version: 1
raw_tables:
  issues:
    primary_key: id
    partitions: [namespace_id]
    columns:
      - { name: title,            type: string,  nullable: true }
      - { name: description,      type: string,  nullable: true }
      - { name: project_id,       type: int64,   nullable: true }
      - { name: namespace_id,     type: int64,   nullable: false }
      - { name: author_id,        type: int64,   nullable: true }
      - { name: state_id,         type: int64,   nullable: false }
      - { name: conf idential,    type: bool,    nullable: true }
      - { name: created_at,       type: datetime,nullable: true }
      - { name: updated_at,       type: datetime,nullable: true }
    defaults:
      namespace_id: 0
    transforms:
      - name: graph_node
        output: kuzu
        script: kuzu/nodes/issue.sql
  merge_requests:
    primary_key: id
    partitions: [target_project_id]
    …
```

This document becomes the single source of truth for:

- Arrow schema generation (including presence mask scaffolding)
- Partition strategy (to prune files during MERGE)
- Default values / type conversions
- Downstream transformations (SQL or Rust scripts that build Kùzu nodes/edges)

### 2. Code Generation

Introduce a small build script or `xtask` that reads the manifest and writes the Rust constants (`TableSpec`, column enums, presence mask lists). For example:

```bash
cargo xtask generate-lake-schema schema/knowledge_graph.yml
```

This generator would:

- Produce `TableSpec` arrays, the Arrow schema builders, and presence mask loops.
- Emit unit tests that compare the generated schema with the manifest checksum; if a developer hand-edits the generated Rust, CI fails.
- Optionally emit SQL templates for derived Kùzu loaders.

Because generation is deterministic, schema reviews happen at the YAML layer rather than across scattered Rust constants.

### 3. Migration Workflow

When PostgreSQL schema changes, the developer updates the manifest. CI performs a diff against a materialised snapshot of the live PG schema (similar to Siphon’s check). Suggested steps:

1. **Detect change**: add a CI job that fetches `information_schema.columns` from the reference PG database (or use the Rails schema file) and compares it with the manifest. If a column exists in PG but not in the manifest, the job fails with a helpful message (mirroring Siphon’s failure). This catches forgotten manifest updates.
2. **Update manifest**: developer edits `schema/knowledge_graph.yml`, runs `cargo xtask generate-lake-schema`, and commits both the manifest and the generated Rust.
3. **Run migrations** (if necessary):
   - For raw Delta tables, `MERGE` already adapts to new columns because the generator updates the Arrow schema and presence masks. The first batch after deployment writes the column data.
   - For derived graph stores, include a version number in the manifest. When the version increments, the graph worker can either rebuild the Kùzu DB (full refresh) or apply targeted migrations (SQL scripts defined in `transforms`).
4. **Documentation**: each manifest change entry should include a changelog section summarising the new columns, defaults, and any backfill instructions. This can be auto-generated from the diff.

### 4. Handling Type Changes and Renames

Some schema edits are harder than “add nullable column”. We can encode policies in the manifest:

- `type_change: { from: int64, to: string, strategy: cast }`
- `rename: { from: old_column, to: new_column, drop_after_version: 3 }`

The generator emits warnings if the strategy is unsupported (e.g., custom cast). We can bake transformation pipelines into the `transforms` section to populate derived fields.

### 5. Kùzu & Downstream Transformations

Each `transform` entry references a script or module that turns raw Delta data into graph structures. For example:

```yaml
transforms:
  - name: graph_nodes
    output: kuzu
    script: kuzu/nodes/issue_node.sql
    depends_on:
      - issues.title
      - issues.namespace_id
```

The orchestrator reads these dependencies to determine when to rerun a transform. If a schema change touches one of the dependencies, the transform invalidates and the namespace graph rebuilds automatically.

### 6. Reconciliation & Backfill Strategy

- **Add column**: new batches pick up the data; historical data can be backfilled by running `MERGE` with a synthetic source (e.g., `SELECT` from PG snapshot) if required.
- **Drop column**: mark column as deprecated in the manifest, remove from generated code, and optionally create a migration job to drop it from Delta/Kùzu. Because Delta supports time travel, the actual data still exists for historical queries until vacuumed.
- **Rename column**: treat as add+backfill+drop with a compatibility window. The manifest could model both names concurrently until backfill completes.

### 7. CI / Testing Hooks

Borrowing from Siphon, add the following checks:

- Manifest vs. PG schema diff (to catch missing columns).
- Generated code vs. manifest checksum (to ensure generator ran).
- Unit tests that run the generator in temp directories to confirm deterministic output.
- Integration test that feeds a synthetic CDC batch with sparse columns and asserts the Delta table receives the correct MERGE (similar to current unit tests).

## Conclusion

By adopting a declarative schema manifest and code generation, the Knowledge Graph pipeline gains the same discipline that Siphon enforces for ClickHouse, while remaining tailored to Delta Lake and downstream graph transformations. Schema migrations become a repeatable workflow:

1. Update manifest → regenerate Rust → commit.
2. Run CI checks to ensure PG parity and deterministic generation.
3. Deploy; Delta MERGE handles raw data automatically, while derived layers rebuild based on explicit dependency metadata.

This approach keeps ingestion lightweight (no full-table compaction) and gives us a single location to reason about schema, types, defaults, partitioning, and data-model evolution.
