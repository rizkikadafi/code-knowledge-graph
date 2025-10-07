use std::collections::HashSet;
use std::fs::File;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use anyhow::{Context, Result};
use arrow::compute::{filter_record_batch, is_not_null};
use arrow::datatypes::Schema;
use deltalake::datafusion::prelude::{col, lit, JoinType, SessionContext};
use deltalake::delta_datafusion::{DeltaScanConfigBuilder, DeltaTableProvider};
use deltalake::DeltaTableBuilder;
use futures::TryStreamExt;
use parquet::arrow::ArrowWriter;
use parquet::basic::Compression;
use parquet::file::properties::WriterProperties;

use crate::namespace_graph::data_model::{
    GROUP_MEMBER_RELATIONSHIP_TABLE, GROUP_NODE_TABLE, PARENT_GROUP_RELATIONSHIP_TABLE,
    PROJECT_MEMBER_RELATIONSHIP_TABLE, PROJECT_NODE_TABLE, PROJECT_TO_GROUP_RELATIONSHIP_TABLE,
    USER_NODE_TABLE,
};
use crate::namespace_graph::path_builder::{
    build_namespace_hierarchical_paths, build_project_hierarchical_paths,
};
use crate::namespace_graph::transformations::gitlab_namespace_pipeline;

pub struct NamespaceIndexer {
    delta_root: PathBuf,
    session: Arc<SessionContext>,
    registered_tables: Mutex<HashSet<String>>,
}

pub struct GroupIndexData {
    pub groups_path: PathBuf,
    pub group_relationships_path: PathBuf,
    pub projects_path: PathBuf,
    pub project_relationships_path: PathBuf,
    pub users_path: PathBuf,
    pub project_member_relationships_path: PathBuf,
    pub group_member_relationships_path: PathBuf,
}

impl NamespaceIndexer {
    pub fn new(delta_root: impl AsRef<Path>) -> Self {
        Self {
            delta_root: delta_root.as_ref().to_path_buf(),
            session: Arc::new(SessionContext::new()),
            registered_tables: Mutex::new(HashSet::new()),
        }
    }

    pub fn delta_root(&self) -> &Path {
        &self.delta_root
    }

    pub async fn export_namespace(
        &self,
        _namespace_id: i64,
        output_dir: impl AsRef<Path>,
    ) -> Result<GroupIndexData> {
        let output_dir = output_dir.as_ref();
        std::fs::create_dir_all(output_dir).with_context(|| {
            format!("Failed to create output directory {}", output_dir.display())
        })?;

        let ctx = Arc::clone(&self.session);

        self.register_delta_table("namespaces", self.delta_root.join("namespaces"))
            .await
            .context("Failed to register namespaces table")?;
        self.register_delta_table("projects", self.delta_root.join("projects"))
            .await
            .context("Failed to register projects table")?;
        self.register_delta_table("users", self.delta_root.join("users"))
            .await
            .context("Failed to register users table")?;
        self.register_delta_table("members", self.delta_root.join("members"))
            .await
            .context("Failed to register members table")?;

        let groups_path = output_dir.join(GROUP_NODE_TABLE.parquet_filename);
        let group_relationships_path =
            output_dir.join(GROUP_NODE_TABLE.relationship_filename(&GROUP_NODE_TABLE));
        let projects_path = output_dir.join(PROJECT_NODE_TABLE.parquet_filename);
        let project_relationships_path =
            output_dir.join(PROJECT_NODE_TABLE.relationship_filename(&GROUP_NODE_TABLE));
        let users_path = output_dir.join(USER_NODE_TABLE.parquet_filename);
        let project_member_relationships_path =
            output_dir.join(USER_NODE_TABLE.relationship_filename(&PROJECT_NODE_TABLE));
        let group_member_relationships_path =
            output_dir.join(USER_NODE_TABLE.relationship_filename(&GROUP_NODE_TABLE));

        let group_schema = GROUP_NODE_TABLE.to_arrow_schema();
        let group_rel_schema = PARENT_GROUP_RELATIONSHIP_TABLE.to_arrow_schema();
        let project_schema = PROJECT_NODE_TABLE.to_arrow_schema();
        let project_rel_schema = PROJECT_TO_GROUP_RELATIONSHIP_TABLE.to_arrow_schema();
        let user_schema = USER_NODE_TABLE.to_arrow_schema();
        let project_member_rel_schema = PROJECT_MEMBER_RELATIONSHIP_TABLE.to_arrow_schema();
        let group_member_rel_schema = GROUP_MEMBER_RELATIONSHIP_TABLE.to_arrow_schema();

        let mut group_writer = create_parquet_writer(&groups_path, Arc::clone(&group_schema))?;
        let mut group_relationship_writer =
            create_parquet_writer(&group_relationships_path, Arc::clone(&group_rel_schema))?;
        let mut project_writer =
            create_parquet_writer(&projects_path, Arc::clone(&project_schema))?;
        let mut project_relationship_writer =
            create_parquet_writer(&project_relationships_path, Arc::clone(&project_rel_schema))?;
        let mut user_writer = create_parquet_writer(&users_path, Arc::clone(&user_schema))?;
        let mut project_member_relationship_writer =
            create_parquet_writer(&project_member_relationships_path, Arc::clone(&project_member_rel_schema))?;
        let mut group_member_relationship_writer =
            create_parquet_writer(&group_member_relationships_path, Arc::clone(&group_member_rel_schema))?;

        // Build hierarchical paths for namespaces (e.g., "gitlab-org/my-subgroup")
        let groups_df = build_namespace_hierarchical_paths(Arc::clone(&ctx))
            .await
            .context("Failed to build namespace hierarchical paths")?;

        let mut group_stream = groups_df.execute_stream().await?;
        while let Some(batch) = group_stream.try_next().await? {
            if batch.num_rows() == 0 {
                continue;
            }

            // Apply transformations
            let batch = apply_transformations(batch)?;

            group_writer
                .write(&batch)
                .context("Failed to write groups batch")?;

            if let Some(rel_batch) = build_relationship_batch(
                &batch,
                &group_rel_schema,
                "parent_id",
                "group_id",
                "parent_id",
            )? {
                group_relationship_writer
                    .write(&rel_batch)
                    .context("Failed to write group relationship batch")?;
            }
        }

        let _ = group_writer
            .close()
            .context("Failed to finalise groups Parquet file")?;
        let _ = group_relationship_writer
            .close()
            .context("Failed to finalise group relationships Parquet file")?;

        // Build hierarchical paths for projects (e.g., "gitlab-org/my-subgroup/my-project")
        let projects_df = build_project_hierarchical_paths(Arc::clone(&ctx))
            .await
            .context("Failed to build project hierarchical paths")?;

        let mut project_stream = projects_df.execute_stream().await?;
        while let Some(batch) = project_stream.try_next().await? {
            if batch.num_rows() == 0 {
                continue;
            }

            // Apply transformations
            let batch = apply_transformations(batch)?;

            project_writer
                .write(&batch)
                .context("Failed to write projects batch")?;

            if let Some(rel_batch) = build_relationship_batch(
                &batch,
                &project_rel_schema,
                "id",
                "namespace_id",
                "namespace_id",
            )? {
                project_relationship_writer
                    .write(&rel_batch)
                    .context("Failed to write project relationship batch")?;
            }
        }

        let _ = project_writer
            .close()
            .context("Failed to finalise projects Parquet file")?;
        let _ = project_relationship_writer
            .close()
            .context("Failed to finalise project relationships Parquet file")?;

        // Extract users (all unique users from members table)
        let users_df = ctx
            .table("users")
            .await?
            .join(
                ctx.table("members").await?,
                JoinType::Inner,
                &["id"],
                &["user_id"],
                None,
            )?
            .select(vec![
                col("users.id"),
                col("users.username"),
                col("users.name"),
                col("users.state"),
                col("users.email"),
                col("users.created_at"),
                col("users.updated_at"),
            ])?
            .distinct()
            .context("Failed to query users")?;

        let mut user_stream = users_df.execute_stream().await?;
        while let Some(batch) = user_stream.try_next().await? {
            if batch.num_rows() == 0 {
                continue;
            }

            // Apply transformations
            let batch = apply_transformations(batch)?;

            user_writer
                .write(&batch)
                .context("Failed to write users batch")?;
        }

        let _ = user_writer
            .close()
            .context("Failed to finalise users Parquet file")?;

        // Extract project memberships (members where source_type = 'Project')
        let project_members_df = ctx
            .table("members")
            .await?
            .filter(
                col("source_type")
                    .eq(lit("Project"))
                    .and(col("user_id").is_not_null()),
            )?
            .select(vec![
                col("user_id").alias("source_id"),
                col("source_id").alias("target_id"),
                col("access_level"),
                col("created_at"),
                col("expires_at"),
            ])
            .context("Failed to query project memberships")?;

        let mut project_member_stream = project_members_df.execute_stream().await?;
        while let Some(batch) = project_member_stream.try_next().await? {
            if batch.num_rows() == 0 {
                continue;
            }

            // Apply transformations
            let batch = apply_transformations(batch)?;

            project_member_relationship_writer
                .write(&batch)
                .context("Failed to write project membership batch")?;
        }

        let _ = project_member_relationship_writer
            .close()
            .context("Failed to finalise project membership relationships Parquet file")?;

        // Extract group memberships (members where source_type = 'Namespace')
        // Note: Rails uses 'Namespace' as the source_type for GroupMember, not 'Group'
        let group_members_df = ctx
            .table("members")
            .await?
            .filter(
                col("source_type")
                    .eq(lit("Namespace"))
                    .and(col("user_id").is_not_null()),
            )?
            .select(vec![
                col("user_id").alias("source_id"),
                col("source_id").alias("target_id"),
                col("access_level"),
                col("created_at"),
                col("expires_at"),
            ])
            .context("Failed to query group memberships")?;

        let mut group_member_stream = group_members_df.execute_stream().await?;
        while let Some(batch) = group_member_stream.try_next().await? {
            if batch.num_rows() == 0 {
                continue;
            }

            // Apply transformations
            let batch = apply_transformations(batch)?;

            group_member_relationship_writer
                .write(&batch)
                .context("Failed to write group membership batch")?;
        }

        let _ = group_member_relationship_writer
            .close()
            .context("Failed to finalise group membership relationships Parquet file")?;

        Ok(GroupIndexData {
            groups_path,
            group_relationships_path,
            projects_path,
            project_relationships_path,
            users_path,
            project_member_relationships_path,
            group_member_relationships_path,
        })
    }

    async fn register_delta_table(&self, table_name: &str, table_path: PathBuf) -> Result<()> {
        {
            if self
                .registered_tables
                .lock()
                .expect("registered_tables mutex poisoned")
                .contains(table_name)
            {
                return Ok(());
            }
        }

        let uri = table_path
            .to_str()
            .context("Failed to convert Delta path to string")?;
        let mut table = DeltaTableBuilder::from_uri(uri)
            .load()
            .await
            .context("Unable to load Delta table")?;
        table
            .update()
            .await
            .context("Failed to refresh Delta table snapshot")?;

        let snapshot_state = table
            .snapshot()
            .context("Delta table has no snapshot")?
            .clone();
        let scan_config = DeltaScanConfigBuilder::new()
            .build(&snapshot_state)
            .context("Failed to build Delta scan config")?;
        let provider = DeltaTableProvider::try_new(snapshot_state, table.log_store(), scan_config)
            .context("Failed to create Delta provider")?;

        self.session
            .register_table(table_name, Arc::new(provider))
            .context("Failed to register table in DataFusion")?;

        self.registered_tables
            .lock()
            .expect("registered_tables mutex poisoned")
            .insert(table_name.to_string());

        Ok(())
    }
}

fn create_parquet_writer(path: &Path, schema: Arc<Schema>) -> Result<ArrowWriter<File>> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)
            .with_context(|| format!("Failed to create directory {}", parent.display()))?;
    }

    let file = File::create(path)
        .with_context(|| format!("Failed to create Parquet file {}", path.display()))?;
    let props = WriterProperties::builder()
        .set_compression(Compression::SNAPPY)
        .build();

    ArrowWriter::try_new(file, schema, Some(props)).context("Failed to create Parquet writer")
}

fn build_relationship_batch(
    batch: &arrow::record_batch::RecordBatch,
    schema: &Arc<Schema>,
    source_column: &str,
    target_column: &str,
    filter_column: &str,
) -> Result<Option<arrow::record_batch::RecordBatch>> {
    let filter_idx = batch
        .schema()
        .index_of(filter_column)
        .with_context(|| format!("batch missing {filter_column} column"))?;
    let mask = is_not_null(batch.column(filter_idx).as_ref())?;
    if mask.true_count() == 0 {
        return Ok(None);
    }

    let filtered = filter_record_batch(batch, &mask)?;
    let source_idx = filtered
        .schema()
        .index_of(source_column)
        .with_context(|| format!("filtered batch missing {source_column} column"))?;
    let target_idx = filtered
        .schema()
        .index_of(target_column)
        .with_context(|| format!("filtered batch missing {target_column} column"))?;

    let source = filtered.column(source_idx).clone();
    let target = filtered.column(target_idx).clone();

    let rel_batch =
        arrow::record_batch::RecordBatch::try_new(Arc::clone(schema), vec![source, target])?;

    Ok(Some(rel_batch))
}

/// Apply GitLab namespace transformations to a record batch using the configured pipeline:
/// - Transform visibility_level from int to human-readable string (0->private, 10->internal, 20->public)
/// - Transform timestamp columns (created_at, updated_at) to ISO 8601 format
fn apply_transformations(
    batch: arrow::record_batch::RecordBatch,
) -> Result<arrow::record_batch::RecordBatch> {
    gitlab_namespace_pipeline()
        .apply(batch)
        .context("Failed to apply transformation pipeline")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gitlab_lake::delta_writer::{ColumnValue, DeltaLakeWriter, RawChange, TableKind};
    use arrow::array::{Array, Int64Array};
    use arrow::record_batch::RecordBatch;
    use parquet::arrow::arrow_reader::ParquetRecordBatchReaderBuilder;
    use std::fs::File;
    use std::path::Path;
    use tempfile::TempDir;

    #[tokio::test]
    async fn exports_groups_projects_and_relationships() -> Result<()> {
        let delta_dir = TempDir::new()?;
        let output_dir = TempDir::new()?;

        seed_delta(&delta_dir).await?;

        let indexer = NamespaceIndexer::new(delta_dir.path());
        let export = indexer
            .export_namespace(0, output_dir.path())
            .await
            .context("export_namespace failed")?;

        assert_groups(&export)?;
        assert_group_relationships(&export)?;
        assert_projects(&export)?;
        assert_project_relationships(&export)?;
        assert_users(&export)?;
        assert_project_memberships(&export)?;
        assert_group_memberships(&export)?;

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
            RawChange::upsert(99)
                .set("name", Some(ColumnValue::String("Personal".into())))
                .set("path", Some(ColumnValue::String("personal".into())))
                .set(
                    "description",
                    Some(ColumnValue::String("Should be filtered".into())),
                )
                .set("type", Some(ColumnValue::String("User".into())))
                .set("visibility_level", Some(ColumnValue::Int64(30)))
                .set("traversal_ids", Some(ColumnValue::Int64List(vec![99])))
                .set("parent_id", None)
                .set("organization_id", Some(ColumnValue::Int64(1))),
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

        // Seed users
        let users = vec![
            RawChange::upsert(100)
                .set("username", Some(ColumnValue::String("alice".into())))
                .set("name", Some(ColumnValue::String("Alice Smith".into())))
                .set("state", Some(ColumnValue::String("active".into())))
                .set("email", Some(ColumnValue::String("alice@example.com".into())))
                .set("created_at", Some(ColumnValue::String("2024-01-01".into())))
                .set("updated_at", Some(ColumnValue::String("2024-01-02".into()))),
            RawChange::upsert(101)
                .set("username", Some(ColumnValue::String("bob".into())))
                .set("name", Some(ColumnValue::String("Bob Jones".into())))
                .set("state", Some(ColumnValue::String("active".into())))
                .set("email", Some(ColumnValue::String("bob@example.com".into())))
                .set("created_at", Some(ColumnValue::String("2024-01-03".into())))
                .set("updated_at", Some(ColumnValue::String("2024-01-04".into()))),
        ];
        writer.apply_changes(TableKind::Users, users).await?;

        // Seed members (project and group memberships)
        let members = vec![
            // Alice is a maintainer of project 10
            RawChange::upsert(1)
                .set("user_id", Some(ColumnValue::Int64(100)))
                .set("source_id", Some(ColumnValue::Int64(10)))
                .set("source_type", Some(ColumnValue::String("Project".into())))
                .set("access_level", Some(ColumnValue::Int64(40))) // Maintainer
                .set("notification_level", Some(ColumnValue::Int64(3)))
                .set("created_at", Some(ColumnValue::String("2024-03-01".into()))),
            // Bob is a developer of project 11
            RawChange::upsert(2)
                .set("user_id", Some(ColumnValue::Int64(101)))
                .set("source_id", Some(ColumnValue::Int64(11)))
                .set("source_type", Some(ColumnValue::String("Project".into())))
                .set("access_level", Some(ColumnValue::Int64(30))) // Developer
                .set("notification_level", Some(ColumnValue::Int64(3)))
                .set("created_at", Some(ColumnValue::String("2024-03-02".into()))),
            // Alice is an owner of group 1
            RawChange::upsert(3)
                .set("user_id", Some(ColumnValue::Int64(100)))
                .set("source_id", Some(ColumnValue::Int64(1)))
                .set("source_type", Some(ColumnValue::String("Namespace".into())))
                .set("access_level", Some(ColumnValue::Int64(50))) // Owner
                .set("notification_level", Some(ColumnValue::Int64(3)))
                .set("created_at", Some(ColumnValue::String("2024-03-03".into()))),
            // Bob is a maintainer of group 2
            RawChange::upsert(4)
                .set("user_id", Some(ColumnValue::Int64(101)))
                .set("source_id", Some(ColumnValue::Int64(2)))
                .set("source_type", Some(ColumnValue::String("Namespace".into())))
                .set("access_level", Some(ColumnValue::Int64(40))) // Maintainer
                .set("notification_level", Some(ColumnValue::Int64(3)))
                .set("created_at", Some(ColumnValue::String("2024-03-04".into()))),
        ];
        writer.apply_changes(TableKind::Members, members).await?;

        Ok(())
    }

    fn assert_groups(export: &GroupIndexData) -> Result<()> {
        let batches = read_parquet(&export.groups_path)?;
        let ids = collect_i64_column(&batches, "group_id");
        // Now exports all namespaces (Groups and Users): IDs 1, 2, 99
        assert_eq!(ids, vec![Some(1), Some(2), Some(99)]);

        let root_namespace_ids = collect_i64_column(&batches, "root_namespace_id");
        assert_eq!(root_namespace_ids, vec![Some(1), Some(2), Some(99)]);

        // Check that visibility_level has been transformed to human-readable strings
        let visibilities = collect_string_column(&batches, "visibility_level");
        assert_eq!(visibilities, vec![Some("public".to_string()), Some("internal".to_string()), Some("unknown".to_string())]);

        Ok(())
    }

    fn assert_group_relationships(export: &GroupIndexData) -> Result<()> {
        let batches = read_parquet(&export.group_relationships_path)?;
        let sources = collect_i64_column(&batches, "source_id");
        let targets = collect_i64_column(&batches, "target_id");

        assert_eq!(sources, vec![Some(1)]);
        assert_eq!(targets, vec![Some(2)]);

        Ok(())
    }

    fn assert_projects(export: &GroupIndexData) -> Result<()> {
        let batches = read_parquet(&export.projects_path)?;
        let ids = collect_i64_column(&batches, "id");
        assert_eq!(ids, vec![Some(10), Some(11)]);

        let namespaces = collect_i64_column(&batches, "namespace_id");
        assert_eq!(namespaces, vec![Some(1), Some(2)]);

        // Check that full_path column exists and contains hierarchical paths
        let full_paths = collect_string_column(&batches, "full_path");
        assert_eq!(full_paths.len(), 2);
        // Projects should have full hierarchical paths (namespace + project path)
        assert!(full_paths[0].as_ref().unwrap().contains("/"));
        assert!(full_paths[1].as_ref().unwrap().contains("/"));

        Ok(())
    }

    fn assert_project_relationships(export: &GroupIndexData) -> Result<()> {
        let batches = read_parquet(&export.project_relationships_path)?;
        let sources = collect_i64_column(&batches, "source_id");
        let targets = collect_i64_column(&batches, "target_id");

        assert_eq!(sources, vec![Some(10), Some(11)]);
        assert_eq!(targets, vec![Some(1), Some(2)]);

        Ok(())
    }

    fn read_parquet(path: &Path) -> Result<Vec<RecordBatch>> {
        let file = File::open(path)
            .with_context(|| format!("failed to open parquet file {}", path.display()))?;
        let builder = ParquetRecordBatchReaderBuilder::try_new(file)?;
        let reader = builder.build()?;
        let batches: std::result::Result<Vec<RecordBatch>, arrow::error::ArrowError> =
            reader.collect();
        Ok(batches?)
    }

    fn collect_i64_column(batches: &[RecordBatch], column: &str) -> Vec<Option<i64>> {
        let mut result = Vec::new();
        for batch in batches {
            let index = batch
                .schema()
                .index_of(column)
                .expect("column should exist in batch");
            let array = batch.column(index);
            let array = array
                .as_any()
                .downcast_ref::<Int64Array>()
                .expect("column should be Int64");
            result.extend((0..array.len()).map(|row| {
                if array.is_null(row) {
                    None
                } else {
                    Some(array.value(row))
                }
            }));
        }
        result
    }

    fn collect_string_column(batches: &[RecordBatch], column: &str) -> Vec<Option<String>> {
        let mut result = Vec::new();
        for batch in batches {
            let index = batch
                .schema()
                .index_of(column)
                .expect("column should exist in batch");
            let array = batch.column(index);
            let array = array
                .as_any()
                .downcast_ref::<arrow::array::StringArray>()
                .expect("column should be String");
            result.extend((0..array.len()).map(|row| {
                if array.is_null(row) {
                    None
                } else {
                    Some(array.value(row).to_string())
                }
            }));
        }
        result
    }

    fn assert_users(export: &GroupIndexData) -> Result<()> {
        let batches = read_parquet(&export.users_path)?;
        let ids = collect_i64_column(&batches, "id");
        // Should have 2 users: Alice (100) and Bob (101) - order may vary
        assert_eq!(ids.len(), 2);
        assert!(ids.contains(&Some(100)));
        assert!(ids.contains(&Some(101)));

        let usernames = collect_string_column(&batches, "username");
        assert_eq!(usernames.len(), 2);
        assert!(usernames.contains(&Some("alice".to_string())));
        assert!(usernames.contains(&Some("bob".to_string())));

        Ok(())
    }

    fn assert_project_memberships(export: &GroupIndexData) -> Result<()> {
        let batches = read_parquet(&export.project_member_relationships_path)?;
        let source_ids = collect_i64_column(&batches, "source_id"); // user_id
        let target_ids = collect_i64_column(&batches, "target_id"); // project_id
        let access_levels = collect_i64_column(&batches, "access_level");

        // Should have 2 project memberships: Alice->Project 10, Bob->Project 11
        assert_eq!(source_ids.len(), 2);
        assert_eq!(target_ids.len(), 2);
        assert_eq!(access_levels.len(), 2);

        // Check that all memberships are present
        let memberships: Vec<(i64, i64, i64)> = source_ids.iter()
            .zip(target_ids.iter())
            .zip(access_levels.iter())
            .map(|((src, tgt), lvl)| (src.unwrap(), tgt.unwrap(), lvl.unwrap()))
            .collect();

        assert!(memberships.contains(&(100, 10, 40))); // Alice -> Project 10, Maintainer
        assert!(memberships.contains(&(101, 11, 30))); // Bob -> Project 11, Developer

        Ok(())
    }

    fn assert_group_memberships(export: &GroupIndexData) -> Result<()> {
        let batches = read_parquet(&export.group_member_relationships_path)?;
        let source_ids = collect_i64_column(&batches, "source_id"); // user_id
        let target_ids = collect_i64_column(&batches, "target_id"); // group_id
        let access_levels = collect_i64_column(&batches, "access_level");

        // Should have 2 group memberships: Alice->Group 1, Bob->Group 2
        assert_eq!(source_ids.len(), 2);
        assert_eq!(target_ids.len(), 2);
        assert_eq!(access_levels.len(), 2);

        // Check that all memberships are present
        let memberships: Vec<(i64, i64, i64)> = source_ids.iter()
            .zip(target_ids.iter())
            .zip(access_levels.iter())
            .map(|((src, tgt), lvl)| (src.unwrap(), tgt.unwrap(), lvl.unwrap()))
            .collect();

        assert!(memberships.contains(&(100, 1, 50))); // Alice -> Group 1, Owner
        assert!(memberships.contains(&(101, 2, 40))); // Bob -> Group 2, Maintainer

        Ok(())
    }
}
