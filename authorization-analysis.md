# Namespace Knowledge Graph Authorization – Design Proposal

This document proposes an end-to-end authorization strategy for the namespace knowledge graph. It assumes a clean slate—the mechanisms described here are to be implemented, not descriptions of what exists today. Where helpful, relevant source files and docs are referenced as the intended implementation targets.

## 1. Goals and Non-Goals

**Goals**
- Provide a repeatable way to ingest namespace-scoped metadata from GitLab Postgres into per-namespace Kùzu graph databases (see `docs/namespace-graphs-delta-lake.md`).
- Ensure every graph read respects GitLab authorization rules (namespace hierarchy, confidential data, custom roles) without requiring 1000+ item filters per request.
- Maintain auditability: log what was requested, what was redacted, and why.

**Non-Goals**
- Redesign GitLab’s upstream permission model; we reuse traversal IDs, trie compression, and policy checks already proven in Rails/Elasticsearch (`app/models/namespaces/traversal`, `lib/namespaces/traversal/trie_node.rb`, `ee/lib/search/elastic/concerns/authorization_utils.rb`).
- Build a new policy engine; we assume Rails (or future SpiceDB) remains the source of truth for per-resource checks.

## 2. Proposed Architecture (Build + Query)

```
PostgreSQL (GitLab) → Siphon (CDC streams)
    → Delta Lake tables per entity (namespaces, projects, issues, merge_requests, merge_requests_closing_issues, issue_links, notes)
    → Namespace Indexer (DataFusion + Rust)
        → Per-root namespace Kùzu database (namespace_<root>/database.kz)
    → Query API / MCP tooling (Rust HTTP server)
```

*Implementation references:* `docs/namespace-graphs-delta-lake.md`, `start-with-siphon.sh`, `crates/http-server-deployed/src/gitlab_lake`, `crates/indexer`, `crates/database`.

We split the design into **build-time** (ingest & indexing) and **query-time** (authorization & responses).

## 3. Data Model & Metadata Requirements

### 3.1 Namespace hierarchy
- Every namespace row must surface `traversal_ids` (array of ancestor IDs). Use Siphon to capture this as part of the CDC payload.
- During indexing, load the namespace table with DataFusion and construct a `NamespaceHierarchyCache` (cf. `crates/http-server-deployed/src/namespace_graph/hierarchy.rs`) that can answer `self_and_descendants` and `is_descendant` queries quickly.

### 3.2 Nodes (issues, merge requests, notes, etc.)
- Persist `namespace_traversal_ids` alongside each node record (Rails already maintains `issues.namespace_traversal_ids` via `ensure_namespace_traversal_ids` in `app/models/issue.rb:904-909`).
- When loading into Kùzu, store the traversal vector as a property on the node (e.g., `Issue.namespace_traversal_ids`).

### 3.3 Relationships / edges
- For each relationship table (`merge_requests_closing_issues`, `issue_links`, etc.), enrich the CDC payload with:
  - `source_namespace_id`, `target_namespace_id`
  - Optionally `source_traversal_ids`, `target_traversal_ids` (compressed as needed)
- Project these fields into Kùzu edge properties during ingest.

  ```cypher
  MERGE (mr:MergeRequest {id: $mr_id})
  MERGE (iss:Issue {id: $issue_id})
  MERGE (mr)-[r:CLOSES {
    source_ns: $source_namespace_id,
    target_ns: $target_namespace_id,
    source_path: $source_traversal_ids,
    target_path: $target_traversal_ids
  }]->(iss);
  ```

  *Benefits:* fast redaction without fetching endpoints, better auditing, simpler cascade delete/rebuild. *Trade-offs:* more storage and resync work when namespaces move; mitigate with compact representations and reuse of Delta raw columns for replay.

## 4. Authorization Flow (Query-Time)

1. **Scope resolution** – The API entry point asks Rails/SpiceDB for the caller’s namespace memberships. The response is a list of `traversal_ids` representing the trees the user can access.
2. **Prefix compression** – Build a trie (same algorithm as `Namespaces::Traversal::TrieNode`, `lib/namespaces/traversal/trie_node.rb:19-104`) to collapse overlapping memberships into the smallest set of prefixes. See §6 for details.
3. **Database selection** – Because we maintain one Kùzu file per root namespace (`docs/namespace-graphs-delta-lake.md:28-42`), open only the DBs whose root IDs appear in the reduced prefix list:
   ```rust
   for root in allowed_roots { // e.g., [9970], [2001]
       let db = graph_pool.checkout(root)?;
       // run scoped queries
   }
   ```
4. **Prefix-gated Cypher** – For each prefix `$scope` (e.g., `[9970,120]`), execute Cypher queries scoped by traversal:
   ```cypher
   MATCH (i:Issue)
   WHERE array_slice(i.namespace_traversal_ids, 0, size($scope)) = $scope
   RETURN i;
   ```
   Do the same for edges using `r.source_path` / `r.target_path`.
5. **Policy backstop** – Batch the resulting node/edge IDs and call Rails/SpiceDB for feature-level rules (confidential issues, custom roles). Drop anything denied.
6. **Auditing & response shaping** – Count what was requested vs returned, log `(scope_prefixes, redacted_nodes, redacted_edges)`, and emit the final payload.

## 5. Handling Users with Thousands of Projects

When a user belongs to thousands of projects, we must avoid huge `WHERE namespace_id IN (...)` clauses. The traversal metadata makes this tractable.

### 1. Collapse the scope before you query
- Build the same trie Rails uses (`lib/namespaces/traversal/trie_node.rb:19-104`) over the user’s namespaces. If the user has projects `{[9970,120,301], [9970,120,302], [9970,130,401], …}`, the trie reduces this to `[9970,120]` and `[9970,130]`. Everything below those prefixes is automatically covered, so instead of 2 000 project IDs you only carry a handful of roots. This mirrors `authorized_trie.covered?` and `prefix_search` in `ee/lib/search/elastic/concerns/authorization_utils.rb:131-160`.
- If multiple top-level groups are involved, you end up with a limited set of root IDs like `[9970]`, `[2001]`, etc. Pass those to Kùzu as described above.

### 2. Leverage the graph layout
- Maintain one Kùzu database per top-level namespace (`docs/namespace-graphs-delta-lake.md:28-42`). The “thousands of projects” cluster under a few roots. Only open the DBs matching the compressed allowlist.
- Inside each DB, scope by prefix rather than enumerating every leaf:
  ```cypher
  // $scope is one trie-compressed prefix
  MATCH (i:Issue)
  WHERE array_slice(i.namespace_traversal_ids, 0, size($scope)) = $scope
  RETURN i;
  ```
  Execute once per prefix (or fold prefixes in the application layer). No giant `IN` clauses required.

### 3. Cache the heavy work
- Persist the minimal prefix list in a short-lived cache (e.g., NATS JetStream KV keyed by `(user, root)` or embed it in a signed token) so every API call can reuse it without recomputing the trie.

### 4. When you must return per-project detail
- If the caller needs project-level details, fetch nodes grouped by prefix first, then perform an in-memory post-filter using the exact project IDs. This keeps the Cypher query compact.
- If you truly must pass thousands of IDs to Kùzu (rare), load them into a temporary table once and join:
  ```cypher
  LOAD FROM "allowed_projects.parquet" AS allowed
  MATCH (p:Project)
  WHERE p.project_id IN allowed.project_id
  RETURN p;
  ```
  Because the temp table is per-request, you avoid constructing massive query strings.

### 5. Keep the authorization guarantees
- Even with compressed prefixes you still run the final node/edge check against the trie (same `covered?` logic) before serialising, ensuring confidential/custom-role rules stay enforced.
- Example scale: a user with 2 500 projects across 10 groups → trie reduces to 10 prefixes. Each prefix maps to a single query per Kùzu DB, so response time grows with “number of groups,” not “number of projects.”

_In short: reduce first, shard by root, scope by prefix, and retain a fast per-node redaction pass. That keeps “thousands of projects” manageable without sacrificing traversal-based guarantees._

## 6. Build-Time Processing (DataFusion + Delta)

- Use DataFusion to register each Delta table. Before exporting to Parquet for Kùzu, push namespace predicates to cut down the data (optional optimisation mirroring §4.4).
- The namespace hierarchy cache is built from the Delta `namespaces` table each time the indexer runs. Ensure the cache can be refreshed cheaply (`NamespaceHierarchyCache::load`).
- When writing Delta tables to S3, configure the DynamoDB locking provider (`docs/usage/writing/writing-to-s3-with-locking-provider.md`) to guarantee optimistic concurrency for multiple writers.

## 7. Concurrency & Deployment Considerations

- **Delta Lake on S3** – set `AWS_S3_LOCKING_PROVIDER=dynamodb` and create the `delta_log` lock table before deploying ingest workers.
- **Kùzu** – only one `READ_WRITE` `Database` handle per namespace DB (see `kuzu-docs/src/content/docs/concurrency.md:64-160`). The indexer process owns that handle; query workers open `READ_ONLY` connections.

## 8. Observability & Auditing

- For every request, record: prefixes supplied, Kùzu DBs touched, nodes/edges returned, nodes/edges redacted (with reason: traversal mismatch, policy denial, etc.).
- Emit metrics (Prometheus) and structured logs so we can demonstrate compliance.

## 9. Outstanding Work Items

| Area | Deliverable |
|------|-------------|
| Trie compression service | Implement Rust trie builder mirroring `Namespaces::Traversal::TrieNode`; expose caching via NATS or signed token claims. |
| Prefix-gated query layer | Extend `crates/database` query builder/library to accept traversal prefixes and rewrite Cypher accordingly. |
| Edge lineage storage | Update ingestion to carry namespace metadata onto relationships; adjust Kùzu schema. |
| Policy integration | Define batched policy check API (Rails/SpiceDB) and integrate into the response pipeline. |
| Redaction logging | Add counters/metrics and structured logs for requested vs returned entities. |
| Build-time filters | Push namespace predicates into DataFusion before loading Kùzu (optional performance gain). |

## 10. References

- Namespace traversal design: `doc/development/namespaces.md`, `app/models/namespaces/traversal/traversable.rb`
- Trie utilities: `lib/namespaces/traversal/trie_node.rb`
- Elasticsearch authorization filters: `ee/lib/search/elastic/concerns/authorization_utils.rb`
- Delta Lake ingestion: `docs/namespace-graphs-delta-lake.md`, `crates/http-server-deployed/src/gitlab_lake`
- Query crate: `crates/database/src/querying`
- Kùzu concurrency: `kuzu-docs/src/content/docs/concurrency.md`
- Delta locking: `docs/usage/writing/writing-to-s3-with-locking-provider.md`

