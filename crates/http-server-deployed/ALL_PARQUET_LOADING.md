# Complete Parquet Loading into ClickHouse

## Overview

This document describes the automated loading of all 83 parquet files from the GKG cluster into ClickHouse using a brahmand-compliant schema.

## Usage

```bash
# Load all parquet files from the cluster copy
python3 load_all_parquet_to_clickhouse.py --parquet-dir tmp/cluster-parquet

# Load from original location
python3 load_all_parquet_to_clickhouse.py --parquet-dir /Users/angelo.rivera/.gkg/parquet

# Don't drop existing tables
python3 load_all_parquet_to_clickhouse.py --no-drop
```

## What Gets Loaded

### Node Tables (23 tables)

All entity tables from the GKG delta lake:

| Table Name | Rows | Description |
|------------|------|-------------|
| `groups` | 63 | GitLab groups/namespaces |
| `projects` | 43 | GitLab projects/repositories |
| `issues` | 122 | GitLab issues |
| `merge_requests` | 56 | GitLab merge requests |
| `users` | 53 | GitLab users |
| `epics` | 8 | GitLab epics (premium feature) |
| `branches` | 100 | Git branches |
| `ci_pipelines` | 97 | CI/CD pipeline runs |
| `ci_jobs` | 511 | Individual CI/CD jobs |
| `ci_stages` | 213 | CI/CD pipeline stages |
| `ci_runners` | 7 | CI/CD runners |
| `ci_runner_machines` | 1 | Runner machine instances |
| `ci_pipeline_variables` | 0 | Pipeline variables |
| `vulnerabilities` | 471 | Security vulnerabilities |
| `vulnerability_findings` | 471 | Vulnerability scan findings |
| `vulnerability_identifiers` | 1234 | CVE/CWE identifiers |
| `vulnerability_scanners` | 24 | Security scanner metadata |
| `vulnerability_feedback` | 0 | Vulnerability feedback |
| `issue_descriptions` | 122 | Full issue descriptions (markdown) |
| `mr_descriptions` | 56 | Full MR descriptions (markdown) |
| `epic_descriptions` | 8 | Full epic descriptions |
| `issue_notes` | 1169 | Issue comments/notes |
| `mr_notes` | 477 | MR comments/notes |

### Relationship Tables (60 tables)

All edges connecting entities:

#### User Relationships
- `AUTHORED_ISSUE_GL_ISSUE` (122) - User authored issue
- `AUTHORED_MR_GL_MR` (56) - User authored MR
- `AUTHORED_EPIC_GL_EPIC` (8) - User authored epic
- `AUTHORED_GL_ISSUE_NOTE` (1169) - User authored issue comment
- `AUTHORED_GL_MR_NOTE` (477) - User authored MR comment
- `ASSIGNED_TO_ISSUE_GL_ISSUE` (66) - User assigned to issue
- `ASSIGNED_TO_MR_GL_MR` (3) - User assigned to MR
- `ASSIGNED_TO_EPIC_GL_EPIC` (0) - User assigned to epic
- `REVIEWED_MR_GL_MR` (2) - User reviewed MR
- `PUSHED_TO_BRANCH_GL_BRANCH` (0) - User pushed to branch
- `GL_USER_TO_GL_GROUP` (39) - User member of group
- `GL_USER_TO_GL_PROJECT` (61) - User member of project

#### Hierarchy Relationships
- `GL_GROUP_TO_GL_GROUP` (2) - Parent-child group relationships
- `GL_PROJECT_TO_GL_GROUP` (43) - Project belongs to group
- `GL_ISSUE_TO_GL_PROJECT` (114) - Issue belongs to project
- `GL_MR_TO_GL_PROJECT` (56) - MR targets project
- `GL_EPIC_TO_GL_GROUP` (8) - Epic belongs to group

#### Cross-References
- `GL_MR_TO_GL_ISSUE` (5) - MR closes/relates to issue
- `GL_ISSUE_TO_GL_ISSUE` (15) - Issue relates to issue
- `GL_EPIC_TO_GL_ISSUE` (13) - Epic contains issue
- `GL_EPIC_TO_GL_EPIC` (4) - Epic relates to epic
- `RELATED_EPIC_GL_EPIC` (1) - Related epics

#### Description Relationships
- `GL_ISSUE_TO_GL_ISSUE_DESCRIPTION` (122)
- `GL_MR_TO_GL_MR_DESCRIPTION` (56)
- `GL_EPIC_TO_GL_EPIC_DESCRIPTION` (8)

#### Note/Comment Relationships
- `NOTE_ON_GL_ISSUE` (1169) - Note/comment on issue
- `NOTE_ON_GL_MR` (477) - Note/comment on MR

#### Branch Relationships
- `GL_PROJECT_TO_GL_BRANCH` (100) - Branch belongs to project
- `SOURCE_BRANCH_GL_BRANCH` (56) - MR source branch
- `TARGET_BRANCH_GL_BRANCH` (56) - MR target branch

#### CI/CD Relationships
- `GL_CI_PIPELINE_TO_GL_PROJECT` (97) - Pipeline for project
- `GL_CI_PIPELINE_TO_GL_MR` (32) - Pipeline for MR
- `GL_CI_PIPELINE_TO_GL_USER` (93) - Pipeline triggered by user
- `GL_CI_PIPELINE_TO_GL_CI_STAGE` (213) - Pipeline has stages
- `GL_CI_PIPELINE_TO_GL_CI_PIPELINE_VARIABLE` (0) - Pipeline variables
- `GL_CI_STAGE_TO_GL_CI_JOB` (511) - Stage contains jobs
- `GL_CI_JOB_TO_GL_CI_PIPELINE` (511) - Job belongs to pipeline
- `GL_CI_JOB_TO_GL_CI_RUNNER` (419) - Job runs on runner
- `GL_CI_JOB_TO_GL_CI_RUNNER_MACHINE` (359) - Job on runner machine
- `JOB_RUNNING_ON_GL_CI_RUNNER` (0) - Job currently running
- `GL_CI_RUNNER_TO_GL_GROUP` (0) - Runner assigned to group
- `GL_CI_RUNNER_TO_GL_PROJECT` (0) - Runner assigned to project
- `GL_CI_RUNNER_MACHINE_TO_GL_CI_RUNNER` (1) - Machine belongs to runner

#### Vulnerability Relationships
- `GL_VULNERABILITY_TO_GL_PROJECT` (471) - Vulnerability in project
- `GL_VULNERABILITY_TO_GL_USER` (471) - Vulnerability author/owner
- `GL_VULNERABILITY_TO_GL_VULNERABILITY_FINDING` (471) - Vulnerability has finding
- `GL_VULNERABILITY_FINDING_TO_GL_VULNERABILITY_IDENTIFIER` (471) - Finding has CVE/CWE
- `GL_VULNERABILITY_FINDING_TO_GL_VULNERABILITY_SCANNER` (471) - Finding from scanner
- `FINDING_INITIAL_PIPELINE_GL_CI_PIPELINE` (471) - Initial detection pipeline
- `FINDING_LATEST_PIPELINE_GL_CI_PIPELINE` (471) - Latest scan pipeline
- `VULNERABILITY_HAS_FEEDBACK_GL_VULNERABILITY_FEEDBACK` (0) - Feedback on vulnerability
- `VULNERABILITY_LINKED_ISSUE_GL_ISSUE` (0) - Vulnerability linked to issue
- `VULNERABILITY_LINKED_MR_GL_MR` (0) - Vulnerability linked to MR
- `VULNERABILITY_CONFIRMED_BY_GL_USER` (0) - User confirmed vulnerability
- `VULNERABILITY_DISMISSED_BY_GL_USER` (0) - User dismissed vulnerability
- `VULNERABILITY_RESOLVED_BY_GL_USER` (0) - User resolved vulnerability
- `FEEDBACK_RECORDED_IN_GL_CI_PIPELINE` (0) - Feedback in pipeline
- `GL_VULNERABILITY_FEEDBACK_TO_GL_ISSUE` (0)
- `GL_VULNERABILITY_FEEDBACK_TO_GL_MR` (0)
- `GL_VULNERABILITY_FEEDBACK_TO_GL_USER` (0)

## Brahmand Compatibility

### Schema Structure

The loader creates tables following brahmand conventions:

**Node Tables:**
```sql
CREATE TABLE {table_name} (
    {columns...}
) ENGINE = MergeTree()
PRIMARY KEY ({primary_key_column})
```

**Relationship Tables:**
```sql
CREATE TABLE {RELATIONSHIP_NAME} (
    source_id Int64,
    target_id Int64,
    {additional_columns...}
) ENGINE = MergeTree()
PRIMARY KEY (source_id, target_id)
```

### Graph Catalog

A `graph_catalog` table stores complete schema metadata in JSON format:

```sql
CREATE TABLE graph_catalog (
    id UInt64,
    schema_json String
) ENGINE = ReplacingMergeTree()
ORDER BY id
```

The schema JSON includes:
- Node table definitions with column names and types
- Primary key definitions
- node_id column identification
- Relationship definitions with from/to node types
- Column data types for all fields

## Example Queries

### Basic Graph Traversal

```sql
-- Get projects in a group
SELECT p.name
FROM groups g
JOIN GL_PROJECT_TO_GL_GROUP rel ON g.group_id = rel.target_id
JOIN projects p ON p.id = rel.source_id
WHERE g.name = 'Gitlab Org';
```

### Multi-Hop Traversal

```sql
-- Get all issues in a group (via projects)
SELECT g.name as group_name, p.name as project_name, i.title as issue_title
FROM groups g
JOIN GL_PROJECT_TO_GL_GROUP pg ON g.group_id = pg.target_id
JOIN projects p ON p.id = pg.source_id
JOIN GL_ISSUE_TO_GL_PROJECT ip ON p.id = ip.target_id
JOIN issues i ON i.id = ip.source_id
WHERE g.name = 'Gitlab Org'
LIMIT 10;
```

### Aggregation with Relationships

```sql
-- Count issues per project
SELECT p.name, COUNT(rel.source_id) as issue_count
FROM projects p
LEFT JOIN GL_ISSUE_TO_GL_PROJECT rel ON p.id = rel.target_id
GROUP BY p.name
ORDER BY issue_count DESC;
```

### User Activity

```sql
-- Get user's authored issues and MRs
SELECT
    u.username,
    COUNT(DISTINCT i.source_id) as issues_authored,
    COUNT(DISTINCT m.source_id) as mrs_authored
FROM users u
LEFT JOIN AUTHORED_ISSUE_GL_ISSUE i ON u.id = i.source_id
LEFT JOIN AUTHORED_MR_GL_MR m ON u.id = m.source_id
GROUP BY u.username
ORDER BY (issues_authored + mrs_authored) DESC
LIMIT 10;
```

### CI/CD Pipeline Analysis

```sql
-- Get pipeline success rates per project
SELECT
    p.name as project,
    COUNT(DISTINCT cp.source_id) as total_pipelines,
    SUM(CASE WHEN ci.status = 'success' THEN 1 ELSE 0 END) as successful
FROM projects p
JOIN GL_CI_PIPELINE_TO_GL_PROJECT cp ON p.id = cp.target_id
JOIN ci_pipelines ci ON ci.id = cp.source_id
GROUP BY p.name
ORDER BY total_pipelines DESC;
```

### Vulnerability Tracking

```sql
-- Get vulnerabilities by project with scanner info
SELECT
    p.name as project,
    COUNT(DISTINCT v.source_id) as vuln_count,
    scanner.name as scanner
FROM projects p
JOIN GL_VULNERABILITY_TO_GL_PROJECT vp ON p.id = vp.target_id
JOIN vulnerabilities v ON v.id = vp.source_id
JOIN GL_VULNERABILITY_TO_GL_VULNERABILITY_FINDING vf ON v.id = vf.source_id
JOIN vulnerability_findings f ON f.id = vf.target_id
JOIN GL_VULNERABILITY_FINDING_TO_GL_VULNERABILITY_SCANNER fs ON f.id = fs.source_id
JOIN vulnerability_scanners scanner ON scanner.id = fs.target_id
GROUP BY p.name, scanner.name
ORDER BY vuln_count DESC;
```

## Automatic Schema Detection

The loader automatically:

1. **Discovers Files**: Scans parquet directory for all `.parquet` files
2. **Categorizes**: Separates node tables from relationship tables based on filename patterns
3. **Analyzes Schemas**: Reads PyArrow schema and converts to ClickHouse types
4. **Creates Tables**: Generates appropriate DDL with MergeTree engine
5. **Loads Data**: Inserts all rows in batches
6. **Builds Catalog**: Generates complete graph schema metadata

## Type Mappings

PyArrow → ClickHouse type conversions:

- `int64` → `Int64`
- `int32` → `Int32`
- `float64` → `Float64`
- `string` → `String`
- `timestamp` → `DateTime` (microseconds truncated)
- `date` → `Date`
- `boolean` → `UInt8`
- Nullable fields → `Nullable(T)`

## Performance Notes

- Batch size: 1000 rows per INSERT
- All tables use MergeTree engine for performance
- Primary keys defined on node_id for nodes, (source_id, target_id) for relationships
- DateTime values have microseconds truncated for ClickHouse compatibility

## Next Steps for Brahmand Integration

To use this data with brahmand-style graph queries:

1. ✅ Schema follows brahmand conventions (node tables, relationship tables, graph catalog)
2. ✅ All data loaded into ClickHouse
3. 🔲 Implement query planner that accepts LLM JSON and generates ClickHouse queries
4. 🔲 Create translator from LLM intent → graph traversal queries
5. 🔲 Test multi-hop graph traversals
6. 🔲 Implement graph query optimization

## Files

- **load_all_parquet_to_clickhouse.py** - Main loading script
- **tmp/cluster-parquet/** - Local copy of parquet files (83 files, 692 KB)
- **Database**: `namespace_graph` on localhost:8123

## Verification

```bash
# Check all tables exist
curl 'http://localhost:8123/?database=namespace_graph&query=SHOW+TABLES'

# Check row counts
curl 'http://localhost:8123/?database=namespace_graph' \
  --data 'SELECT name, total_rows FROM system.tables WHERE database = '\''namespace_graph'\'' ORDER BY name'

# View graph catalog
curl 'http://localhost:8123/?database=namespace_graph' \
  --data 'SELECT * FROM graph_catalog FORMAT Pretty'
```
