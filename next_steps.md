# Next Steps: CI/CD Pipeline Knowledge Graph Expansion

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
- `vulnerability_state_transitions` — historical state changes and dismissal reasons.
- `vulnerability_merge_request_links` — join table linking vulnerabilities to merge requests.
- `vulnerability_issue_links` — join table linking vulnerabilities to issues.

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
