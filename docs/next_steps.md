# Next Steps: CI/CD Pipeline Knowledge Graph Expansion

**Status update (2024-10-08):** CI/CD and vulnerability ingestion are implemented in `namespace_graph/indexer/ci.rs` and `namespace_graph/indexer/vulnerabilities.rs`. The lists below remain useful as coverage references when adding additional tables or properties.

## Tables to Subscribe via Siphon (GitLab → Delta → Graph)
- `gitlab_ci.p_ci_pipelines` — pipeline facts (status, refs, timestamps, `project_id`, `user_id`, durations).
- `gitlab_ci.p_ci_stages` — stage-level records (`pipeline_id`, stage name, status, timestamps, ordering).
- `gitlab_ci.p_ci_builds` — job/process details (status, runner linkage, durations, stage linkage, retries).
- `gitlab_ci.ci_running_builds` — active job ↔ runner tracking for live runner utilization.
- `gitlab_ci.ci_runners` — runner inventory (type, access level, lock state, contacted timestamps).
- `gitlab_ci.ci_runner_machines`, `ci_runner_projects`, `ci_runner_namespaces`, `ci_runner_taggings` — machine instances and scoping of runners to projects/namespaces/tags.
- `gitlab_ci.ci_pipeline_metadata` — pipeline taxonomy (names, auto-cancel flags, configuration metadata).
- `gitlab_ci.p_ci_pipeline_variables` — pipeline-scoped key/value variables (team classifications, external IDs).
- `gitlab_main_org.system_note_metadata` — enrich system notes with `action` for cross-reference detection.
- `gitlab_main_org.merge_request_user_mentions` — cached mention arrays for merge-request notes.

## Graph Schema Additions (reuse `crates/database` helpers)
- Node tables: `gl_pipeline`, `gl_pipeline_stage`, `gl_ci_job`, `gl_runner`, `gl_runner_machine`, `gl_pipeline_variable` (ensure timestamp columns call `.timestamp()`).
- Relationships:
  - `(:Pipeline)-[:BELONGS_TO]->(:Project)`
  - `(:Pipeline)-[:TRIGGERED_BY]->(:User)`
  - `(:Pipeline)-[:HAS_STAGE]->(:PipelineStage)`
  - `(:PipelineStage)-[:HAS_JOB]->(:CIJob)`
  - `(:CIJob)-[:RUNS_ON]->(:RunnerMachine)`
  - `(:RunnerMachine)-[:OWNED_BY]->(:Runner)`
  - `(:Pipeline)-[:HAS_VARIABLE {key,value}]->(:PipelineVariable)`

## MR ↔ MR Cross-Reference Requirements
- Use `notes` (system notes where `noteable_type = 'MergeRequest'` and `system = true`).
- Join to `system_note_metadata` on `note_id`; filter `action = 'cross_reference'`.
- Parse note body (e.g., `"mentioned in merge request !7"`) to extract the referenced MR IID; resolve to project-qualified MR via `merge_requests`.
- Emit relationships capturing mention direction (e.g., `(:MergeRequest)-[:MENTIONED]->(:MergeRequest)`).

## Epics Domain Tables
- `epics` — epic records (group ownership, hierarchy, state timelines).
- `epic_issues` — links epics to issues/work items (`:Epic`↔`:Issue` edges).
- `epic_user_mentions` — cached mentions for epics (user/project/group arrays).

## Vulnerability Domain Tables
- `vulnerabilities` — primary vulnerability fact table (state, severity, timestamps, finding linkage).
- `vulnerability_occurrences` — scanner findings with location/pipeline metadata.
- `vulnerability_scanners` — scanner dimension (vendor, external ID) for `:DETECTED_BY` edges.
- `vulnerability_identifiers` — identifier dimension (CVE/CWE) for `:HAS_IDENTIFIER` edges.
- `vulnerability_feedback` — confirm/dismiss/create-issue actions.
- `vulnerability_merge_request_links` — join table linking vulnerabilities to merge requests.
- `vulnerability_issue_links` — join table linking vulnerabilities to issues.

> **Note:** Historical state changes (`vulnerability_state_transitions`) are not exported in the current graph. We rely on the latest vulnerability row plus feedback metadata for human workflows; if temporal analysis becomes necessary we can reintroduce the table as a separate history export.

## Additional Merge Request Tables to Ingest
- `merge_request_metrics` — workflow timing, diff size, commit counts for lead-time analytics.
- `merge_request_assignees` — many-to-many assignee relationships.
- `merge_request_reviewers` — reviewer assignments and state.
- `merge_request_blocks` — explicit blocking MR relationships (`:BLOCKS` edges).
- `merge_requests_merge_data` — merge commit metadata (resolved commit SHAs, refs).
- `merge_request_requested_changes` — reviewer “requested changes” events.
- `merge_request_assignment_events` — assignee history.
- `merge_request_predictions` — suggested/accepted reviewer predictions for AI-assisted routing.

## Mention Parsing Requirements
- Identify cross-reference system notes by joining `notes` with `system_note_metadata` (`action = 'cross_reference'`).
- Parse note bodies with three patterns:
  - `^mentioned in commit ([0-9a-f]{40})$` → create `(:MergeRequest)-[:MENTIONED_COMMIT {sha}]->(:Commit)`.
  - `^mentioned in merge request !(\d+)$` → resolve IID within the project namespace and emit `(:MergeRequest)-[:MENTIONED]->(:MergeRequest)`.
  - `^mentioned in epic ([^#]+)#(\d+)$` → resolve the referenced epic via namespace path + IID and emit `(:MergeRequest)-[:MENTIONED_EPIC]->(:Epic)`.
- Continue to use `merge_request_user_mentions` / `epic_user_mentions` tables for user/group/project mentions without parsing markdown.

## Merge Request Branch Metadata
- `merge_requests.source_branch` and `merge_requests.target_branch` provide the source and target branch names for every MR (see `db/structure.sql` definition).
- Retain these columns on the `gl_mr` node and/or model explicit branch nodes (`:Branch`) with relationships such as `[:SOURCE_BRANCH]` and `[:TARGET_BRANCH]` if future analytics require branch-level edges.

## Branch Modeling Pattern
- Derive branch nodes from observed usage (e.g., MR source/target branches) and model as `(:Branch {project_id, name})`.
- For each project create `(:Project)-[:HAS_BRANCH]->(:Branch)` edges; attach additional metadata (HEAD SHA, protection status) on the branch node.
- Connect merge requests via `(:MergeRequest)-[:SOURCE_BRANCH]->(:Branch)` and `(:MergeRequest)-[:TARGET_BRANCH]->(:Branch)`.
- Enrich branches with GitLab policy tables when present:
  - `protected_branches` and related access-level tables for push/merge/unprotect permissions.
  - `target_branch_rules` and `projects_branch_rules_*` for MR approval/squash requirements.
  - `external_status_checks_protected_branches` and approval rule join tables for external checks.

  - Add Siphon coverage for: p_ci_pipelines, p_ci_stages, p_ci_builds, p_ci_pipeline_variables, p_ci_runner_machine_builds, ci_running_builds, ci_runners,
    ci_runner_machines, ci_runner_projects, ci_runner_namespaces, ci_runner_taggings, ci_pipeline_metadata. Capture composite keys (id,partition_id) for partitioned
    tables per /tmp/gitlab_structure.sql:5063, 5241, 5257, 5410, 14123, 14250.
    Primary semantics: Ci::Pipeline links to project, user, merge request, stages, builds, variables (app/models/ci/pipeline.rb:23-188). Ci::Stage & Ci::Build
    expose stage/job hierarchies and runner ties (app/models/ci/stage.rb:12-78, /tmp/ci_build.rb:22-137). Ci::Runner owns machines, projects, namespaces (app/
    models/ci/runner.rb:22-154).
  - Extend Delta ingestion (crates/http-server-deployed/src/gitlab_lake/tables.rs, delta_writer.rs):
      1. Add ColumnSpec for each CI table with required fields (timestamps, enums, JSON) and register new TableKind variants. Use composite PKs and include
         partition_id where mandated.
      2. Ensure GenericTableHandler continues to dedupe updates; add delete handling for routing tables (e.g., p_ci_builds).
      3. Wire Siphon subject list and snapshot tooling (see next_steps.md guidance).
  - Data model additions (namespace_graph/data_model.rs):
    Nodes

    gl_ci_pipeline      ← p_ci_pipelines (id, partition_id, project_id, status, source, ref, sha, started/finished/duration, user_id)
    gl_ci_stage         ← p_ci_stages (id, partition_id, pipeline_id, name, status, position)
    gl_ci_job           ← p_ci_builds (id, partition_id, commit_id, stage_id, name, status, runner_id, user_id, started/finished, duration, allow_failure, coverage)
    gl_ci_pipeline_var  ← p_ci_pipeline_variables (id, partition_id, pipeline_id, key, value, raw)
    gl_ci_runner        ← ci_runners (id, runner_type, access_level, active, locked, name, contacted_at, created_at)
    gl_ci_runner_machine← ci_runner_machines (id, runner_id, runner_type, system_xid, executor_type, labels, contacted_at)
    gl_ci_runner_scope  ← ci_runner_projects / ci_runner_namespaces / ci_runner_taggings (scoped dimension)
    gl_ci_running_job   ← ci_running_builds (id, build_id, runner_id, created_at)

    Relationships

    Pipeline→Project          (BELONGS_TO)        project_id
    Pipeline→User             (TRIGGERED_BY)      user_id
    Pipeline→Pipeline         (AUTO_CANCELED_BY / PARENT_PIPELINE) using auto_canceled_by_id, source_pipeline relationships
    Pipeline→Stage            (HAS_STAGE)         pipeline_id
    Stage→Job                 (HAS_JOB)           stage_id
    Job→Pipeline              (EXECUTES_IN)       commit_id alias pipeline
    Job→RunnerMachine         (RUNS_ON)           join p_ci_runner_machine_builds
    RunnerMachine→Runner      (OWNED_BY)          runner_id
    Runner→Namespace/Project  (SCOPED_TO)         ci_runner_namespaces / ci_runner_projects
    Runner→Tag                (TAGGED_WITH)       ci_runner_taggings.tag_name
    Pipeline→Variable         (HAS_VARIABLE)      pipeline_id
    Job→User                  (TRIGGERED_BY / ERASURE_BY / RETRY_BY) via `user_id`, `erased_by_id`
    Job→Pipeline (LATEST)     (Latest status) from `p_ci_builds.upstream_pipeline_id`
    Pipeline→PipelineMetadata (HAS_METADATA)      `ci_pipeline_metadata`
    Job→Running               (HAS_RUNTIME_STATE) `ci_running_builds`
  - Extraction layer (namespace_graph/indexer): introduce a new ci.rs module and register Delta tables in export_namespace. Reuse project_full_path_lookup & add
    pipeline_partitioned_lookup (id+partition) to resolve composite keys. Streaming steps:
      1. Register tables via register_delta_table. Partitioned tables require DataFusion views that filter(col("project_id").eq(lit(project_id))) to keep namespace
         scoping.
      2. Build pipelines dataset: join p_ci_pipelines with projects & full paths; map statuses via Ci::HasStatus::STATUSES_ENUM (/tmp/ci_has_status.rb:7-132);
         convert source int to enum using Ci::Pipeline.sources (derive from Rails constant).
      3. Stages: join to pipelines on [pipeline_id, partition_id]; map statuses.
      4. Jobs: join to stages and pipelines, bring runner & user IDs, durations, booleans.
      5. Runner inventory: load ci_runners, ci_runner_machines, scoping tables, tags; optionally flatten tags JSON to arrays for graph edges.
      6. Running jobs: join ci_running_builds with jobs to surface “currently executing” edges.
      7. Variables: store key/value (retain encrypted fields for redaction decisions; treat encrypted_ columns as metadata).
      8. Pipeline metadata: attach optional name/auto-cancel settings.
  - Transformation updates (transformations.rs):
      - Add status mappings for pipelines, stages, jobs using Ci::HasStatus::STATUSES_ENUM.
      - Interpret enums (runner_type, access_level, failure_reason, variable_type, feedback_type) based on Rails enums in app/models/ci/runner.rb:38-75, /tmp/
        ci_build.rb:159-163.
      - Convert GitLab timestamp strings to ISO 8601 (existing helper) and include microsecond conversion.
      - Expand pipeline to include branch refs (from ref, source_sha, target_sha).
  - Graph writer (namespace_graph/builder.rs): register new node/relationship tables so export metadata flows to Kùzu.
  - Testing:
      - Extend Delta seeding fixtures with minimal pipeline/job/runner payloads to validate composite PK merges.
      - Add integration tests ensuring DataFusion queries output expected nodes/edges (e.g., pipeline with two jobs, runner assignments).
      - Add regression tests for out-of-order updates (update pipeline status before insert job).

  Vulnerability Domain Plan

  - Siphon + Delta coverage: vulnerabilities, vulnerability_occurrences, vulnerability_scanners, vulnerability_identifiers, vulnerability_feedback,
    vulnerability_merge_request_links, vulnerability_issue_links, vulnerability_reads, supporting tables as needed (vulnerability_finding_links,
    vulnerability_finding_evidences). Table layouts documented in /tmp/gitlab_structure.sql:27949-28690, 28154, 28323, 28385. Rails models confirm
    relationships: Vulnerabilities::Finding (links to project, scanner, pipelines, identifiers, feedbacks, MR links; /tmp/vulnerabilities_finding.rb:77-198),
    Vulnerabilities::Feedback (/tmp/vulnerabilities_feedback.rb:11-55).
  - Delta schema work:
      - Define TableSpec entries with relevant nullable columns and composite keys where present (project_id sharding).
      - Include JSON arrays (cvss, details, location, label arrays) as stringified JSON or typed arrow JSON (introduce ColumnType::Json if needed).
      - Partition vulnerabilities by project_id to aid namespace filtering.
  - Graph schema extensions:

    gl_vulnerability          ← vulnerabilities (id, project_id, author_id, severity, state, report_type, timestamps)
    gl_vuln_finding           ← vulnerability_occurrences (id, project_id, vulnerability_id, scanner_id, primary_identifier_id, uuid, location, pipelines)
    gl_vuln_scanner           ← vulnerability_scanners (id, project_id, external_id, name, vendor)
    gl_vuln_identifier        ← vulnerability_identifiers (id, project_id, external_type, external_id, name, url)
    gl_vuln_feedback          ← vulnerability_feedback (id, project_id, finding_uuid, issue_id, merge_request_id, feedback_type, dismissal_reason)
    gl_vuln_read              ← vulnerability_reads (id, vulnerability_id, severity, state, has_merge_request, traversal_ids)
    gl_vuln_link              ← vulnerability_merge_request_links / issue_links (id, vulnerability_id, merge_request_id | issue_id, link_type)

    Edges

    Vulnerability→Project          (FOUND_IN)          project_id
    Vulnerability→User             (AUTHORED_BY / RESOLVED_BY / CONFIRMED_BY / DISMISSED_BY) using *_id columns
    Vulnerability→Finding          (HAS_FINDING)       finding_id
    Vulnerability→Pipeline         (DETECTED_IN / LAST_SEEN_IN) from occurrences.initial_pipeline_id/latest_pipeline_id
    Finding→Scanner                (DETECTED_BY)       scanner_id
    Finding→Identifier             (USES_IDENTIFIER)   via vulnerability_finding_identifiers (extend ingestion if needed)
    Vulnerability→MergeRequest     (ADDRESSED_BY)      vulnerability_merge_request_links
    Vulnerability→Issue            (TRACKED_BY)        vulnerability_issue_links
    Finding→Feedback               (HAS_FEEDBACK)      feedback.finding_uuid
    Feedback→MergeRequest/Issue    (CREATED_MR / CREATED_ISSUE)
    Feedback→Pipeline              (RECORDED_IN)       pipeline_id
    Vulnerability→Read             (SUMMARY_FOR)       vulnerability_reads
    Finding→Pipeline               (INITIAL_FINDING / LATEST_FINDING)
  - Indexer extraction (namespace_graph/indexer new vulnerabilities.rs):
      1. Register new Delta tables.
      2. Build vulnerability node parquet: join to project_full_path_lookup, map severity/state/report enums via Enums::Vulnerability (accessible through Rails, use
         constant arrays in transformation).
      3. Findings: ensure uuid, JSON fields preserved; flatten location JSON (path, file, line).
      4. Identifiers & scanners: simple selects with dedupe by ID.
      5. Feedback: join to MRs/Issues (IDs already in graph) to produce edges; handle feedback_type for relationship label.
      6. Merge/issue links: produce relationship parquet keyed to existing MR/Issue nodes.
      7. Create aggregated view for vulnerability_reads to supply per-project severity counts per namespace if needed (optional path).
  - Transformation pipeline updates:
      - Add Enums::Vulnerability mappings (severity, state, report_type, detection_method, feedback_type, dismissal reasons).
      - Convert timestamp with time zone strings to ISO 8601.
      - Normalize JSON columns (store as string or expand to columns like location["file"]).
      - Interpret booleans & defaults (e.g., has_merge_request).
  - Security graph builder integration: register nodes/relationships, update GroupIndexData to surface file paths. Consider separate export bundle for large tables
    to keep memory manageable (stream with backpressure).
  - Testing & validation:
      - Extend fixtures to cover vulnerability lifecycle (finding -> feedback -> dismissal/resolution).
      - End-to-end test verifying vulnerability links to MR/Issue and pipelines in same namespace.
      - Add transformation tests for enum mapping to ensure ints convert correctly.
      - Validate dedupe logic with multiple updates to same vulnerability/finding across partitions.

  Cross-Cutting Tasks

  - Update docs/namespace-graphs-delta-lake.md and namespace_graph/README.md to document new tables, nodes, edges, and transformation mappings.
  - Expand next_steps.md entries with detailed onboarding order for these domains (Siphon snapshot order, data volume estimates).
  - Monitor storage growth: CI tables are high-churn; configure aggressive VACUUM/OPTIMIZE cadence and confirm DynamoDB locking for new writers.
  - Metrics/observability: extend ingest logging to emit per-table merge stats; capture Graph build metrics for CI/vuln modules.
  - Consider feature flags to roll out per domain (CI vs security) and gating logic in HTTP API.

  Recommended Next Actions

  1. Implement Delta table specs and ingestion for CI tables, seed fixtures, add tests.
  2. Repeat for vulnerability tables with enum transformations.
  3. Ship data model/indexer changes, run end-to-end export on a staging namespace, and validate Kùzu loads.
