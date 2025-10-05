use anyhow::{Context, Result};
use deltalake::arrow::array::{
    ArrayRef, BooleanArray, Int16Array, Int64Array, RecordBatch, StringArray,
};
use deltalake::arrow::datatypes::{DataType, Field, Schema};
use deltalake::datafusion::prelude::SessionContext;
use deltalake::kernel::{DataType as DeltaDataType, PrimitiveType, StructField};
use deltalake::operations::create::CreateBuilder;
use deltalake::{DeltaOps, DeltaTable, DeltaTableBuilder};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use tracing::{debug, info};

use super::events::*;

pub struct DeltaLakeWriter {
    delta_root: PathBuf,
}

impl DeltaLakeWriter {
    pub fn new(delta_root: PathBuf) -> Self {
        Self { delta_root }
    }

    pub async fn write_users(&self, users: Vec<UserEvent>) -> Result<()> {
        if users.is_empty() {
            return Ok(());
        }

        info!(count = users.len(), "Writing users to Delta Lake");

        let table_path = self.delta_root.join("users");

        let ids: Vec<i64> = users.iter().map(|u| u.id).collect();
        let usernames: Vec<Option<String>> = users.iter().map(|u| u.username.clone()).collect();
        let names: Vec<Option<String>> = users.iter().map(|u| u.name.clone()).collect();
        let emails: Vec<Option<String>> = users.iter().map(|u| u.email.clone()).collect();
        let states: Vec<Option<String>> = users.iter().map(|u| u.state.clone()).collect();
        let admins: Vec<bool> = users.iter().map(|u| u.admin).collect();
        let org_ids: Vec<Option<i64>> = users.iter().map(|u| u.organization_id).collect();
        let created_ats: Vec<Option<String>> = users.iter().map(|u| u.created_at.clone()).collect();
        let updated_ats: Vec<Option<String>> = users.iter().map(|u| u.updated_at.clone()).collect();

        let schema = Arc::new(Schema::new(vec![
            Field::new("id", DataType::Int64, false),
            Field::new("username", DataType::Utf8, true),
            Field::new("name", DataType::Utf8, true),
            Field::new("email", DataType::Utf8, true),
            Field::new("state", DataType::Utf8, true),
            Field::new("admin", DataType::Boolean, false),
            Field::new("organization_id", DataType::Int64, true),
            Field::new("created_at", DataType::Utf8, true),
            Field::new("updated_at", DataType::Utf8, true),
        ]));

        let batch = RecordBatch::try_new(
            schema,
            vec![
                Arc::new(Int64Array::from(ids)) as ArrayRef,
                Arc::new(StringArray::from(usernames)) as ArrayRef,
                Arc::new(StringArray::from(names)) as ArrayRef,
                Arc::new(StringArray::from(emails)) as ArrayRef,
                Arc::new(StringArray::from(states)) as ArrayRef,
                Arc::new(BooleanArray::from(admins)) as ArrayRef,
                Arc::new(Int64Array::from(org_ids)) as ArrayRef,
                Arc::new(StringArray::from(created_ats)) as ArrayRef,
                Arc::new(StringArray::from(updated_ats)) as ArrayRef,
            ],
        )?;

        self.merge_to_delta(&table_path, batch, "id").await
    }

    pub async fn write_namespaces(&self, namespaces: Vec<NamespaceEvent>) -> Result<()> {
        if namespaces.is_empty() {
            return Ok(());
        }

        info!(count = namespaces.len(), "Writing namespaces to Delta Lake");

        let table_path = self.delta_root.join("namespaces");

        let ids: Vec<i64> = namespaces.iter().map(|n| n.id).collect();
        let names: Vec<String> = namespaces.iter().map(|n| n.name.clone()).collect();
        let paths: Vec<String> = namespaces.iter().map(|n| n.path.clone()).collect();
        let types: Vec<Option<String>> = namespaces
            .iter()
            .map(|n| n.namespace_type.clone())
            .collect();
        let parent_ids: Vec<Option<i64>> = namespaces.iter().map(|n| n.parent_id).collect();
        let org_ids: Vec<Option<i64>> = namespaces.iter().map(|n| n.organization_id).collect();
        let created_ats: Vec<Option<String>> =
            namespaces.iter().map(|n| n.created_at.clone()).collect();
        let updated_ats: Vec<Option<String>> =
            namespaces.iter().map(|n| n.updated_at.clone()).collect();

        let schema = Arc::new(Schema::new(vec![
            Field::new("id", DataType::Int64, false),
            Field::new("name", DataType::Utf8, false),
            Field::new("path", DataType::Utf8, false),
            Field::new("type", DataType::Utf8, true),
            Field::new("parent_id", DataType::Int64, true),
            Field::new("organization_id", DataType::Int64, true),
            Field::new("created_at", DataType::Utf8, true),
            Field::new("updated_at", DataType::Utf8, true),
        ]));

        let batch = RecordBatch::try_new(
            schema,
            vec![
                Arc::new(Int64Array::from(ids)) as ArrayRef,
                Arc::new(StringArray::from(names)) as ArrayRef,
                Arc::new(StringArray::from(paths)) as ArrayRef,
                Arc::new(StringArray::from(types)) as ArrayRef,
                Arc::new(Int64Array::from(parent_ids)) as ArrayRef,
                Arc::new(Int64Array::from(org_ids)) as ArrayRef,
                Arc::new(StringArray::from(created_ats)) as ArrayRef,
                Arc::new(StringArray::from(updated_ats)) as ArrayRef,
            ],
        )?;

        self.merge_to_delta(&table_path, batch, "id").await
    }

    pub async fn write_projects(&self, projects: Vec<ProjectEvent>) -> Result<()> {
        if projects.is_empty() {
            return Ok(());
        }

        info!(count = projects.len(), "Writing projects to Delta Lake");

        let table_path = self.delta_root.join("projects");

        let ids: Vec<i64> = projects.iter().map(|p| p.id).collect();
        let names: Vec<String> = projects.iter().map(|p| p.name.clone()).collect();
        let paths: Vec<Option<String>> = projects.iter().map(|p| p.path.clone()).collect();
        let namespace_ids: Vec<i64> = projects.iter().map(|p| p.namespace_id).collect();
        let visibility_levels: Vec<Option<i16>> =
            projects.iter().map(|p| p.visibility_level).collect();
        let descriptions: Vec<Option<String>> =
            projects.iter().map(|p| p.description.clone()).collect();
        let created_ats: Vec<Option<String>> =
            projects.iter().map(|p| p.created_at.clone()).collect();
        let updated_ats: Vec<Option<String>> =
            projects.iter().map(|p| p.updated_at.clone()).collect();

        let schema = Arc::new(Schema::new(vec![
            Field::new("id", DataType::Int64, false),
            Field::new("name", DataType::Utf8, false),
            Field::new("path", DataType::Utf8, true),
            Field::new("namespace_id", DataType::Int64, false),
            Field::new("visibility_level", DataType::Int16, true),
            Field::new("description", DataType::Utf8, true),
            Field::new("created_at", DataType::Utf8, true),
            Field::new("updated_at", DataType::Utf8, true),
        ]));

        let batch = RecordBatch::try_new(
            schema,
            vec![
                Arc::new(Int64Array::from(ids)) as ArrayRef,
                Arc::new(StringArray::from(names)) as ArrayRef,
                Arc::new(StringArray::from(paths)) as ArrayRef,
                Arc::new(Int64Array::from(namespace_ids)) as ArrayRef,
                Arc::new(Int16Array::from(visibility_levels)) as ArrayRef,
                Arc::new(StringArray::from(descriptions)) as ArrayRef,
                Arc::new(StringArray::from(created_ats)) as ArrayRef,
                Arc::new(StringArray::from(updated_ats)) as ArrayRef,
            ],
        )?;

        self.merge_to_delta(&table_path, batch, "id").await
    }

    pub async fn write_issues(&self, issues: Vec<IssueEvent>) -> Result<()> {
        if issues.is_empty() {
            return Ok(());
        }

        info!(count = issues.len(), "Writing issues to Delta Lake");

        let table_path = self.delta_root.join("issues");

        let ids: Vec<i64> = issues.iter().map(|i| i.id).collect();
        let titles: Vec<String> = issues.iter().map(|i| i.title.clone()).collect();
        let descriptions: Vec<Option<String>> =
            issues.iter().map(|i| i.description.clone()).collect();
        let project_ids: Vec<Option<i64>> = issues.iter().map(|i| i.project_id).collect();
        let namespace_ids: Vec<i64> = issues.iter().map(|i| i.namespace_id).collect();
        let author_ids: Vec<Option<i64>> = issues.iter().map(|i| i.author_id).collect();
        let state_ids: Vec<i16> = issues.iter().map(|i| i.state_id).collect();
        let iids: Vec<Option<i64>> = issues.iter().map(|i| i.iid).collect();
        let confidentials: Vec<bool> = issues.iter().map(|i| i.confidential).collect();
        let created_ats: Vec<Option<String>> =
            issues.iter().map(|i| i.created_at.clone()).collect();
        let updated_ats: Vec<Option<String>> =
            issues.iter().map(|i| i.updated_at.clone()).collect();
        let closed_ats: Vec<Option<String>> =
            issues.iter().map(|i| i.closed_at.clone()).collect();
        let closed_by_ids: Vec<Option<i64>> = issues.iter().map(|i| i.closed_by_id).collect();

        let schema = Arc::new(Schema::new(vec![
            Field::new("id", DataType::Int64, false),
            Field::new("title", DataType::Utf8, false),
            Field::new("description", DataType::Utf8, true),
            Field::new("project_id", DataType::Int64, true),
            Field::new("namespace_id", DataType::Int64, false),
            Field::new("author_id", DataType::Int64, true),
            Field::new("state_id", DataType::Int16, false),
            Field::new("iid", DataType::Int64, true),
            Field::new("confidential", DataType::Boolean, false),
            Field::new("created_at", DataType::Utf8, true),
            Field::new("updated_at", DataType::Utf8, true),
            Field::new("closed_at", DataType::Utf8, true),
            Field::new("closed_by_id", DataType::Int64, true),
        ]));

        let batch = RecordBatch::try_new(
            schema,
            vec![
                Arc::new(Int64Array::from(ids)) as ArrayRef,
                Arc::new(StringArray::from(titles)) as ArrayRef,
                Arc::new(StringArray::from(descriptions)) as ArrayRef,
                Arc::new(Int64Array::from(project_ids)) as ArrayRef,
                Arc::new(Int64Array::from(namespace_ids)) as ArrayRef,
                Arc::new(Int64Array::from(author_ids)) as ArrayRef,
                Arc::new(Int16Array::from(state_ids)) as ArrayRef,
                Arc::new(Int64Array::from(iids)) as ArrayRef,
                Arc::new(BooleanArray::from(confidentials)) as ArrayRef,
                Arc::new(StringArray::from(created_ats)) as ArrayRef,
                Arc::new(StringArray::from(updated_ats)) as ArrayRef,
                Arc::new(StringArray::from(closed_ats)) as ArrayRef,
                Arc::new(Int64Array::from(closed_by_ids)) as ArrayRef,
            ],
        )?;

        self.merge_to_delta(&table_path, batch, "id").await
    }

    pub async fn delete_issues(&self, ids: Vec<i64>) -> Result<()> {
        if ids.is_empty() {
            return Ok(());
        }

        let table_path = self.delta_root.join("issues");
        self.delete_from_delta(&table_path, ids, "id").await
    }

    pub async fn write_merge_requests(&self, merge_requests: Vec<MergeRequestEvent>) -> Result<()> {
        if merge_requests.is_empty() {
            return Ok(());
        }

        info!(
            count = merge_requests.len(),
            "Writing merge requests to Delta Lake"
        );

        let table_path = self.delta_root.join("merge_requests");

        let ids: Vec<i64> = merge_requests.iter().map(|mr| mr.id).collect();
        let titles: Vec<String> = merge_requests.iter().map(|mr| mr.title.clone()).collect();
        let descriptions: Vec<Option<String>> = merge_requests
            .iter()
            .map(|mr| mr.description.clone())
            .collect();
        let target_project_ids: Vec<i64> = merge_requests
            .iter()
            .map(|mr| mr.target_project_id)
            .collect();
        let source_project_ids: Vec<Option<i64>> = merge_requests
            .iter()
            .map(|mr| mr.source_project_id)
            .collect();
        let author_ids: Vec<Option<i64>> = merge_requests.iter().map(|mr| mr.author_id).collect();
        let state_ids: Vec<i16> = merge_requests.iter().map(|mr| mr.state_id).collect();
        let iids: Vec<Option<i64>> = merge_requests
            .iter()
            .map(|mr| mr.iid)
            .collect();
        let drafts: Vec<bool> = merge_requests.iter().map(|mr| mr.draft).collect();
        let source_branches: Vec<String> = merge_requests
            .iter()
            .map(|mr| mr.source_branch.clone())
            .collect();
        let target_branches: Vec<String> = merge_requests
            .iter()
            .map(|mr| mr.target_branch.clone())
            .collect();
        let created_ats: Vec<Option<String>> = merge_requests
            .iter()
            .map(|mr| mr.created_at.clone())
            .collect();
        let updated_ats: Vec<Option<String>> = merge_requests
            .iter()
            .map(|mr| mr.updated_at.clone())
            .collect();
        let merged_ats: Vec<Option<String>> = merge_requests
            .iter()
            .map(|mr| mr.merged_at.clone())
            .collect();

        let schema = Arc::new(Schema::new(vec![
            Field::new("id", DataType::Int64, false),
            Field::new("title", DataType::Utf8, false),
            Field::new("description", DataType::Utf8, true),
            Field::new("target_project_id", DataType::Int64, false),
            Field::new("source_project_id", DataType::Int64, true),
            Field::new("author_id", DataType::Int64, true),
            Field::new("state_id", DataType::Int16, false),
            Field::new("iid", DataType::Int64, true),
            Field::new("draft", DataType::Boolean, false),
            Field::new("source_branch", DataType::Utf8, false),
            Field::new("target_branch", DataType::Utf8, false),
            Field::new("created_at", DataType::Utf8, true),
            Field::new("updated_at", DataType::Utf8, true),
            Field::new("merged_at", DataType::Utf8, true),
        ]));

        let batch = RecordBatch::try_new(
            schema,
            vec![
                Arc::new(Int64Array::from(ids)) as ArrayRef,
                Arc::new(StringArray::from(titles)) as ArrayRef,
                Arc::new(StringArray::from(descriptions)) as ArrayRef,
                Arc::new(Int64Array::from(target_project_ids)) as ArrayRef,
                Arc::new(Int64Array::from(source_project_ids)) as ArrayRef,
                Arc::new(Int64Array::from(author_ids)) as ArrayRef,
                Arc::new(Int16Array::from(state_ids)) as ArrayRef,
                Arc::new(Int64Array::from(iids)) as ArrayRef,
                Arc::new(BooleanArray::from(drafts)) as ArrayRef,
                Arc::new(StringArray::from(source_branches)) as ArrayRef,
                Arc::new(StringArray::from(target_branches)) as ArrayRef,
                Arc::new(StringArray::from(created_ats)) as ArrayRef,
                Arc::new(StringArray::from(updated_ats)) as ArrayRef,
                Arc::new(StringArray::from(merged_ats)) as ArrayRef,
            ],
        )?;

        self.merge_to_delta(&table_path, batch, "id").await
    }

    pub async fn write_mr_closes_issue(
        &self,
        links: Vec<MergeRequestClosesIssueEvent>,
    ) -> Result<()> {
        if links.is_empty() {
            return Ok(());
        }

        info!(
            count = links.len(),
            "Writing MR-closes-issue links to Delta Lake"
        );

        let table_path = self.delta_root.join("merge_requests_closing_issues");
        let schema = Arc::new(Schema::new(vec![
            Field::new("id", DataType::Int64, false),
            Field::new("merge_request_id", DataType::Int64, false),
            Field::new("issue_id", DataType::Int64, false),
            Field::new("project_id", DataType::Int64, false),
            Field::new("from_mr_description", DataType::Boolean, false),
            Field::new("created_at", DataType::Utf8, false),
        ]));

        let batch = RecordBatch::try_new(
            schema,
            vec![
                Arc::new(Int64Array::from(
                    links.iter().map(|l| l.id).collect::<Vec<_>>(),
                )) as ArrayRef,
                Arc::new(Int64Array::from(
                    links.iter().map(|l| l.merge_request_id).collect::<Vec<_>>(),
                )) as ArrayRef,
                Arc::new(Int64Array::from(
                    links.iter().map(|l| l.issue_id).collect::<Vec<_>>(),
                )) as ArrayRef,
                Arc::new(Int64Array::from(
                    links.iter().map(|l| l.project_id).collect::<Vec<_>>(),
                )) as ArrayRef,
                Arc::new(BooleanArray::from(
                    links
                        .iter()
                        .map(|l| l.from_mr_description)
                        .collect::<Vec<_>>(),
                )) as ArrayRef,
                Arc::new(StringArray::from(
                    links
                        .iter()
                        .map(|l| l.created_at.clone())
                        .collect::<Vec<_>>(),
                )) as ArrayRef,
            ],
        )?;

        self.merge_to_delta(&table_path, batch, "id").await
    }

    pub async fn write_issue_links(&self, links: Vec<IssueLinkEvent>) -> Result<()> {
        if links.is_empty() {
            return Ok(());
        }

        info!(count = links.len(), "Writing issue links to Delta Lake");

        let table_path = self.delta_root.join("issue_links");
        let schema = Arc::new(Schema::new(vec![
            Field::new("id", DataType::Int64, false),
            Field::new("source_id", DataType::Int64, false),
            Field::new("target_id", DataType::Int64, false),
            Field::new("link_type", DataType::Int16, false),
            Field::new("namespace_id", DataType::Int64, false),
            Field::new("created_at", DataType::Utf8, true),
        ]));

        let batch = RecordBatch::try_new(
            schema,
            vec![
                Arc::new(Int64Array::from(
                    links.iter().map(|l| l.id).collect::<Vec<_>>(),
                )) as ArrayRef,
                Arc::new(Int64Array::from(
                    links.iter().map(|l| l.source_id).collect::<Vec<_>>(),
                )) as ArrayRef,
                Arc::new(Int64Array::from(
                    links.iter().map(|l| l.target_id).collect::<Vec<_>>(),
                )) as ArrayRef,
                Arc::new(Int16Array::from(
                    links.iter().map(|l| l.link_type as i16).collect::<Vec<_>>(),
                )) as ArrayRef,
                Arc::new(Int64Array::from(
                    links.iter().map(|l| l.namespace_id).collect::<Vec<_>>(),
                )) as ArrayRef,
                Arc::new(StringArray::from(
                    links
                        .iter()
                        .map(|l| l.created_at.clone())
                        .collect::<Vec<_>>(),
                )) as ArrayRef,
            ],
        )?;

        self.merge_to_delta(&table_path, batch, "id").await
    }

    pub async fn write_notes(&self, notes: Vec<NoteEvent>) -> Result<()> {
        if notes.is_empty() {
            return Ok(());
        }

        info!(count = notes.len(), "Writing notes to Delta Lake");

        let table_path = self.delta_root.join("notes");
        let schema = Arc::new(Schema::new(vec![
            Field::new("id", DataType::Int64, false),
            Field::new("note", DataType::Utf8, true),
            Field::new("noteable_type", DataType::Utf8, true),
            Field::new("noteable_id", DataType::Int64, true),
            Field::new("author_id", DataType::Int64, true),
            Field::new("project_id", DataType::Int64, true),
            Field::new("namespace_id", DataType::Int64, true),
            Field::new("system", DataType::Boolean, false),
            Field::new("confidential", DataType::Boolean, false),
            Field::new("internal", DataType::Boolean, false),
            Field::new("created_at", DataType::Utf8, true),
            Field::new("updated_at", DataType::Utf8, true),
        ]));

        let batch = RecordBatch::try_new(
            schema,
            vec![
                Arc::new(Int64Array::from(
                    notes.iter().map(|n| n.id).collect::<Vec<_>>(),
                )) as ArrayRef,
                Arc::new(StringArray::from(
                    notes.iter().map(|n| n.note.clone()).collect::<Vec<_>>(),
                )) as ArrayRef,
                Arc::new(StringArray::from(
                    notes
                        .iter()
                        .map(|n| n.noteable_type.clone())
                        .collect::<Vec<_>>(),
                )) as ArrayRef,
                Arc::new(Int64Array::from(
                    notes.iter().map(|n| n.noteable_id).collect::<Vec<_>>(),
                )) as ArrayRef,
                Arc::new(Int64Array::from(
                    notes.iter().map(|n| n.author_id).collect::<Vec<_>>(),
                )) as ArrayRef,
                Arc::new(Int64Array::from(
                    notes.iter().map(|n| n.project_id).collect::<Vec<_>>(),
                )) as ArrayRef,
                Arc::new(Int64Array::from(
                    notes.iter().map(|n| n.namespace_id).collect::<Vec<_>>(),
                )) as ArrayRef,
                Arc::new(BooleanArray::from(
                    notes.iter().map(|n| n.system).collect::<Vec<_>>(),
                )) as ArrayRef,
                Arc::new(BooleanArray::from(
                    notes.iter().map(|n| n.confidential).collect::<Vec<_>>(),
                )) as ArrayRef,
                Arc::new(BooleanArray::from(
                    notes.iter().map(|n| n.internal).collect::<Vec<_>>(),
                )) as ArrayRef,
                Arc::new(StringArray::from(
                    notes
                        .iter()
                        .map(|n| n.created_at.clone())
                        .collect::<Vec<_>>(),
                )) as ArrayRef,
                Arc::new(StringArray::from(
                    notes
                        .iter()
                        .map(|n| n.updated_at.clone())
                        .collect::<Vec<_>>(),
                )) as ArrayRef,
            ],
        )?;

        self.merge_to_delta(&table_path, batch, "id").await
    }

    pub async fn delete_notes(&self, ids: Vec<i64>) -> Result<()> {
        if ids.is_empty() {
            return Ok(());
        }

        let table_path = self.delta_root.join("notes");
        self.delete_from_delta(&table_path, ids, "id").await
    }

    async fn merge_to_delta(
        &self,
        table_path: &Path,
        source_batch: RecordBatch,
        primary_key: &str,
    ) -> Result<()> {
        let path_str = table_path.to_string_lossy().to_string();

        let table = match DeltaTableBuilder::from_uri(&path_str).load().await {
            Ok(t) => t,
            Err(_) => {
                info!(path = %path_str, "Creating new Delta table");
                self.create_delta_table(&path_str, &source_batch).await?
            }
        };

        let ctx = SessionContext::new();
        let source_data = ctx.read_batch(source_batch.clone())?;

        let predicate = format!("target.{} = source.{}", primary_key, primary_key);
        debug!(predicate = %predicate, "Merging with predicate");

        let schema_fields = source_batch.schema().fields().clone();

        DeltaOps(table)
            .merge(source_data, predicate)
            .with_source_alias("source")
            .with_target_alias("target")
            .when_matched_update(|mut update| {
                for field in schema_fields.iter() {
                    update =
                        update.update(field.name().as_str(), format!("source.{}", field.name()));
                }
                update
            })?
            .when_not_matched_insert(|mut insert| {
                for field in schema_fields.iter() {
                    insert = insert.set(field.name().as_str(), format!("source.{}", field.name()));
                }
                insert
            })?
            .await
            .context("Failed to merge into Delta table")?;

        info!(
            path = %path_str,
            primary_key = %primary_key,
            "Merged data to Delta table"
        );

        Ok(())
    }

    async fn delete_from_delta(
        &self,
        table_path: &Path,
        ids: Vec<i64>,
        primary_key: &str,
    ) -> Result<()> {
        let path_str = table_path.to_string_lossy().to_string();

        let table = match DeltaTableBuilder::from_uri(&path_str).load().await {
            Ok(t) => t,
            Err(_) => {
                debug!(path = %path_str, "Table doesn't exist, skipping delete");
                return Ok(());
            }
        };

        let id_list = ids
            .iter()
            .map(|id| id.to_string())
            .collect::<Vec<_>>()
            .join(", ");

        let predicate = format!("{} IN ({})", primary_key, id_list);
        debug!(predicate = %predicate, count = ids.len(), "Deleting rows");

        DeltaOps(table)
            .delete()
            .with_predicate(predicate)
            .await
            .context("Failed to delete from Delta table")?;

        info!(
            path = %path_str,
            count = ids.len(),
            "Deleted rows from Delta table"
        );

        Ok(())
    }

    async fn create_delta_table(
        &self,
        path: &str,
        sample_batch: &RecordBatch,
    ) -> Result<DeltaTable> {
        let schema = sample_batch.schema();
        let fields: Vec<StructField> = schema
            .fields()
            .iter()
            .map(|f| {
                StructField::new(
                    f.name().clone(),
                    self.arrow_to_delta_type(f.data_type()),
                    f.is_nullable(),
                )
            })
            .collect();

        CreateBuilder::new()
            .with_location(path)
            .with_columns(fields)
            .await
            .context("Failed to create Delta table")
    }

    fn arrow_to_delta_type(&self, arrow_type: &DataType) -> DeltaDataType {
        match arrow_type {
            DataType::Int64 => DeltaDataType::Primitive(PrimitiveType::Long),
            DataType::Int16 => DeltaDataType::Primitive(PrimitiveType::Short),
            DataType::Boolean => DeltaDataType::Primitive(PrimitiveType::Boolean),
            DataType::Utf8 => DeltaDataType::Primitive(PrimitiveType::String),
            _ => DeltaDataType::Primitive(PrimitiveType::String),
        }
    }
}
