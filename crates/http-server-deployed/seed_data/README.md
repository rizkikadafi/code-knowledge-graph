# Seed Data Templates

This directory contains CSV template files used by `seed_clickhouse.py` to generate realistic GitLab data for the namespace graph POC.

## Files

### groups.csv
Defines realistic group/organization names with visibility levels.
- **Columns**: `name`, `visibility`
- Used to create root groups and subgroups
- Examples: acme-corp, engineering, frontend-team, backend-team

### project_templates.csv
Common project types with descriptions.
- **Columns**: `name`, `description`
- Used to populate projects within groups
- Examples: web-app, api-gateway, mobile-ios, auth-service

### issue_titles.csv
Realistic issue titles categorized by type and priority.
- **Columns**: `type`, `title`, `priority`
- Types: bug, feature, enhancement
- Priorities: low, medium, high, critical
- Examples:
  - "Memory leak in cache invalidation" (bug, high)
  - "Add dark mode support" (feature, medium)
  - "Optimize query performance" (enhancement, high)

### mr_titles.csv
MR title templates following conventional commit format.
- **Columns**: `prefix`, `action`, `subject`
- Prefixes: fix, feat, refactor, chore, docs, perf, test
- Combined format: `{prefix}: {action} {subject}`
- Examples:
  - "fix: resolve memory leak in cache invalidation"
  - "feat: add dark mode support"
  - "refactor: optimize database query performance"

### issue_descriptions.csv
Full markdown descriptions for issues.
- **Columns**: `type`, `description`
- Contains realistic markdown with:
  - Problem statements
  - Steps to reproduce (for bugs)
  - Acceptance criteria (for features)
  - Implementation plans (for enhancements)
  - Expected impact and metrics

### mr_descriptions.csv
Full markdown descriptions for merge requests.
- **Columns**: `type`, `description`
- Contains realistic markdown with:
  - "What does this MR do?"
  - Related issues (Closes #123)
  - Changes made
  - Testing notes
  - Security considerations
  - Checklists

## Customization

You can edit these CSV files to:
1. Add more variety to the generated data
2. Customize names to match your organization
3. Add domain-specific issues and features
4. Change the balance of bug vs feature vs enhancement issues

The seed script randomly samples from these templates, so adding more entries increases variety.

## Format Notes

- CSV files use UTF-8 encoding
- Multiline descriptions use `\n` for line breaks in the CSV
- Markdown formatting is preserved in descriptions
- String fields should not contain unescaped quotes
