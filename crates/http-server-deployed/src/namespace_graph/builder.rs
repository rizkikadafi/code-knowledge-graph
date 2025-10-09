use std::path::Path;

use super::{
    GroupIndexData, NamespaceIndexer, NAMESPACE_NODE_TABLES, NAMESPACE_RELATIONSHIP_TABLES,
};
use anyhow::{anyhow, Context, Result};
use database::kuzu::{connection::KuzuConnection, database::KuzuDatabase};
use database::schema::manager::SchemaManager;

/// Build the namespace graph Kuzu database from Delta Lake sources.
pub async fn build_namespace_graph(
    delta_root: impl AsRef<Path>,
    parquet_output_dir: impl AsRef<Path>,
    kuzu_database_path: impl AsRef<Path>,
) -> Result<GroupIndexData> {
    let delta_root = delta_root.as_ref();
    let parquet_output_dir = parquet_output_dir.as_ref();
    let kuzu_database_path = kuzu_database_path.as_ref();

    let indexer = NamespaceIndexer::new(delta_root);
    let export = indexer
        .export_namespace(0, parquet_output_dir)
        .await
        .context("failed to export namespace parquet data")?;

    import_into_kuzu(&export, kuzu_database_path)
        .context("failed to import namespace parquet into kuzu")?;

    Ok(export)
}

fn import_into_kuzu(export: &GroupIndexData, kuzu_database_path: &Path) -> Result<()> {
    let kuzu = KuzuDatabase::new();
    let database_path = kuzu_database_path
        .to_str()
        .context("kuzu database path is not valid UTF-8")?;

    let database = kuzu
        .force_new_database(database_path, None)
        .ok_or_else(|| anyhow!("failed to create kuzu database"))?;

    let schema_manager = SchemaManager::with_tables(
        database.as_ref(),
        NAMESPACE_NODE_TABLES,
        NAMESPACE_RELATIONSHIP_TABLES,
    );
    schema_manager
        .initialize_schema()
        .context("failed to initialise kuzu schema")?;

    let database = kuzu
        .get_or_create_database(database_path, None)
        .ok_or_else(|| anyhow!("failed to reopen kuzu database"))?;
    let mut connection = KuzuConnection::new(database.as_ref())?;

    let parquet_dir = export
        .groups_path
        .parent()
        .context("parquet files must share a parent directory")?;

    let parquet_dir_str = parquet_dir
        .to_str()
        .context("parquet directory path is not valid UTF-8")?;

    schema_manager
        .import_graph_data_with_existing_connection(parquet_dir_str, &mut connection)
        .map_err(|err| anyhow!(err))
        .context("failed to import namespace parquet into kuzu")?;

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gitlab_lake::delta_writer::{ColumnValue, DeltaLakeWriter, RawChange, TableKind};
    use arrow::array::{Array, Int64Array, StringArray};
    use arrow::record_batch::RecordBatch;
    use kuzu::Value;
    use parquet::arrow::arrow_reader::ParquetRecordBatchReaderBuilder;
    use std::fs::File;
    use std::path::{Path, PathBuf};
    use tempfile::TempDir;

    #[tokio::test]
    async fn builds_namespace_graph_into_kuzu() -> Result<()> {
        let delta_dir = TempDir::new()?;
        let parquet_dir = TempDir::new()?;
        let kuzu_dir = TempDir::new()?;

        seed_delta(&delta_dir).await?;

        let result = build_namespace_graph(
            delta_dir.path(),
            parquet_dir.path(),
            kuzu_dir.path().join("namespace_graph.db"),
        )
        .await?;

        assert_groups(&result)?;
        assert_group_relationships(&result)?;
        assert_projects(&result)?;
        assert_project_relationships(&result)?;
        assert_issues(&result)?;
        assert_issue_descriptions(&result)?;
        assert_issue_notes(&result)?;
        assert_issue_relationships(&result)?;
        assert_merge_requests(&result)?;
        assert_mr_descriptions(&result)?;
        assert_mr_notes(&result)?;
        assert_mr_relationships(&result)?;

        assert_kuzu_import(kuzu_dir.path().join("namespace_graph.db"), &result)?;

        Ok(())
    }

    async fn seed_delta(temp_dir: &TempDir) -> Result<()> {
        let writer = DeltaLakeWriter::new(temp_dir.path().to_path_buf());

        let namespaces = vec![
            RawChange::upsert(1)
                .set("name", Some(ColumnValue::String("Root".into())))
                .set("path", Some(ColumnValue::String("root".into())))
                .set(
                    "description",
                    Some(ColumnValue::String("Root group".into())),
                )
                .set("type", Some(ColumnValue::String("Group".into())))
                .set("visibility_level", Some(ColumnValue::Int64(20)))
                .set("traversal_ids", Some(ColumnValue::Int64List(vec![1])))
                .set("parent_id", None)
                .set("organization_id", Some(ColumnValue::Int64(1)))
                .set("created_at", Some(ColumnValue::String("2024-01-01".into())))
                .set("updated_at", Some(ColumnValue::String("2024-01-02".into()))),
            RawChange::upsert(2)
                .set("name", Some(ColumnValue::String("Child".into())))
                .set("path", Some(ColumnValue::String("root/child".into())))
                .set(
                    "description",
                    Some(ColumnValue::String("Child group".into())),
                )
                .set("type", Some(ColumnValue::String("Group".into())))
                .set("visibility_level", Some(ColumnValue::Int64(10)))
                .set("traversal_ids", Some(ColumnValue::Int64List(vec![1, 2])))
                .set("parent_id", Some(ColumnValue::Int64(1)))
                .set("organization_id", Some(ColumnValue::Int64(1)))
                .set("created_at", Some(ColumnValue::String("2024-01-03".into())))
                .set("updated_at", Some(ColumnValue::String("2024-01-04".into()))),
        ];
        writer
            .apply_changes(TableKind::Namespaces, namespaces)
            .await?;

        let projects = vec![
            RawChange::upsert(10)
                .set("name", Some(ColumnValue::String("Root Project".into())))
                .set("path", Some(ColumnValue::String("root/project".into())))
                .set(
                    "description",
                    Some(ColumnValue::String("Root project".into())),
                )
                .set("namespace_id", Some(ColumnValue::Int64(1)))
                .set("visibility_level", Some(ColumnValue::Int64(20)))
                .set("archived", Some(ColumnValue::Boolean(false)))
                .set("created_at", Some(ColumnValue::String("2024-02-01".into())))
                .set("updated_at", Some(ColumnValue::String("2024-02-02".into())))
                .set(
                    "last_activity_at",
                    Some(ColumnValue::String("2024-02-03".into())),
                ),
            RawChange::upsert(11)
                .set("name", Some(ColumnValue::String("Child Project".into())))
                .set(
                    "path",
                    Some(ColumnValue::String("root/child/project".into())),
                )
                .set(
                    "description",
                    Some(ColumnValue::String("Child project".into())),
                )
                .set("namespace_id", Some(ColumnValue::Int64(2)))
                .set("visibility_level", Some(ColumnValue::Int64(10)))
                .set("archived", Some(ColumnValue::Boolean(false)))
                .set("created_at", Some(ColumnValue::String("2024-02-04".into())))
                .set("updated_at", Some(ColumnValue::String("2024-02-05".into())))
                .set(
                    "last_activity_at",
                    Some(ColumnValue::String("2024-02-06".into())),
                ),
        ];
        writer.apply_changes(TableKind::Projects, projects).await?;

        // Seed minimal users and members tables to satisfy indexer requirements
        let users = vec![RawChange::upsert(100)
            .set("username", Some(ColumnValue::String("testuser".into())))
            .set("name", Some(ColumnValue::String("Test User".into())))
            .set("state", Some(ColumnValue::String("active".into())))
            .set(
                "email",
                Some(ColumnValue::String("test@example.com".into())),
            )
            .set("created_at", Some(ColumnValue::String("2024-01-01".into())))
            .set("updated_at", Some(ColumnValue::String("2024-01-02".into())))];
        writer.apply_changes(TableKind::Users, users).await?;

        let members = vec![
            RawChange::upsert(1)
                .set("user_id", Some(ColumnValue::Int64(100)))
                .set("source_id", Some(ColumnValue::Int64(10)))
                .set("source_type", Some(ColumnValue::String("Project".into())))
                .set("access_level", Some(ColumnValue::Int64(40)))
                .set("notification_level", Some(ColumnValue::Int64(3)))
                .set("created_at", Some(ColumnValue::String("2024-03-01".into()))),
            RawChange::upsert(2)
                .set("user_id", Some(ColumnValue::Int64(100)))
                .set("source_id", Some(ColumnValue::Int64(1)))
                .set("source_type", Some(ColumnValue::String("Namespace".into())))
                .set("access_level", Some(ColumnValue::Int64(50)))
                .set("notification_level", Some(ColumnValue::Int64(3)))
                .set("created_at", Some(ColumnValue::String("2024-03-02".into()))),
        ];
        writer.apply_changes(TableKind::Members, members).await?;

        // Seed issues
        let issues = vec![
            RawChange::upsert(1000)
                .set("iid", Some(ColumnValue::Int64(1)))
                .set("title", Some(ColumnValue::String("Fix login bug".into())))
                .set(
                    "description",
                    Some(ColumnValue::String("Users can't login".into())),
                )
                .set("state_id", Some(ColumnValue::Int64(1))) // opened
                .set("project_id", Some(ColumnValue::Int64(10)))
                .set("author_id", Some(ColumnValue::Int64(100)))
                .set("created_at", Some(ColumnValue::String("2024-04-01".into())))
                .set("updated_at", Some(ColumnValue::String("2024-04-02".into()))),
            RawChange::upsert(1001)
                .set("iid", Some(ColumnValue::Int64(2)))
                .set("title", Some(ColumnValue::String("Add dark mode".into())))
                .set(
                    "description",
                    Some(ColumnValue::String("Implement dark theme".into())),
                )
                .set("state_id", Some(ColumnValue::Int64(2))) // closed
                .set("project_id", Some(ColumnValue::Int64(11)))
                .set("author_id", Some(ColumnValue::Int64(100)))
                .set("created_at", Some(ColumnValue::String("2024-04-03".into())))
                .set("updated_at", Some(ColumnValue::String("2024-04-04".into())))
                .set("closed_at", Some(ColumnValue::String("2024-04-05".into()))),
        ];
        writer.apply_changes(TableKind::Issues, issues).await?;

        // Seed issue assignees
        let issue_assignees = vec![RawChange::upsert(1000)
            .with_composite_key("issue_id", 1000)
            .with_composite_key("user_id", 100)
            .set("namespace_id", Some(ColumnValue::Int64(0)))];
        writer
            .apply_changes(TableKind::IssueAssignees, issue_assignees)
            .await?;

        // Seed merge requests
        let merge_requests = vec![RawChange::upsert(2000)
            .set("iid", Some(ColumnValue::Int64(1)))
            .set("title", Some(ColumnValue::String("Fix login".into())))
            .set("description", Some(ColumnValue::String("Fixes #1".into())))
            .set("state_id", Some(ColumnValue::Int64(3))) // merged
            .set("target_project_id", Some(ColumnValue::Int64(10)))
            .set("source_project_id", Some(ColumnValue::Int64(10)))
            .set("author_id", Some(ColumnValue::Int64(100)))
            .set("created_at", Some(ColumnValue::String("2024-05-01".into())))
            .set("updated_at", Some(ColumnValue::String("2024-05-02".into())))
            .set("merged_at", Some(ColumnValue::String("2024-05-03".into())))];
        writer
            .apply_changes(TableKind::MergeRequests, merge_requests)
            .await?;

        // Seed MR assignees
        let mr_assignees = vec![RawChange::upsert(1)
            .set("merge_request_id", Some(ColumnValue::Int64(2000)))
            .set("user_id", Some(ColumnValue::Int64(100)))
            .set("state", Some(ColumnValue::Int64(0)))
            .set("created_at", Some(ColumnValue::String("2024-05-01".into())))];
        writer
            .apply_changes(TableKind::MergeRequestAssignees, mr_assignees)
            .await?;

        let mr_reviewers = vec![RawChange::upsert(1)
            .set("merge_request_id", Some(ColumnValue::Int64(2000)))
            .set("user_id", Some(ColumnValue::Int64(100)))
            .set("state", Some(ColumnValue::Int64(3))) // approved
            .set("created_at", Some(ColumnValue::String("2024-05-02".into())))
            .set("updated_at", Some(ColumnValue::String("2024-05-03".into())))];
        writer
            .apply_changes(TableKind::MergeRequestReviewers, mr_reviewers)
            .await?;

        // Seed issue links
        let issue_links = vec![RawChange::upsert(1)
            .set("source_id", Some(ColumnValue::Int64(1000)))
            .set("target_id", Some(ColumnValue::Int64(1001)))
            .set("link_type", Some(ColumnValue::Int64(0))) // relates_to
            .set("created_at", Some(ColumnValue::String("2024-04-06".into())))];
        writer
            .apply_changes(TableKind::IssueLinks, issue_links)
            .await?;

        // Seed MR closes issues
        let mr_closes_issues = vec![RawChange::upsert(1)
            .set("merge_request_id", Some(ColumnValue::Int64(2000)))
            .set("issue_id", Some(ColumnValue::Int64(1000)))
            .set("project_id", Some(ColumnValue::Int64(10)))
            .set("from_mr_description", Some(ColumnValue::Boolean(true)))];
        writer
            .apply_changes(TableKind::MergeRequestsClosingIssues, mr_closes_issues)
            .await?;

        // Seed epics and relationships
        let epics = vec![
            RawChange::upsert(4000)
                .set("iid", Some(ColumnValue::Int64(1)))
                .set("title", Some(ColumnValue::String("Parent Epic".into())))
                .set(
                    "description",
                    Some(ColumnValue::String("Top level epic".into())),
                )
                .set("state_id", Some(ColumnValue::Int64(1)))
                .set("group_id", Some(ColumnValue::Int64(1)))
                .set("author_id", Some(ColumnValue::Int64(100)))
                .set("assignee_id", Some(ColumnValue::Int64(100)))
                .set("confidential", Some(ColumnValue::Boolean(false)))
                .set("color", Some(ColumnValue::String("#1068bf".into())))
                .set("start_date", Some(ColumnValue::String("2024-06-01".into())))
                .set("end_date", Some(ColumnValue::String("2024-06-30".into())))
                .set("created_at", Some(ColumnValue::String("2024-06-01".into())))
                .set("updated_at", Some(ColumnValue::String("2024-06-02".into()))),
            RawChange::upsert(4001)
                .set("iid", Some(ColumnValue::Int64(2)))
                .set("title", Some(ColumnValue::String("Child Epic".into())))
                .set(
                    "description",
                    Some(ColumnValue::String("Nested epic work".into())),
                )
                .set("state_id", Some(ColumnValue::Int64(2)))
                .set("group_id", Some(ColumnValue::Int64(1)))
                .set("author_id", Some(ColumnValue::Int64(100)))
                .set("assignee_id", Some(ColumnValue::Int64(100)))
                .set("parent_id", Some(ColumnValue::Int64(4000)))
                .set("confidential", Some(ColumnValue::Boolean(false)))
                .set("color", Some(ColumnValue::String("#004080".into())))
                .set("start_date", Some(ColumnValue::String("2024-06-05".into())))
                .set("end_date", Some(ColumnValue::String("2024-07-05".into())))
                .set("created_at", Some(ColumnValue::String("2024-06-05".into())))
                .set("updated_at", Some(ColumnValue::String("2024-06-06".into())))
                .set("closed_at", Some(ColumnValue::String("2024-06-20".into()))),
        ];
        writer.apply_changes(TableKind::Epics, epics).await?;

        let epic_issues = vec![RawChange::upsert(1)
            .set("epic_id", Some(ColumnValue::Int64(4000)))
            .set("issue_id", Some(ColumnValue::Int64(1000)))
            .set("relative_position", Some(ColumnValue::Int64(100)))
            .set("namespace_id", Some(ColumnValue::Int64(1)))];
        writer
            .apply_changes(TableKind::EpicIssues, epic_issues)
            .await?;

        let related_epics = vec![RawChange::upsert(1)
            .set("source_id", Some(ColumnValue::Int64(4000)))
            .set("target_id", Some(ColumnValue::Int64(4001)))
            .set("link_type", Some(ColumnValue::Int64(0)))
            .set("group_id", Some(ColumnValue::Int64(1)))
            .set("created_at", Some(ColumnValue::String("2024-06-07".into())))
            .set("updated_at", Some(ColumnValue::String("2024-06-08".into())))];
        writer
            .apply_changes(TableKind::RelatedEpicLinks, related_epics)
            .await?;

        // Seed notes (comments on issues and MRs)
        let notes = vec![
            // Note on issue 1000
            RawChange::upsert(3000)
                .set(
                    "note",
                    Some(ColumnValue::String("This is a comment on the issue".into())),
                )
                .set("noteable_type", Some(ColumnValue::String("Issue".into())))
                .set("noteable_id", Some(ColumnValue::Int64(1000)))
                .set("author_id", Some(ColumnValue::Int64(100)))
                .set("project_id", Some(ColumnValue::Int64(10)))
                .set("namespace_id", Some(ColumnValue::Int64(1)))
                .set("system", Some(ColumnValue::Boolean(false)))
                .set("confidential", Some(ColumnValue::Boolean(false)))
                .set("internal", Some(ColumnValue::Boolean(false)))
                .set("created_at", Some(ColumnValue::String("2024-06-01".into())))
                .set("updated_at", Some(ColumnValue::String("2024-06-02".into()))),
            // Note on MR 2000
            RawChange::upsert(3001)
                .set(
                    "note",
                    Some(ColumnValue::String("This looks good to me".into())),
                )
                .set(
                    "noteable_type",
                    Some(ColumnValue::String("MergeRequest".into())),
                )
                .set("noteable_id", Some(ColumnValue::Int64(2000)))
                .set("author_id", Some(ColumnValue::Int64(100)))
                .set("project_id", Some(ColumnValue::Int64(10)))
                .set("namespace_id", Some(ColumnValue::Int64(1)))
                .set("system", Some(ColumnValue::Boolean(false)))
                .set("confidential", Some(ColumnValue::Boolean(false)))
                .set("internal", Some(ColumnValue::Boolean(false)))
                .set("created_at", Some(ColumnValue::String("2024-06-03".into())))
                .set("updated_at", Some(ColumnValue::String("2024-06-04".into()))),
        ];
        writer.apply_changes(TableKind::Notes, notes).await?;

        Ok(())
    }

    fn assert_groups(result: &GroupIndexData) -> Result<()> {
        let batches = read_parquet(&result.groups_path)?;
        let mut ids = Vec::new();
        for batch in &batches {
            ids.extend(as_int64_array(batch, "group_id"));
        }
        assert_eq!(ids, vec![Some(1), Some(2)]);
        Ok(())
    }

    fn assert_group_relationships(result: &GroupIndexData) -> Result<()> {
        let batches = read_parquet(&result.group_relationships_path)?;
        let mut edges = Vec::new();
        for batch in &batches {
            let sources = as_int64_array(batch, "source_id");
            let targets = as_int64_array(batch, "target_id");
            edges.extend(sources.into_iter().zip(targets));
        }
        assert_eq!(edges, vec![(Some(1), Some(2))]);
        Ok(())
    }

    fn assert_projects(result: &GroupIndexData) -> Result<()> {
        let batches = read_parquet(&result.projects_path)?;
        let mut ids = Vec::new();
        for batch in &batches {
            ids.extend(as_int64_array(batch, "id"));
        }
        assert_eq!(ids, vec![Some(10), Some(11)]);
        Ok(())
    }

    fn assert_project_relationships(result: &GroupIndexData) -> Result<()> {
        let batches = read_parquet(&result.project_relationships_path)?;
        let mut edges = Vec::new();
        for batch in &batches {
            let sources = as_int64_array(batch, "source_id");
            let targets = as_int64_array(batch, "target_id");
            edges.extend(sources.into_iter().zip(targets));
        }
        assert_eq!(edges, vec![(Some(10), Some(1)), (Some(11), Some(2))]);
        Ok(())
    }

    fn assert_issues(result: &GroupIndexData) -> Result<()> {
        let batches = read_parquet(&result.issues_path)?;
        let mut ids = Vec::new();
        for batch in &batches {
            ids.extend(as_int64_array(batch, "id"));
        }
        assert_eq!(ids, vec![Some(1000), Some(1001)]);
        Ok(())
    }

    fn assert_issue_descriptions(result: &GroupIndexData) -> Result<()> {
        let batches = read_parquet(&result.issue_descriptions_path)?;
        let mut issue_ids = Vec::new();
        for batch in &batches {
            issue_ids.extend(as_int64_array(batch, "issue_id"));
        }
        // Each issue should have a description node
        assert_eq!(issue_ids, vec![Some(1000), Some(1001)]);
        Ok(())
    }

    fn assert_issue_notes(result: &GroupIndexData) -> Result<()> {
        let batches = read_parquet(&result.issue_notes_path)?;
        let mut note_ids = Vec::new();
        for batch in &batches {
            note_ids.extend(as_int64_array(batch, "id"));
        }
        // Should have one note on issue 1000
        assert_eq!(note_ids, vec![Some(3000)]);
        Ok(())
    }

    fn assert_issue_relationships(result: &GroupIndexData) -> Result<()> {
        // Assert issue authors
        let batches = read_parquet(&result.issue_authors_path)?;
        let mut author_edges = Vec::new();
        for batch in &batches {
            let sources = as_int64_array(batch, "source_id");
            let targets = as_int64_array(batch, "target_id");
            author_edges.extend(sources.into_iter().zip(targets));
        }
        assert_eq!(author_edges.len(), 2); // Both issues authored by user 100

        // Assert issue assignees
        let batches = read_parquet(&result.issue_assignees_path)?;
        let mut assignee_edges = Vec::new();
        for batch in &batches {
            let sources = as_int64_array(batch, "source_id");
            let targets = as_int64_array(batch, "target_id");
            assignee_edges.extend(sources.into_iter().zip(targets));
        }
        assert_eq!(assignee_edges, vec![(Some(100), Some(1000))]); // User 100 assigned to issue 1000

        // Assert issue->project relationships
        let batches = read_parquet(&result.issue_project_path)?;
        let mut project_edges = Vec::new();
        for batch in &batches {
            let sources = as_int64_array(batch, "source_id");
            let targets = as_int64_array(batch, "target_id");
            project_edges.extend(sources.into_iter().zip(targets));
        }
        assert_eq!(
            project_edges,
            vec![(Some(1000), Some(10)), (Some(1001), Some(11))]
        );

        // Assert issue links
        let batches = read_parquet(&result.issue_links_path)?;
        let mut link_edges = Vec::new();
        for batch in &batches {
            let sources = as_int64_array(batch, "source_id");
            let targets = as_int64_array(batch, "target_id");
            link_edges.extend(sources.into_iter().zip(targets));
        }
        assert_eq!(link_edges, vec![(Some(1000), Some(1001))]);

        Ok(())
    }

    fn assert_merge_requests(result: &GroupIndexData) -> Result<()> {
        let batches = read_parquet(&result.merge_requests_path)?;
        let mut ids = Vec::new();
        for batch in &batches {
            ids.extend(as_int64_array(batch, "id"));
        }
        assert_eq!(ids, vec![Some(2000)]);
        Ok(())
    }

    fn assert_mr_descriptions(result: &GroupIndexData) -> Result<()> {
        let batches = read_parquet(&result.mr_descriptions_path)?;
        let mut mr_ids = Vec::new();
        for batch in &batches {
            mr_ids.extend(as_int64_array(batch, "merge_request_id"));
        }
        // Each MR should have a description node
        assert_eq!(mr_ids, vec![Some(2000)]);
        Ok(())
    }

    fn assert_mr_notes(result: &GroupIndexData) -> Result<()> {
        let batches = read_parquet(&result.mr_notes_path)?;
        let mut note_ids = Vec::new();
        for batch in &batches {
            note_ids.extend(as_int64_array(batch, "id"));
        }
        // Should have one note on MR 2000
        assert_eq!(note_ids, vec![Some(3001)]);
        Ok(())
    }

    fn assert_mr_relationships(result: &GroupIndexData) -> Result<()> {
        // Assert MR authors
        let batches = read_parquet(&result.mr_authors_path)?;
        let mut author_edges = Vec::new();
        for batch in &batches {
            let sources = as_int64_array(batch, "source_id");
            let targets = as_int64_array(batch, "target_id");
            author_edges.extend(sources.into_iter().zip(targets));
        }
        assert_eq!(author_edges, vec![(Some(100), Some(2000))]);

        // Assert MR assignees
        let batches = read_parquet(&result.mr_assignees_path)?;
        let mut assignee_edges = Vec::new();
        for batch in &batches {
            let sources = as_int64_array(batch, "source_id");
            let targets = as_int64_array(batch, "target_id");
            assignee_edges.extend(sources.into_iter().zip(targets));
        }
        assert_eq!(assignee_edges, vec![(Some(100), Some(2000))]); // User 100 assigned to MR 2000

        // Assert MR reviewers with state mapping applied
        let batches = read_parquet(&result.mr_reviewers_path)?;
        let mut reviewer_edges = Vec::new();
        for batch in &batches {
            let sources = as_int64_array(batch, "source_id");
            let targets = as_int64_array(batch, "target_id");
            let states = read_string_column(batch, "state");
            reviewer_edges.extend(
                sources
                    .into_iter()
                    .zip(targets.into_iter())
                    .zip(states.into_iter())
                    .map(|((src, tgt), state)| (src, tgt, state)),
            );
        }
        assert_eq!(
            reviewer_edges,
            vec![(Some(100), Some(2000), Some("approved".into()))]
        );

        // Assert MR->project relationships
        let batches = read_parquet(&result.mr_project_path)?;
        let mut project_edges = Vec::new();
        for batch in &batches {
            let sources = as_int64_array(batch, "source_id");
            let targets = as_int64_array(batch, "target_id");
            project_edges.extend(sources.into_iter().zip(targets));
        }
        assert_eq!(project_edges, vec![(Some(2000), Some(10))]);

        // Assert MR closes issue
        let batches = read_parquet(&result.mr_closes_issues_path)?;
        let mut closes_edges = Vec::new();
        for batch in &batches {
            let sources = as_int64_array(batch, "source_id");
            let targets = as_int64_array(batch, "target_id");
            closes_edges.extend(sources.into_iter().zip(targets));
        }
        assert_eq!(closes_edges, vec![(Some(2000), Some(1000))]);

        Ok(())
    }

    fn assert_kuzu_import(database_path: PathBuf, export: &GroupIndexData) -> Result<()> {
        let path = database_path
            .to_str()
            .context("kuzu database path is not valid UTF-8")?;

        let kuzu = KuzuDatabase::new();
        let database = kuzu
            .get_or_create_database(path, None)
            .ok_or_else(|| anyhow!("failed to open kuzu database for assertions"))?;
        let connection = KuzuConnection::new(database.as_ref())?;

        // Count nodes
        let group_count = query_single_int(&connection, "MATCH (g:gl_group) RETURN COUNT(*)")?;
        let project_count = query_single_int(&connection, "MATCH (p:gl_project) RETURN COUNT(*)")?;
        assert_eq!(group_count, 2);
        assert_eq!(project_count, 2);

        // Verify group hierarchy edge
        let hierarchy = query_pairs(
            &connection,
            "MATCH (parent:gl_group)-[:PARENT_GROUP]->(child:gl_group) \
             RETURN parent.group_id, child.group_id ORDER BY parent.group_id, child.group_id",
        )?;
        assert_eq!(hierarchy, vec![(1, 2)]);

        // Verify project to group edges
        let project_edges = query_pairs(
            &connection,
            "MATCH (p:gl_project)-[:PROJECT_TO_GROUP]->(g:gl_group) \
             RETURN p.id, g.group_id ORDER BY p.id, g.group_id",
        )?;
        assert_eq!(project_edges, vec![(10, 1), (11, 2)]);

        // Count issue and MR nodes
        let issue_count = query_single_int(&connection, "MATCH (i:gl_issue) RETURN COUNT(*)")?;
        let mr_count = query_single_int(&connection, "MATCH (m:gl_mr) RETURN COUNT(*)")?;
        assert_eq!(issue_count, 2);
        assert_eq!(mr_count, 1);

        // Verify issue author relationships
        let issue_authors = query_pairs(
            &connection,
            "MATCH (u:gl_user)-[:AUTHORED_ISSUE]->(i:gl_issue) \
             RETURN u.id, i.id ORDER BY u.id, i.id",
        )?;
        assert_eq!(issue_authors.len(), 2); // User 100 authored both issues

        // Verify issue assignee relationships
        let issue_assignees = query_pairs(
            &connection,
            "MATCH (u:gl_user)-[:ASSIGNED_TO_ISSUE]->(i:gl_issue) \
             RETURN u.id, i.id ORDER BY u.id, i.id",
        )?;
        // Only issue 1000 has an assignee
        assert_eq!(issue_assignees, vec![(100, 1000)]);

        // Verify issue->project relationships
        let issue_projects = query_pairs(
            &connection,
            "MATCH (i:gl_issue)-[:ISSUE_IN_PROJECT]->(p:gl_project) \
             RETURN i.id, p.id ORDER BY i.id, p.id",
        )?;
        assert_eq!(issue_projects, vec![(1000, 10), (1001, 11)]);

        // Verify issue links
        let issue_links = query_pairs(
            &connection,
            "MATCH (i1:gl_issue)-[:LINKED_TO]->(i2:gl_issue) \
             RETURN i1.id, i2.id ORDER BY i1.id, i2.id",
        )?;
        assert_eq!(issue_links, vec![(1000, 1001)]);

        // Verify MR author relationships
        let mr_authors = query_pairs(
            &connection,
            "MATCH (u:gl_user)-[:AUTHORED_MR]->(m:gl_mr) \
             RETURN u.id, m.id ORDER BY u.id, m.id",
        )?;
        assert_eq!(mr_authors, vec![(100, 2000)]);

        // Verify MR assignee relationships
        let mr_assignees = query_pairs(
            &connection,
            "MATCH (u:gl_user)-[:ASSIGNED_TO_MR]->(m:gl_mr) \
             RETURN u.id, m.id ORDER BY u.id, m.id",
        )?;
        assert_eq!(mr_assignees, vec![(100, 2000)]);

        // Verify MR->project relationships
        let mr_projects = query_pairs(
            &connection,
            "MATCH (m:gl_mr)-[:MR_TO_PROJECT]->(p:gl_project) \
             RETURN m.id, p.id ORDER BY m.id, p.id",
        )?;
        assert_eq!(mr_projects, vec![(2000, 10)]);

        // Verify MR closes issue relationships
        let mr_closes = query_pairs(
            &connection,
            "MATCH (m:gl_mr)-[:CLOSES]->(i:gl_issue) \
             RETURN m.id, i.id ORDER BY m.id, i.id",
        )?;
        assert_eq!(mr_closes, vec![(2000, 1000)]);

        // Ensure parquet and kuzu totals match to guard against partial imports
        let parquet_group_rows = count_parquet_rows(&export.groups_path)?;
        let parquet_issue_rows = count_parquet_rows(&export.issues_path)?;
        let parquet_mr_rows = count_parquet_rows(&export.merge_requests_path)?;
        assert_eq!(parquet_group_rows as i64, group_count);
        assert_eq!(parquet_issue_rows as i64, issue_count);
        assert_eq!(parquet_mr_rows as i64, mr_count);

        Ok(())
    }

    fn query_single_int(connection: &KuzuConnection, query: &str) -> Result<i64> {
        let mut result = connection.query(query).map_err(|err| anyhow!(err))?;
        let row = result
            .next()
            .context("expected at least one row from query")?;
        let value = row.into_iter().next().context("expected a column in row")?;
        value_to_i64(value)
    }

    fn query_pairs(connection: &KuzuConnection, query: &str) -> Result<Vec<(i64, i64)>> {
        let mut result = connection.query(query).map_err(|err| anyhow!(err))?;
        let mut pairs = Vec::new();
        while let Some(row) = result.next() {
            let mut iter = row.into_iter();
            let first = iter.next().context("expected first column")?;
            let second = iter.next().context("expected second column")?;
            pairs.push((value_to_i64(first)?, value_to_i64(second)?));
        }
        Ok(pairs)
    }

    fn value_to_i64(value: Value) -> Result<i64> {
        match value {
            Value::Int64(v) => Ok(v),
            Value::Int32(v) => Ok(v as i64),
            Value::UInt64(v) => Ok(v as i64),
            Value::UInt32(v) => Ok(v as i64),
            other => Err(anyhow!("Unexpected value type: {:?}", other)),
        }
    }

    fn count_parquet_rows(path: &Path) -> Result<usize> {
        let batches = read_parquet(path)?;
        Ok(batches.iter().map(|batch| batch.num_rows()).sum())
    }

    fn read_parquet(path: &Path) -> Result<Vec<RecordBatch>> {
        let file = File::open(path)?;
        let builder = ParquetRecordBatchReaderBuilder::try_new(file)?;
        let reader = builder.build()?;
        let batches: std::result::Result<Vec<RecordBatch>, arrow::error::ArrowError> =
            reader.collect();
        Ok(batches?)
    }

    fn as_int64_array(batch: &RecordBatch, column: &str) -> Vec<Option<i64>> {
        let index = batch.schema().index_of(column).unwrap();
        let array = batch.column(index);
        let array = array.as_any().downcast_ref::<Int64Array>().unwrap();
        (0..array.len())
            .map(|i| {
                if array.is_null(i) {
                    None
                } else {
                    Some(array.value(i))
                }
            })
            .collect()
    }

    fn read_string_column(batch: &RecordBatch, column: &str) -> Vec<Option<String>> {
        let index = batch.schema().index_of(column).unwrap();
        let array = batch.column(index);
        let array = array.as_any().downcast_ref::<StringArray>().unwrap();
        (0..array.len())
            .map(|i| {
                if array.is_null(i) {
                    None
                } else {
                    Some(array.value(i).to_string())
                }
            })
            .collect()
    }
}
