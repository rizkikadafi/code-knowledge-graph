# ClickHouse Seeding for Namespace Graph POC

## Overview

This document describes the ClickHouse seeding script created for the namespace graph POC. The script creates and populates a ClickHouse database with **realistic, highly connected test data** following the brahmand conceptual graph structure.

The data is sourced from CSV templates containing realistic GitLab group names, project types, issue titles, MR titles, and markdown descriptions that mirror actual development workflows.

## What the Script Does

The `seed_clickhouse.py` script:

1. **Loads realistic CSV templates** from `seed_data/` directory:
   - `groups.csv` - Realistic group names (engineering, devops, frontend-team, etc.)
   - `project_templates.csv` - Common project types (web-app, api-gateway, mobile-ios, etc.)
   - `issue_titles.csv` - Real bug reports, feature requests, and enhancements
   - `mr_titles.csv` - Conventional commit-style MR titles (fix:, feat:, refactor:, etc.)
   - `issue_descriptions.csv` - Markdown issue descriptions with steps to reproduce, acceptance criteria
   - `mr_descriptions.csv` - Markdown MR descriptions with "What does this MR do", testing notes, checklists

2. **Creates a ClickHouse database** (`namespace_graph`)

3. **Creates node tables** following brahmand's schema requirements:
   - `gl_group` - Groups with hierarchical structure
   - `gl_project` - Projects belonging to groups
   - `gl_issue` - **Issues with full markdown descriptions**
   - `gl_mr` - **Merge requests with full markdown descriptions**

4. **Creates relationship tables** with proper foreign key columns:
   - `PARENT_GROUP` (group → group)
   - `PROJECT_TO_GROUP` (project → group)
   - `ISSUE_IN_PROJECT` (issue → project)
   - `MR_TO_PROJECT` (MR → project)
   - `CLOSES` (MR → issue) - **fix: MRs intelligently close bug issues**
   - `LINKED_TO` (issue → issue with link_type) - **Issues link with relates_to or blocks**

5. **Creates graph catalog table** to store schema metadata as JSON

6. **Generates realistic, highly connected data**:
   - 5 root groups with 2-4 subgroups each (~20-22 groups)
   - 2-4 projects per group (~60-70 projects)
   - 4-8 issues per project with realistic titles/descriptions (~350-450 issues)
   - 2-5 MRs per project with conventional commit titles (~200-250 MRs)
   - ~70% of `fix:` MRs close bug issues (intelligent matching)
   - ~15% of issues link to related work in the same project

## Brahmand Schema Compliance

The script follows brahmand's ClickHouse schema requirements:

### Node Tables
- Use `MergeTree()` engine
- Have a `node_id` column of type `Int64` or `UInt64`
- Specify `PRIMARY KEY` including the node_id
- Column names and types match the data_model.rs definitions

### Relationship Tables
- Use `MergeTree()` engine
- Have `from_{from_node}` and `to_{to_node}` columns
- Column types match the node ID types from referenced node tables
- `PRIMARY KEY` is `(from_{from_node}, to_{to_node})`
- Additional columns (like `link_type` for LINKED_TO) are supported

### Graph Catalog
- Stores complete schema metadata as JSON
- Includes node schemas with table names, columns, primary keys, and node_id info
- Includes relationship schemas with from/to node references and column definitions
- Version tracked for schema evolution

## Usage

### Basic Usage
```bash
python3 seed_clickhouse.py
```

This will:
- Connect to ClickHouse at localhost:8123
- Drop existing tables (if any)
- Create all tables
- Generate and insert test data
- Verify the results

### Command Line Options

```bash
python3 seed_clickhouse.py --help
```

Options:
- `--host HOST` - ClickHouse host (default: localhost)
- `--port PORT` - ClickHouse HTTP port (default: 8123)
- `--no-drop` - Don't drop existing tables before creating new ones

### Examples

Connect to a different host:
```bash
python3 seed_clickhouse.py --host clickhouse.example.com --port 8123
```

Keep existing data (add to it):
```bash
python3 seed_clickhouse.py --no-drop
```

## Data Verification

After seeding, you can verify the data with queries:

### Check record counts:
```sql
SELECT COUNT(*) FROM gl_group;    -- ~20
SELECT COUNT(*) FROM gl_project;  -- ~79
SELECT COUNT(*) FROM gl_issue;    -- ~554
SELECT COUNT(*) FROM gl_mr;       -- ~287
```

### Check relationships:
```sql
-- Groups with subgroups
SELECT g1.name as parent, g2.name as child
FROM PARENT_GROUP pg
JOIN gl_group g1 ON pg.to_gl_group = g1.group_id
JOIN gl_group g2 ON pg.from_gl_group = g2.group_id
LIMIT 10;

-- Projects per group
SELECT g.name, COUNT(p.id) as project_count
FROM gl_group g
LEFT JOIN PROJECT_TO_GROUP pg ON g.group_id = pg.to_gl_group
LEFT JOIN gl_project p ON pg.from_gl_project = p.id
GROUP BY g.name
ORDER BY project_count DESC;

-- Issues and MRs per project
SELECT p.name,
       COUNT(DISTINCT i.id) as issue_count,
       COUNT(DISTINCT m.id) as mr_count
FROM gl_project p
LEFT JOIN ISSUE_IN_PROJECT ip ON p.id = ip.to_gl_project
LEFT JOIN gl_issue i ON ip.from_gl_issue = i.id
LEFT JOIN MR_TO_PROJECT mp ON p.id = mp.to_gl_project
LEFT JOIN gl_mr m ON mp.from_gl_mr = m.id
GROUP BY p.name
ORDER BY issue_count DESC
LIMIT 10;

-- MRs that close issues
SELECT m.title as mr_title, i.title as issue_title
FROM CLOSES c
JOIN gl_mr m ON c.from_gl_mr = m.id
JOIN gl_issue i ON c.to_gl_issue = i.id
LIMIT 10;

-- Linked issues
SELECT i1.title as from_issue, l.link_type, i2.title as to_issue
FROM LINKED_TO l
JOIN gl_issue i1 ON l.from_gl_issue = i1.id
JOIN gl_issue i2 ON l.to_gl_issue = i2.id
LIMIT 10;
```

### Check graph catalog:
```sql
SELECT schema_json FROM graph_catalog WHERE id = 1;
```

## Data Characteristics

The generated data is highly connected and realistic, mimicking an actual GitLab instance:

1. **Realistic names**: Groups like "engineering", "devops", "frontend-team"; projects like "web-app", "api-gateway", "mobile-ios"
2. **Hierarchical groups**: Root groups (Acme Corp, Engineering, etc.) have subgroups, creating a tree structure
3. **Distributed projects**: Each group has 2-4 projects with descriptive names from common project types
4. **Rich issue data**:
   - Realistic titles: "Memory leak in cache invalidation", "Implement SSO with SAML"
   - Full markdown descriptions with problem statements, steps to reproduce, acceptance criteria
   - Categorized by type (bug, feature, enhancement) and priority (low, medium, high, critical)
   - Various states (opened/closed) with appropriate timestamps
5. **Professional MRs**:
   - Conventional commit format: `fix:`, `feat:`, `refactor:`, `chore:`, `test:`, `perf:`
   - Full markdown descriptions with "What does this MR do?", related issues, testing notes, checklists
   - Intelligent closing: `fix:` MRs preferentially close bug issues
   - Various states (opened/merged/closed) with realistic merge times
6. **Cross-references**:
   - **Smart MR-Issue links**: fix MRs close 1-2 bug issues (70% of fix MRs)
   - **Issue dependencies**: Issues link to related work with "relates_to" or "blocks" types
   - All relationships respect project boundaries
7. **Temporal realism**:
   - Groups created 1-2 years ago
   - Projects created 3-10 months ago
   - Issues created 5-120 days ago
   - MRs created 3-90 days ago with merge times of 1-14 days

## Schema Metadata

The `graph_catalog` table contains a JSON schema that describes:
- All node types with their columns and node_id definitions
- All relationship types with their from/to node references
- Column data types and primary keys
- Version information for schema evolution

This metadata is used by the query planner to understand the graph structure and generate optimal queries.

## Next Steps

With this seeded data, you can now:

1. **Test brahmand query planner** against the ClickHouse data
2. **Build a new translator.rs** that goes from LLM JSON to ClickHouse queries
3. **Implement graph traversal operations**:
   - find_nodes
   - traverse_relationships
   - explore_neighborhood
   - find_paths
   - aggregate_nodes
4. **Compare performance** with the Kuzu implementation

## CSV Template Structure

The seed data is organized in CSV files under `seed_data/`:

### groups.csv
```csv
name,visibility
acme-corp,private
engineering,internal
frontend-team,internal
...
```

### project_templates.csv
```csv
name,description
web-app,Main web application frontend
api-gateway,Central API gateway service
...
```

### issue_titles.csv
```csv
type,title,priority
bug,Memory leak in cache invalidation,high
feature,Add dark mode support,medium
...
```

### mr_titles.csv
```csv
prefix,action,subject
fix,resolve,memory leak in cache invalidation
feat,add,dark mode support
...
```

You can customize these CSV files to generate different types of data that match your testing needs.

## Troubleshooting

### Connection refused
Ensure ClickHouse is running:
```bash
curl http://localhost:8123/ping
```

### Permission denied
Check ClickHouse permissions for creating databases and tables.

### CSV file not found
Ensure the `seed_data/` directory exists in the same location as `seed_clickhouse.py`:
```
http-server-deployed/
├── seed_clickhouse.py
└── seed_data/
    ├── groups.csv
    ├── project_templates.csv
    ├── issue_titles.csv
    ├── mr_titles.csv
    ├── issue_descriptions.csv
    └── mr_descriptions.csv
```

### Data looks wrong
Drop and reseed:
```bash
python3 seed_clickhouse.py
```

The script will automatically drop existing tables and create fresh data.
