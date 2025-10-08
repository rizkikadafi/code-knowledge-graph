use std::path::{Path, PathBuf};
use std::sync::Arc;

use anyhow::{Context, Result};
use arrow::array::{Array, Int64Array};
use arrow::datatypes::{DataType, Field, Schema, TimeUnit};
use arrow::record_batch::RecordBatch;
use deltalake::datafusion::prelude::{col, lit, SessionContext};
use futures::TryStreamExt;

use super::create_parquet_writer;
use crate::namespace_graph::data_model::{
    ISSUE_NODE_TABLE, ISSUE_NOTES_NODE_TABLE, MERGE_REQUEST_NODE_TABLE, MR_NOTES_NODE_TABLE,
    NOTE_AUTHOR_RELATIONSHIP_TABLE, NOTE_ON_RELATIONSHIP_TABLE, USER_NODE_TABLE,
};
use crate::namespace_graph::transformations::TimestampTransformation;

pub struct NotesExport {
    pub issue_notes_path: PathBuf,
    pub mr_notes_path: PathBuf,
    pub note_on_issue_path: PathBuf,
    pub note_on_mr_path: PathBuf,
    pub issue_note_authors_path: PathBuf,
    pub mr_note_authors_path: PathBuf,
}

/// Extracts all notes in a single streaming pass, writing to multiple parquet files simultaneously.
/// Uses INNER JOINs to ensure referential integrity - only notes referencing existing issues/MRs are extracted.
///
/// CRITICAL: This function processes notes in a single stream to ensure all related data
/// (nodes and relationships) is extracted from the same snapshot, preventing race conditions
/// where CDC events arrive between separate extractions.
pub async fn extract_notes(ctx: Arc<SessionContext>, output_dir: &Path) -> Result<NotesExport> {
    // Check if notes table exists
    let notes_exists = ctx.table_exist("notes")?;

    if !notes_exists {
        tracing::warn!("Notes table not found, creating empty note files");
        return create_empty_note_files(output_dir).await;
    }

    // Process issue notes in a single streaming pass
    let (issue_notes_path, note_on_issue_path, issue_note_authors_path) =
        extract_issue_notes_stream(Arc::clone(&ctx), output_dir).await?;

    // Process MR notes in a single streaming pass
    let (mr_notes_path, note_on_mr_path, mr_note_authors_path) =
        extract_mr_notes_stream(Arc::clone(&ctx), output_dir).await?;

    Ok(NotesExport {
        issue_notes_path,
        mr_notes_path,
        note_on_issue_path,
        note_on_mr_path,
        issue_note_authors_path,
        mr_note_authors_path,
    })
}

/// Extracts issue notes and all relationships in a single streaming pass
async fn extract_issue_notes_stream(
    ctx: Arc<SessionContext>,
    output_dir: &Path,
) -> Result<(PathBuf, PathBuf, PathBuf)> {
    let issue_notes_path = output_dir.join(ISSUE_NOTES_NODE_TABLE.parquet_filename);
    let note_on_issue_path = output_dir.join(format!(
        "{}_{}_to_{}.parquet",
        NOTE_ON_RELATIONSHIP_TABLE.name, ISSUE_NOTES_NODE_TABLE.name, ISSUE_NODE_TABLE.name
    ));
    let issue_note_authors_path = output_dir.join(format!(
        "{}_{}_to_{}.parquet",
        NOTE_AUTHOR_RELATIONSHIP_TABLE.name, USER_NODE_TABLE.name, ISSUE_NOTES_NODE_TABLE.name
    ));

    // Define schemas
    let note_schema = Arc::new(Schema::new(vec![
        Field::new("id", DataType::Int64, false),
        Field::new("note", DataType::Utf8, true),
        Field::new("noteable_id", DataType::Int64, false),
        Field::new("author_id", DataType::Int64, true),
        Field::new("system", DataType::Boolean, false),
        Field::new("internal", DataType::Boolean, false),
        Field::new(
            "created_at",
            DataType::Timestamp(TimeUnit::Microsecond, None),
            true,
        ),
        Field::new(
            "updated_at",
            DataType::Timestamp(TimeUnit::Microsecond, None),
            true,
        ),
    ]));

    let relationship_schema = Arc::new(Schema::new(vec![
        Field::new("source_id", DataType::Int64, false),
        Field::new("target_id", DataType::Int64, false),
    ]));

    // Create writers for all three outputs
    let mut notes_writer = create_parquet_writer(&issue_notes_path, Arc::clone(&note_schema))?;
    let mut note_on_writer =
        create_parquet_writer(&note_on_issue_path, Arc::clone(&relationship_schema))?;
    let mut authored_writer =
        create_parquet_writer(&issue_note_authors_path, Arc::clone(&relationship_schema))?;

    // Create streaming query with INNER JOIN
    let notes_df = ctx
        .table("notes")
        .await?
        .filter(col("noteable_type").eq(lit("Issue")))?
        .join(
            ctx.table("issues").await?,
            deltalake::datafusion::prelude::JoinType::Inner,
            &["noteable_id"],
            &["id"],
            None,
        )?
        .select(vec![
            col("notes.id"),
            col("notes.note"),
            col("notes.noteable_id"),
            col("notes.author_id"),
            col("notes.system"),
            col("notes.internal"),
            col("notes.created_at").alias("created_at"),
            col("notes.updated_at").alias("updated_at"),
        ])?;

    let mut stream = notes_df.execute_stream().await?;
    let mut total_notes = 0;
    let mut total_relationships = 0;
    let mut total_authored = 0;

    while let Some(batch) = stream.try_next().await? {
        if batch.num_rows() == 0 {
            continue;
        }

        // Write notes batch directly
        let batch = convert_note_timestamps(batch)?;

        notes_writer
            .write(&batch)
            .context("Failed to write issue notes batch")?;
        total_notes += batch.num_rows();

        // Extract and write NOTE_ON relationships
        let note_on_batch = extract_note_on_batch(&batch)?;
        note_on_writer
            .write(&note_on_batch)
            .context("Failed to write NOTE_ON(Issue) batch")?;
        total_relationships += note_on_batch.num_rows();

        // Extract and write AUTHORED relationships (filtering nulls)
        if let Some(authored_batch) = extract_authored_batch(&batch)? {
            authored_writer
                .write(&authored_batch)
                .context("Failed to write AUTHORED(Issue note) batch")?;
            total_authored += authored_batch.num_rows();
        }
    }

    notes_writer.close()?;
    note_on_writer.close()?;
    authored_writer.close()?;

    tracing::info!(
        "Extracted {} issue notes, {} NOTE_ON relationships, {} AUTHORED relationships",
        total_notes,
        total_relationships,
        total_authored
    );

    Ok((
        issue_notes_path,
        note_on_issue_path,
        issue_note_authors_path,
    ))
}

/// Extracts MR notes and all relationships in a single streaming pass
async fn extract_mr_notes_stream(
    ctx: Arc<SessionContext>,
    output_dir: &Path,
) -> Result<(PathBuf, PathBuf, PathBuf)> {
    let mr_notes_path = output_dir.join(MR_NOTES_NODE_TABLE.parquet_filename);
    let note_on_mr_path = output_dir.join(format!(
        "{}_{}_to_{}.parquet",
        NOTE_ON_RELATIONSHIP_TABLE.name, MR_NOTES_NODE_TABLE.name, MERGE_REQUEST_NODE_TABLE.name
    ));
    let mr_note_authors_path = output_dir.join(format!(
        "{}_{}_to_{}.parquet",
        NOTE_AUTHOR_RELATIONSHIP_TABLE.name, USER_NODE_TABLE.name, MR_NOTES_NODE_TABLE.name
    ));

    // Define schemas
    let note_schema = Arc::new(Schema::new(vec![
        Field::new("id", DataType::Int64, false),
        Field::new("note", DataType::Utf8, true),
        Field::new("noteable_id", DataType::Int64, false),
        Field::new("author_id", DataType::Int64, true),
        Field::new("system", DataType::Boolean, false),
        Field::new("internal", DataType::Boolean, false),
        Field::new(
            "created_at",
            DataType::Timestamp(TimeUnit::Microsecond, None),
            true,
        ),
        Field::new(
            "updated_at",
            DataType::Timestamp(TimeUnit::Microsecond, None),
            true,
        ),
    ]));

    let relationship_schema = Arc::new(Schema::new(vec![
        Field::new("source_id", DataType::Int64, false),
        Field::new("target_id", DataType::Int64, false),
    ]));

    // Create writers for all three outputs
    let mut notes_writer = create_parquet_writer(&mr_notes_path, Arc::clone(&note_schema))?;
    let mut note_on_writer =
        create_parquet_writer(&note_on_mr_path, Arc::clone(&relationship_schema))?;
    let mut authored_writer =
        create_parquet_writer(&mr_note_authors_path, Arc::clone(&relationship_schema))?;

    // Create streaming query with INNER JOIN
    let notes_df = ctx
        .table("notes")
        .await?
        .filter(col("noteable_type").eq(lit("MergeRequest")))?
        .join(
            ctx.table("merge_requests").await?,
            deltalake::datafusion::prelude::JoinType::Inner,
            &["noteable_id"],
            &["id"],
            None,
        )?
        .select(vec![
            col("notes.id"),
            col("notes.note"),
            col("notes.noteable_id"),
            col("notes.author_id"),
            col("notes.system"),
            col("notes.internal"),
            col("notes.created_at").alias("created_at"),
            col("notes.updated_at").alias("updated_at"),
        ])?;

    let mut stream = notes_df.execute_stream().await?;
    let mut total_notes = 0;
    let mut total_relationships = 0;
    let mut total_authored = 0;

    while let Some(batch) = stream.try_next().await? {
        if batch.num_rows() == 0 {
            continue;
        }

        // Write notes batch directly
        let batch = convert_note_timestamps(batch)?;

        notes_writer
            .write(&batch)
            .context("Failed to write MR notes batch")?;
        total_notes += batch.num_rows();

        // Extract and write NOTE_ON relationships
        let note_on_batch = extract_note_on_batch(&batch)?;
        note_on_writer
            .write(&note_on_batch)
            .context("Failed to write NOTE_ON(MR) batch")?;
        total_relationships += note_on_batch.num_rows();

        // Extract and write AUTHORED relationships (filtering nulls)
        if let Some(authored_batch) = extract_authored_batch(&batch)? {
            authored_writer
                .write(&authored_batch)
                .context("Failed to write AUTHORED(MR note) batch")?;
            total_authored += authored_batch.num_rows();
        }
    }

    notes_writer.close()?;
    note_on_writer.close()?;
    authored_writer.close()?;

    tracing::info!(
        "Extracted {} MR notes, {} NOTE_ON relationships, {} AUTHORED relationships",
        total_notes,
        total_relationships,
        total_authored
    );

    Ok((mr_notes_path, note_on_mr_path, mr_note_authors_path))
}

/// Extracts NOTE_ON relationship data from a notes batch
fn extract_note_on_batch(batch: &RecordBatch) -> Result<RecordBatch> {
    let id_col = batch
        .column(0)
        .as_any()
        .downcast_ref::<Int64Array>()
        .context("Failed to downcast id column")?;
    let noteable_id_col = batch
        .column(2)
        .as_any()
        .downcast_ref::<Int64Array>()
        .context("Failed to downcast noteable_id column")?;

    let schema = Arc::new(Schema::new(vec![
        Field::new("source_id", DataType::Int64, false),
        Field::new("target_id", DataType::Int64, false),
    ]));

    Ok(RecordBatch::try_new(
        schema,
        vec![Arc::new(id_col.clone()), Arc::new(noteable_id_col.clone())],
    )?)
}

/// Extracts AUTHORED relationship data from a notes batch, filtering out null author_ids
fn extract_authored_batch(batch: &RecordBatch) -> Result<Option<RecordBatch>> {
    let author_id_col = batch
        .column(3)
        .as_any()
        .downcast_ref::<Int64Array>()
        .context("Failed to downcast author_id column")?;
    let id_col = batch
        .column(0)
        .as_any()
        .downcast_ref::<Int64Array>()
        .context("Failed to downcast id column")?;

    // Find indices where author_id is not null
    let mut source_ids = Vec::new();
    let mut target_ids = Vec::new();

    for i in 0..batch.num_rows() {
        if !author_id_col.is_null(i) {
            source_ids.push(author_id_col.value(i));
            target_ids.push(id_col.value(i));
        }
    }

    // If no valid author relationships, return None
    if source_ids.is_empty() {
        return Ok(None);
    }

    let schema = Arc::new(Schema::new(vec![
        Field::new("source_id", DataType::Int64, false),
        Field::new("target_id", DataType::Int64, false),
    ]));

    Ok(Some(RecordBatch::try_new(
        schema,
        vec![
            Arc::new(Int64Array::from(source_ids)),
            Arc::new(Int64Array::from(target_ids)),
        ],
    )?))
}

fn convert_note_timestamps(batch: RecordBatch) -> Result<RecordBatch> {
    let batch = TimestampTransformation::new("created_at").apply(batch)?;
    TimestampTransformation::new("updated_at").apply(batch)
}

async fn create_empty_note_files(output_dir: &Path) -> Result<NotesExport> {
    // Create empty parquet files with correct schemas
    let issue_notes_schema = Arc::new(Schema::new(vec![
        Field::new("id", DataType::Int64, false),
        Field::new("note", DataType::Utf8, true),
        Field::new("noteable_id", DataType::Int64, false),
        Field::new("author_id", DataType::Int64, true),
        Field::new("system", DataType::Boolean, false),
        Field::new("internal", DataType::Boolean, false),
        Field::new(
            "created_at",
            DataType::Timestamp(TimeUnit::Microsecond, None),
            true,
        ),
        Field::new(
            "updated_at",
            DataType::Timestamp(TimeUnit::Microsecond, None),
            true,
        ),
    ]));

    let relationship_schema = Arc::new(Schema::new(vec![
        Field::new("source_id", DataType::Int64, false),
        Field::new("target_id", DataType::Int64, false),
    ]));

    let issue_notes_path = output_dir.join("issue_notes.parquet");
    let mr_notes_path = output_dir.join("mr_notes.parquet");
    let note_on_issue_path = output_dir.join(format!(
        "{}_{}_to_{}.parquet",
        NOTE_ON_RELATIONSHIP_TABLE.name, ISSUE_NOTES_NODE_TABLE.name, ISSUE_NODE_TABLE.name
    ));
    let note_on_mr_path = output_dir.join(format!(
        "{}_{}_to_{}.parquet",
        NOTE_ON_RELATIONSHIP_TABLE.name, MR_NOTES_NODE_TABLE.name, MERGE_REQUEST_NODE_TABLE.name
    ));
    let issue_note_authors_path = output_dir.join(format!(
        "{}_{}_to_{}.parquet",
        NOTE_AUTHOR_RELATIONSHIP_TABLE.name, USER_NODE_TABLE.name, ISSUE_NOTES_NODE_TABLE.name
    ));
    let mr_note_authors_path = output_dir.join(format!(
        "{}_{}_to_{}.parquet",
        NOTE_AUTHOR_RELATIONSHIP_TABLE.name, USER_NODE_TABLE.name, MR_NOTES_NODE_TABLE.name
    ));

    create_parquet_writer(&issue_notes_path, issue_notes_schema.clone())?.close()?;
    create_parquet_writer(&mr_notes_path, issue_notes_schema)?.close()?;
    create_parquet_writer(&note_on_issue_path, relationship_schema.clone())?.close()?;
    create_parquet_writer(&note_on_mr_path, relationship_schema.clone())?.close()?;
    create_parquet_writer(&issue_note_authors_path, relationship_schema.clone())?.close()?;
    create_parquet_writer(&mr_note_authors_path, relationship_schema)?.close()?;

    Ok(NotesExport {
        issue_notes_path,
        mr_notes_path,
        note_on_issue_path,
        note_on_mr_path,
        issue_note_authors_path,
        mr_note_authors_path,
    })
}
