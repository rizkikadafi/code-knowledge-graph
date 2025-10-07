use std::fs::File;
use std::io::Cursor;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use anyhow::{Context, Result};
use arrow::compute::{filter_record_batch, is_not_null};
use arrow::datatypes::Schema;
use arrow::ipc::reader::StreamReader as ArrowStreamReader;
use deltalake::DeltaTableBuilder;
use deltalake::arrow::ipc::writer::StreamWriter as DeltaStreamWriter;
use deltalake::arrow::record_batch::RecordBatch as DeltaRecordBatch;
use deltalake::datafusion::error::DataFusionError;
use deltalake::datafusion::prelude::{SessionContext, col, lit};
use deltalake::delta_datafusion::{DeltaScanConfigBuilder, DeltaTableProvider};
use futures::TryStreamExt;
use parquet::arrow::ArrowWriter;
use parquet::basic::Compression;
use parquet::file::properties::WriterProperties;

use crate::namespace_graph::data_model::{
    GROUP_NODE_TABLE, PARENT_GROUP_RELATIONSHIP_TABLE, PROJECT_NODE_TABLE,
    PROJECT_TO_GROUP_RELATIONSHIP_TABLE,
};

pub struct NamespaceIndexer {
    delta_root: PathBuf,
    session: Arc<SessionContext>,
}

pub struct GroupIndexData {
    pub groups_path: PathBuf,
    pub group_relationships_path: PathBuf,
    pub projects_path: PathBuf,
    pub project_relationships_path: PathBuf,
}

impl NamespaceIndexer {
    pub fn new(delta_root: impl AsRef<Path>) -> Self {
        Self {
            delta_root: delta_root.as_ref().to_path_buf(),
            session: Arc::new(SessionContext::new()),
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

        register_delta_table(&ctx, "namespaces", self.delta_root.join("namespaces"))
            .await
            .context("Failed to register namespaces table")?;
        register_delta_table(&ctx, "projects", self.delta_root.join("projects"))
            .await
            .context("Failed to register projects table")?;

        let groups_path = output_dir.join(GROUP_NODE_TABLE.parquet_filename);
        let group_relationships_path =
            output_dir.join(GROUP_NODE_TABLE.relationship_filename(&GROUP_NODE_TABLE));
        let projects_path = output_dir.join(PROJECT_NODE_TABLE.parquet_filename);
        let project_relationships_path =
            output_dir.join(PROJECT_NODE_TABLE.relationship_filename(&GROUP_NODE_TABLE));

        let mut group_writer =
            create_parquet_writer(&groups_path, GROUP_NODE_TABLE.to_arrow_schema())?;
        let mut group_relationship_writer = create_parquet_writer(
            &group_relationships_path,
            PARENT_GROUP_RELATIONSHIP_TABLE.to_arrow_schema(),
        )?;
        let mut project_writer =
            create_parquet_writer(&projects_path, PROJECT_NODE_TABLE.to_arrow_schema())?;
        let mut project_relationship_writer = create_parquet_writer(
            &project_relationships_path,
            PROJECT_TO_GROUP_RELATIONSHIP_TABLE.to_arrow_schema(),
        )?;
        let group_rel_schema = PARENT_GROUP_RELATIONSHIP_TABLE.to_arrow_schema();
        let project_rel_schema = PROJECT_TO_GROUP_RELATIONSHIP_TABLE.to_arrow_schema();
        let groups_df = ctx
            .table("namespaces")
            .await?
            .filter(col("type").eq(lit("Group")))?
            .select(vec![
                col("id").alias("group_id"),
                col("path").alias("full_path"),
                col("parent_id"),
                col("id").alias("root_namespace_id"),
                col("name"),
                col("visibility_level"),
                col("description"),
                col("created_at"),
                col("updated_at"),
            ])?;

        let mut group_stream = groups_df.execute_stream().await?;
        while let Some(batch) = group_stream.try_next().await? {
            if batch.num_rows() == 0 {
                continue;
            }
            let converted = convert_record_batch(&batch)?;
            group_writer
                .write(&converted)
                .context("Failed to write groups batch")?;

            if let Some(rel_batch) = build_relationship_batch(
                &converted,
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

        let projects_df = ctx.table("projects").await?.select(vec![
            col("id"),
            col("name"),
            col("path"),
            col("path").alias("full_path"),
            col("description"),
            col("namespace_id"),
            col("visibility_level"),
            col("created_at"),
            col("updated_at"),
        ])?;

        let mut project_stream = projects_df.execute_stream().await?;
        while let Some(batch) = project_stream.try_next().await? {
            if batch.num_rows() == 0 {
                continue;
            }
            let converted = convert_record_batch(&batch)?;
            project_writer
                .write(&converted)
                .context("Failed to write projects batch")?;

            if let Some(rel_batch) = build_relationship_batch(
                &converted,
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

        Ok(GroupIndexData {
            groups_path,
            group_relationships_path,
            projects_path,
            project_relationships_path,
        })
    }
}

async fn register_delta_table(
    ctx: &SessionContext,
    table_name: &str,
    table_path: PathBuf,
) -> Result<()> {
    if let Err(err) = ctx.deregister_table(table_name) {
        match err {
            DataFusionError::Plan(message) if message.contains("did not exist") => {}
            other => {
                return Err(other).context(format!("Failed to deregister table {table_name}"))?;
            }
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

    ctx.register_table(table_name, Arc::new(provider))
        .context("Failed to register table in DataFusion")?;

    Ok(())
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

fn convert_record_batch(batch: &DeltaRecordBatch) -> Result<arrow::record_batch::RecordBatch> {
    let mut buffer = Vec::new();
    {
        let mut writer = DeltaStreamWriter::try_new(&mut buffer, &batch.schema())?;
        writer.write(batch)?;
        writer.finish()?;
    }

    let mut reader = ArrowStreamReader::try_new(Cursor::new(buffer), None)?;
    let converted = reader
        .next()
        .transpose()?
        .context("Arrow stream produced no record batches")?;
    Ok(converted)
}
