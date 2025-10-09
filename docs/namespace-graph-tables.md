# Namespace Graph Tables - Siphon Subscription Analysis

## Overview

This document identifies the PostgreSQL tables from GitLab that should be subscribed to via Siphon for building namespace-level knowledge graphs. These tables provide the data needed to model projects, issues, merge requests, users, and their relationships.

## Tables Subscribed

### Currently Active Subscriptions

These tables are configured in Siphon and actively streaming to NATS:

**Infrastructure Tables**:
- `projects` (subject: `projects`)
- `namespaces` (subject: `namespaces`)
- `project_repositories` (subject: `project_repositories`)
- `routes` (subject: `routes`)
- `shards` (subject: `shards`)

**Activity Tables**:
- `events` (subject: `events`)
- `push_event_payloads` (subject: `push_event_payloads`)

**Namespace Graph Tables**:
- `users` (subject: `users`)
- `issues` (subject: `issues`)
- `merge_requests` (subject: `merge_requests`)
- `merge_requests_closing_issues` (subject: `merge_requests_closing_issues`)
- `issue_links` (subject: `issue_links`)
- `notes` (subject: `notes`)

### Table Details

#### 1. `users` Table

**Purpose**: User information for author/assignee relationships

**Key Columns**:
```sql
CREATE TABLE users (
    id bigint NOT NULL,
    email character varying NOT NULL,
    username character varying,
    name character varying,
    state character varying,
    admin boolean DEFAULT false NOT NULL,
    created_at timestamp without time zone,
    updated_at timestamp without time zone,
    organization_id bigint
);
```

**Sharding**: `organization_id` (from gitlab_main_user schema)

**Siphon Subject**: `users`

---

#### 2. `issues` Table

**Purpose**: Issue/work item data

**Key Columns**:
```sql
CREATE TABLE issues (
    id bigint NOT NULL,
    title text,
    author_id bigint,
    project_id bigint,
    namespace_id bigint NOT NULL,
    created_at timestamp without time zone NOT NULL,
    updated_at timestamp without time zone NOT NULL,
    description text,
    milestone_id bigint,
    iid integer,
    state_id smallint DEFAULT 1 NOT NULL,
    confidential boolean DEFAULT false NOT NULL,
    closed_at timestamp without time zone,
    closed_by_id bigint,
    work_item_type_id bigint,
    weight integer,
    due_date date,
    moved_to_id bigint,
    duplicated_to_id bigint,
    promoted_to_epic_id bigint
);
```

**Sharding**: `namespace_id` (from gitlab_main_org schema)

**Siphon Subject**: `issues`

**Notes**: 
- Already has ClickHouse table `siphon_issues` defined
- Includes both Issues and WorkItems

---

#### 3. `merge_requests` Table

**Purpose**: Merge request data

**Key Columns**:
```sql
CREATE TABLE merge_requests (
    id bigint NOT NULL,
    target_branch character varying NOT NULL,
    source_branch character varying NOT NULL,
    source_project_id bigint,
    target_project_id bigint NOT NULL,
    author_id bigint,
    assignee_id bigint,
    title character varying,
    created_at timestamp without time zone,
    updated_at timestamp without time zone,
    state_id smallint DEFAULT 1 NOT NULL,
    merge_status character varying DEFAULT 'unchecked'::character varying NOT NULL,
    description text,
    merge_user_id bigint,
    merge_commit_sha character varying,
    merged_at timestamp with time zone,
    draft boolean DEFAULT false NOT NULL,
    head_pipeline_id bigint
);
```

**Sharding**: `target_project_id` (implicitly via gitlab_main_org)

**Siphon Subject**: `merge_requests`

**Notes**:
- Already has ClickHouse table `siphon_merge_requests` defined

---

#### 4. `merge_requests_closing_issues` Table

**Purpose**: Links merge requests to issues they close

**Schema**:
```sql
CREATE TABLE merge_requests_closing_issues (
    id bigint NOT NULL,
    merge_request_id bigint NOT NULL,
    issue_id bigint NOT NULL,
    created_at timestamp without time zone NOT NULL,
    updated_at timestamp without time zone NOT NULL,
    from_mr_description boolean DEFAULT true NOT NULL,
    project_id bigint NOT NULL
);
```

**Sharding**: `project_id` (from gitlab_main_org schema)

**Siphon Subject**: `merge_requests_closing_issues`

**Graph Relationship**: `(:MergeRequest {id: merge_request_id})-[:CLOSES]->(:Issue {id: issue_id})`

---

#### 5. `issue_links` Table

**Purpose**: Issue-to-issue relationships (related, blocks, duplicates)

**Schema**:
```sql
CREATE TABLE issue_links (
    id bigint NOT NULL,
    source_id bigint NOT NULL,
    target_id bigint NOT NULL,
    created_at timestamp without time zone,
    updated_at timestamp without time zone,
    link_type smallint DEFAULT 0 NOT NULL,
    namespace_id bigint NOT NULL
);
```

**Link Types** (from app/models/issue_link.rb):
- `0` = relates_to
- `1` = blocks
- `2` = is_blocked_by

**Sharding**: `namespace_id` (from gitlab_main_org schema)

**Siphon Subject**: `issue_links`

**Graph Relationship**: `(:Issue {id: source_id})-[:RELATES_TO|BLOCKS|IS_BLOCKED_BY]->(:Issue {id: target_id})`

---

#### 6. `notes` Table

**Purpose**: Comments on issues and merge requests

**Key Columns**:
```sql
CREATE TABLE notes (
    id bigint NOT NULL,
    note text,
    noteable_type character varying,
    noteable_id bigint,
    author_id bigint,
    project_id bigint,
    namespace_id bigint,
    created_at timestamp without time zone,
    updated_at timestamp without time zone,
    system boolean DEFAULT false NOT NULL,
    discussion_id character varying,
    confidential boolean,
    internal boolean DEFAULT false NOT NULL
);
```

**Sharding**: `namespace_id` (implicitly, via noteable's namespace)

**Siphon Subject**: `notes`

**Notes**:
- Already has ClickHouse table `siphon_notes` defined
- `noteable_type` can be: 'Issue', 'MergeRequest', 'Commit', etc.
- Filter for `noteable_type IN ('Issue', 'MergeRequest')` when processing

---

## Siphon Configuration Updates

### Add to `siphon/config.yml`

```yaml
table_mapping:
  # Existing tables
  - table: projects
    schema: public
    subject: projects
  - table: namespaces
    schema: public
    subject: namespaces
  - table: project_repositories
    schema: public
    subject: project_repositories
  - table: routes
    schema: public
    subject: routes
  - table: shards
    schema: public
    subject: shards
  - table: events
    schema: public
    subject: events
  - table: push_event_payloads
    schema: public
    subject: push_event_payloads
  
  # New tables for namespace graphs
  - table: users
    schema: public
    subject: users
  - table: issues
    schema: public
    subject: issues
  - table: merge_requests
    schema: public
    subject: merge_requests
  - table: merge_requests_closing_issues
    schema: public
    subject: merge_requests_closing_issues
  - table: issue_links
    schema: public
    subject: issue_links
  - table: notes
    schema: public
    subject: notes
  - table: p_ci_pipelines
    schema: gitlab_ci
    subject: p_ci_pipelines
  - table: p_ci_stages
    schema: gitlab_ci
    subject: p_ci_stages
  - table: p_ci_builds
    schema: gitlab_ci
    subject: p_ci_builds
  - table: p_ci_runner_machine_builds
    schema: gitlab_ci
    subject: p_ci_runner_machine_builds
  - table: p_ci_pipeline_variables
    schema: gitlab_ci
    subject: p_ci_pipeline_variables
  - table: ci_running_builds
    schema: gitlab_ci
    subject: ci_running_builds
  - table: ci_runners
    schema: gitlab_ci
    subject: ci_runners
  - table: ci_runner_machines
    schema: gitlab_ci
    subject: ci_runner_machines
  - table: ci_runner_projects
    schema: gitlab_ci
    subject: ci_runner_projects
  - table: ci_runner_namespaces
    schema: gitlab_ci
    subject: ci_runner_namespaces
  - table: ci_pipeline_metadata
    schema: gitlab_ci
    subject: ci_pipeline_metadata
  - table: vulnerabilities
    schema: public
    subject: vulnerabilities
  - table: vulnerability_occurrences
    schema: public
    subject: vulnerability_occurrences
  - table: vulnerability_scanners
    schema: public
    subject: vulnerability_scanners
  - table: vulnerability_identifiers
    schema: public
    subject: vulnerability_identifiers
  - table: vulnerability_feedback
    schema: public
    subject: vulnerability_feedback
  - table: vulnerability_merge_request_links
    schema: public
    subject: vulnerability_merge_request_links
  - table: vulnerability_issue_links
    schema: public
    subject: vulnerability_issue_links
```

### Grant Permissions

Run in PostgreSQL:

```sql
-- Grant SELECT on new tables for replication
GRANT SELECT ON public.users TO siphon;
GRANT SELECT ON public.issues TO siphon;
GRANT SELECT ON public.merge_requests TO siphon;
GRANT SELECT ON public.merge_requests_closing_issues TO siphon;
GRANT SELECT ON public.issue_links TO siphon;
GRANT SELECT ON public.notes TO siphon;
GRANT SELECT ON public.vulnerabilities TO siphon;
GRANT SELECT ON public.vulnerability_occurrences TO siphon;
GRANT SELECT ON public.vulnerability_scanners TO siphon;
GRANT SELECT ON public.vulnerability_identifiers TO siphon;
GRANT SELECT ON public.vulnerability_feedback TO siphon;
GRANT SELECT ON public.vulnerability_merge_request_links TO siphon;
GRANT SELECT ON public.vulnerability_issue_links TO siphon;
GRANT SELECT ON gitlab_ci.p_ci_pipelines TO siphon;
GRANT SELECT ON gitlab_ci.p_ci_stages TO siphon;
GRANT SELECT ON gitlab_ci.p_ci_builds TO siphon;
GRANT SELECT ON gitlab_ci.p_ci_runner_machine_builds TO siphon;
GRANT SELECT ON gitlab_ci.p_ci_pipeline_variables TO siphon;
GRANT SELECT ON gitlab_ci.ci_running_builds TO siphon;
GRANT SELECT ON gitlab_ci.ci_runners TO siphon;
GRANT SELECT ON gitlab_ci.ci_runner_machines TO siphon;
GRANT SELECT ON gitlab_ci.ci_runner_projects TO siphon;
GRANT SELECT ON gitlab_ci.ci_runner_namespaces TO siphon;
GRANT SELECT ON gitlab_ci.ci_pipeline_metadata TO siphon;

-- Add tables to publication
ALTER PUBLICATION siphon_publication_main_1 
  ADD TABLE public.users,
  ADD TABLE public.issues,
  ADD TABLE public.merge_requests,
  ADD TABLE public.merge_requests_closing_issues,
  ADD TABLE public.issue_links,
  ADD TABLE public.notes,
  ADD TABLE public.vulnerabilities,
  ADD TABLE public.vulnerability_occurrences,
  ADD TABLE public.vulnerability_scanners,
  ADD TABLE public.vulnerability_identifiers,
  ADD TABLE public.vulnerability_feedback,
  ADD TABLE public.vulnerability_merge_request_links,
  ADD TABLE public.vulnerability_issue_links;

ALTER PUBLICATION siphon_publication_gitlab_ci_1
  ADD TABLE gitlab_ci.p_ci_pipelines,
  ADD TABLE gitlab_ci.p_ci_stages,
  ADD TABLE gitlab_ci.p_ci_builds,
  ADD TABLE gitlab_ci.p_ci_runner_machine_builds,
  ADD TABLE gitlab_ci.p_ci_pipeline_variables,
  ADD TABLE gitlab_ci.ci_running_builds,
  ADD TABLE gitlab_ci.ci_runners,
  ADD TABLE gitlab_ci.ci_runner_machines,
  ADD TABLE gitlab_ci.ci_runner_projects,
  ADD TABLE gitlab_ci.ci_runner_namespaces,
  ADD TABLE gitlab_ci.ci_pipeline_metadata;
```

## Graph Schema Design

### Node Types

```cypher
// User
CREATE NODE TABLE User(
    id INT64,
    username STRING,
    name STRING,
    email STRING,
    state STRING,
    admin BOOLEAN,
    organization_id INT64,
    PRIMARY KEY(id)
);

// Namespace (groups and user namespaces)
CREATE NODE TABLE Namespace(
    id INT64,
    name STRING,
    path STRING,
    type STRING,
    organization_id INT64,
    traversal_ids INT64[],
    PRIMARY KEY(id)
);

// Project
CREATE NODE TABLE Project(
    id INT64,
    name STRING,
    path STRING,
    namespace_id INT64,
    visibility_level INT16,
    created_at TIMESTAMP,
    PRIMARY KEY(id)
);

// Issue
CREATE NODE TABLE Issue(
    id INT64,
    title STRING,
    description STRING,
    project_id INT64,
    namespace_id INT64,
    author_id INT64,
    state_id INT16,
    iid INT64,
    confidential BOOLEAN,
    created_at TIMESTAMP,
    updated_at TIMESTAMP,
    closed_at TIMESTAMP,
    PRIMARY KEY(id)
);

// MergeRequest
CREATE NODE TABLE MergeRequest(
    id INT64,
    title STRING,
    description STRING,
    target_project_id INT64,
    source_project_id INT64,
    author_id INT64,
    state_id INT16,
    iid INT64,
    draft BOOLEAN,
    source_branch STRING,
    target_branch STRING,
    created_at TIMESTAMP,
    updated_at TIMESTAMP,
    merged_at TIMESTAMP,
    PRIMARY KEY(id)
);

// Note (comment)
CREATE NODE TABLE Note(
    id INT64,
    note TEXT,
    noteable_type STRING,
    noteable_id INT64,
    author_id INT64,
    project_id INT64,
    namespace_id INT64,
    system BOOLEAN,
    created_at TIMESTAMP,
    PRIMARY KEY(id)
);
```

### Relationship Types

```cypher
// User relationships
CREATE REL TABLE AUTHORED_ISSUE(FROM User TO Issue);
CREATE REL TABLE AUTHORED_MR(FROM User TO MergeRequest);
CREATE REL TABLE COMMENTED_ON(FROM User TO Note);

// Project relationships
CREATE REL TABLE BELONGS_TO_NAMESPACE(FROM Project TO Namespace);
CREATE REL TABLE ISSUE_IN_PROJECT(FROM Issue TO Project);
CREATE REL TABLE MR_TARGETS_PROJECT(FROM MergeRequest TO Project);
CREATE REL TABLE MR_FROM_PROJECT(FROM MergeRequest TO Project);

// Issue/MR relationships
CREATE REL TABLE MR_CLOSES_ISSUE(FROM MergeRequest TO Issue);

// Issue-to-issue relationships
CREATE REL TABLE ISSUE_RELATES_TO(FROM Issue TO Issue, link_type INT16);
CREATE REL TABLE ISSUE_BLOCKS(FROM Issue TO Issue);
CREATE REL TABLE ISSUE_IS_BLOCKED_BY(FROM Issue TO Issue);

// Comment relationships
CREATE REL TABLE NOTE_ON_ISSUE(FROM Note TO Issue);
CREATE REL TABLE NOTE_ON_MR(FROM Note TO MergeRequest);
```

## Event Processing Flow

```mermaid
flowchart TB
    subgraph PostgreSQL
        U[users]
        NS[namespaces]
        P[projects]
        I[issues]
        MR[merge_requests]
        MRCI[merge_requests_closing_issues]
        IL[issue_links]
        N[notes]
    end
    
    subgraph Siphon
        CDC[Logical Replication]
    end
    
    subgraph NATS
        S1[users subject]
        S2[namespaces subject]
        S3[projects subject]
        S4[issues subject]
        S5[merge_requests subject]
        S6[merge_requests_closing_issues subject]
        S7[issue_links subject]
        S8[notes subject]
    end
    
    subgraph "Knowledge Graph HTTP Server"
        L[Siphon Listener]
        GL[GitLab Lake Module]
        DW[Delta Lake Writer]
    end
    
    subgraph "Delta Lake Storage"
        DL[(Delta Tables)]
    end
    
    U --> CDC
    NS --> CDC
    P --> CDC
    I --> CDC
    MR --> CDC
    MRCI --> CDC
    IL --> CDC
    N --> CDC
    
    CDC --> S1
    CDC --> S2
    CDC --> S3
    CDC --> S4
    CDC --> S5
    CDC --> S6
    CDC --> S7
    CDC --> S8
    
    S1 --> L
    S2 --> L
    S3 --> L
    S4 --> L
    S5 --> L
    S6 --> L
    S7 --> L
    S8 --> L
    
    L --> GL
    GL --> DW
    DW --> DL
```

## Data Volume Estimates

Based on GitLab.com scale:

| Table | Approximate Row Count | Daily Inserts | Daily Updates |
|-------|----------------------|---------------|---------------|
| users | ~10M | ~1,000 | ~10,000 |
| namespaces | ~15M | ~5,000 | ~5,000 |
| projects | ~50M | ~10,000 | ~20,000 |
| issues | ~100M | ~50,000 | ~100,000 |
| merge_requests | ~50M | ~20,000 | ~80,000 |
| merge_requests_closing_issues | ~30M | ~15,000 | ~1,000 |
| issue_links | ~5M | ~2,000 | ~500 |
| notes | ~500M | ~100,000 | ~10,000 |

**Total daily events**: ~400,000 CDC events/day (~5 events/second average)

## Implementation Status

### Completed

- Siphon configuration updated with all 8 tables
- PostgreSQL permissions granted
- Tables added to publication
- Delta Lake writer implemented with MERGE and DELETE operations
- Event handlers for all 8 entity types
- Arrow RecordBatch conversion for all tables
- Transaction log validation (MERGE operations confirmed working)

### In Progress

- Namespace graph worker (periodic rebuild)
- Namespace indexer (DataFusion → Parquet → Kuzu pipeline)
- Query API integration
