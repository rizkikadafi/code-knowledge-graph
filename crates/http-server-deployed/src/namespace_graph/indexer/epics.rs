use std::path::{Path, PathBuf};
use std::sync::Arc;

use anyhow::{Context, Result};
use deltalake::datafusion::prelude::{col, JoinType, SessionContext};
use futures::TryStreamExt;

use crate::namespace_graph::data_model::{
    DESCRIPTION_RELATIONSHIP_TABLE, EPIC_ASSIGNEE_RELATIONSHIP_TABLE,
    EPIC_AUTHOR_RELATIONSHIP_TABLE, EPIC_DESCRIPTION_NODE_TABLE, EPIC_GROUP_RELATIONSHIP_TABLE,
    EPIC_ISSUE_RELATIONSHIP_TABLE, EPIC_NODE_TABLE, EPIC_PARENT_RELATIONSHIP_TABLE,
    GROUP_NODE_TABLE, ISSUE_NODE_TABLE, RELATED_EPIC_RELATIONSHIP_TABLE, USER_NODE_TABLE,
};

use super::{
    apply_table_pipeline, create_parquet_writer, pipeline_for_node, pipeline_for_relationship,
};

pub async fn extract_epic_relationships(
    ctx: Arc<SessionContext>,
    output_dir: &Path,
) -> Result<(
    PathBuf,
    PathBuf,
    PathBuf,
    PathBuf,
    PathBuf,
    PathBuf,
    PathBuf,
    PathBuf,
    PathBuf,
)> {
    let epics_path = extract_epics(Arc::clone(&ctx), output_dir).await?;
    let epic_descriptions_path = extract_epic_descriptions(Arc::clone(&ctx), output_dir).await?;
    let epic_authors_path = extract_epic_authors(Arc::clone(&ctx), output_dir).await?;
    let epic_assignees_path = extract_epic_assignees(Arc::clone(&ctx), output_dir).await?;
    let epic_group_path = extract_epic_groups(Arc::clone(&ctx), output_dir).await?;
    let epic_parent_path = extract_epic_parents(Arc::clone(&ctx), output_dir).await?;
    let epic_issue_path = extract_epic_issues(Arc::clone(&ctx), output_dir).await?;
    let epic_description_rels_path =
        extract_epic_description_relationships(Arc::clone(&ctx), output_dir).await?;
    let related_epics_path = extract_related_epics(Arc::clone(&ctx), output_dir).await?;

    Ok((
        epics_path,
        epic_descriptions_path,
        epic_authors_path,
        epic_assignees_path,
        epic_group_path,
        epic_parent_path,
        epic_issue_path,
        epic_description_rels_path,
        related_epics_path,
    ))
}

async fn extract_epics(ctx: Arc<SessionContext>, output_dir: &Path) -> Result<PathBuf> {
    let epics_path = output_dir.join(EPIC_NODE_TABLE.parquet_filename);
    let epics_schema = EPIC_NODE_TABLE.to_arrow_schema();

    let mut epics_writer = create_parquet_writer(&epics_path, Arc::clone(&epics_schema))?;
    let epic_pipeline = pipeline_for_node(&EPIC_NODE_TABLE);

    let epics_df = ctx
        .table("epics")
        .await?
        .join(
            ctx.table("namespace_full_paths").await?,
            JoinType::Left,
            &["group_id"],
            &["id"],
            None,
        )?
        .select(vec![
            col("epics.id").alias("id"),
            col("epics.iid").alias("iid"),
            col("epics.title").alias("title"),
            col("epics.state_id").alias("state_id"),
            col("epics.group_id").alias("group_id"),
            col("namespace_full_paths.computed_full_path").alias("group_full_path"),
            col("epics.author_id").alias("author_id"),
            col("epics.assignee_id").alias("assignee_id"),
            col("epics.confidential").alias("confidential"),
            col("epics.color").alias("color"),
            col("epics.start_date").alias("start_date"),
            col("epics.end_date").alias("end_date"),
            col("epics.created_at").alias("created_at"),
            col("epics.updated_at").alias("updated_at"),
            col("epics.closed_at").alias("closed_at"),
        ])
        .context("Failed to query epics")?;

    let mut epics_stream = epics_df.execute_stream().await?;
    while let Some(batch) = epics_stream.try_next().await? {
        if batch.num_rows() == 0 {
            continue;
        }

        let batch = apply_table_pipeline(batch, epic_pipeline.as_ref())?;
        epics_writer
            .write(&batch)
            .context("Failed to write epics batch")?;
    }

    epics_writer
        .close()
        .context("Failed to finalise epics Parquet file")?;

    Ok(epics_path)
}

async fn extract_epic_descriptions(ctx: Arc<SessionContext>, output_dir: &Path) -> Result<PathBuf> {
    let descriptions_path = output_dir.join(EPIC_DESCRIPTION_NODE_TABLE.parquet_filename);
    let descriptions_schema = EPIC_DESCRIPTION_NODE_TABLE.to_arrow_schema();

    let mut descriptions_writer =
        create_parquet_writer(&descriptions_path, Arc::clone(&descriptions_schema))?;
    let description_pipeline = pipeline_for_node(&EPIC_DESCRIPTION_NODE_TABLE);

    let descriptions_df = ctx
        .table("epics")
        .await?
        .select(vec![
            col("id").alias("epic_id"),
            col("description"),
            col("updated_at"),
        ])
        .context("Failed to query epic descriptions")?;

    let mut descriptions_stream = descriptions_df.execute_stream().await?;
    while let Some(batch) = descriptions_stream.try_next().await? {
        if batch.num_rows() == 0 {
            continue;
        }

        let batch = apply_table_pipeline(batch, description_pipeline.as_ref())?;
        descriptions_writer
            .write(&batch)
            .context("Failed to write epic descriptions batch")?;
    }

    descriptions_writer
        .close()
        .context("Failed to finalise epic descriptions Parquet file")?;

    Ok(descriptions_path)
}

async fn extract_epic_authors(ctx: Arc<SessionContext>, output_dir: &Path) -> Result<PathBuf> {
    let epic_authors_path = output_dir.join(format!(
        "{}_{}_to_{}.parquet",
        EPIC_AUTHOR_RELATIONSHIP_TABLE.name, USER_NODE_TABLE.name, EPIC_NODE_TABLE.name
    ));
    let epic_author_schema = EPIC_AUTHOR_RELATIONSHIP_TABLE.to_arrow_schema();
    let epic_author_pipeline = pipeline_for_relationship(&EPIC_AUTHOR_RELATIONSHIP_TABLE);

    let mut epic_authors_writer =
        create_parquet_writer(&epic_authors_path, Arc::clone(&epic_author_schema))?;

    let epic_authors_df = ctx
        .table("epics")
        .await?
        .filter(col("author_id").is_not_null())?
        .select(vec![
            col("author_id").alias("source_id"),
            col("id").alias("target_id"),
        ])
        .context("Failed to query epic authors")?;

    let mut epic_authors_stream = epic_authors_df.execute_stream().await?;
    while let Some(batch) = epic_authors_stream.try_next().await? {
        if batch.num_rows() == 0 {
            continue;
        }

        let batch = apply_table_pipeline(batch, epic_author_pipeline.as_ref())?;

        epic_authors_writer
            .write(&batch)
            .context("Failed to write epic authors batch")?;
    }

    epic_authors_writer
        .close()
        .context("Failed to finalise epic authors Parquet file")?;

    Ok(epic_authors_path)
}

async fn extract_epic_assignees(ctx: Arc<SessionContext>, output_dir: &Path) -> Result<PathBuf> {
    let epic_assignees_path = output_dir.join(format!(
        "{}_{}_to_{}.parquet",
        EPIC_ASSIGNEE_RELATIONSHIP_TABLE.name, USER_NODE_TABLE.name, EPIC_NODE_TABLE.name
    ));
    let epic_assignee_schema = EPIC_ASSIGNEE_RELATIONSHIP_TABLE.to_arrow_schema();
    let epic_assignee_pipeline = pipeline_for_relationship(&EPIC_ASSIGNEE_RELATIONSHIP_TABLE);

    let mut epic_assignees_writer =
        create_parquet_writer(&epic_assignees_path, Arc::clone(&epic_assignee_schema))?;

    let epic_assignees_df = ctx
        .table("epics")
        .await?
        .filter(col("assignee_id").is_not_null())?
        .select(vec![
            col("assignee_id").alias("source_id"),
            col("id").alias("target_id"),
        ])
        .context("Failed to query epic assignees")?;

    let mut epic_assignees_stream = epic_assignees_df.execute_stream().await?;
    while let Some(batch) = epic_assignees_stream.try_next().await? {
        if batch.num_rows() == 0 {
            continue;
        }

        let batch = apply_table_pipeline(batch, epic_assignee_pipeline.as_ref())?;

        epic_assignees_writer
            .write(&batch)
            .context("Failed to write epic assignees batch")?;
    }

    epic_assignees_writer
        .close()
        .context("Failed to finalise epic assignees Parquet file")?;

    Ok(epic_assignees_path)
}

async fn extract_epic_groups(ctx: Arc<SessionContext>, output_dir: &Path) -> Result<PathBuf> {
    let epic_group_path = output_dir.join(EPIC_NODE_TABLE.relationship_filename(&GROUP_NODE_TABLE));
    let epic_group_schema = EPIC_GROUP_RELATIONSHIP_TABLE.to_arrow_schema();

    let mut epic_group_writer =
        create_parquet_writer(&epic_group_path, Arc::clone(&epic_group_schema))?;
    let epic_group_pipeline = pipeline_for_relationship(&EPIC_GROUP_RELATIONSHIP_TABLE);

    let epic_group_df = ctx
        .table("epics")
        .await?
        .filter(col("group_id").is_not_null())?
        .select(vec![
            col("id").alias("source_id"),
            col("group_id").alias("target_id"),
        ])
        .context("Failed to query epic group relationships")?;

    let mut epic_group_stream = epic_group_df.execute_stream().await?;
    while let Some(batch) = epic_group_stream.try_next().await? {
        if batch.num_rows() == 0 {
            continue;
        }

        let batch = apply_table_pipeline(batch, epic_group_pipeline.as_ref())?;

        epic_group_writer
            .write(&batch)
            .context("Failed to write epic group relationships batch")?;
    }

    epic_group_writer
        .close()
        .context("Failed to finalise epic group relationships Parquet file")?;

    Ok(epic_group_path)
}

async fn extract_epic_parents(ctx: Arc<SessionContext>, output_dir: &Path) -> Result<PathBuf> {
    let epic_parent_path = output_dir.join(EPIC_NODE_TABLE.relationship_filename(&EPIC_NODE_TABLE));
    let epic_parent_schema = EPIC_PARENT_RELATIONSHIP_TABLE.to_arrow_schema();

    let mut epic_parent_writer =
        create_parquet_writer(&epic_parent_path, Arc::clone(&epic_parent_schema))?;
    let epic_parent_pipeline = pipeline_for_relationship(&EPIC_PARENT_RELATIONSHIP_TABLE);

    let epic_parent_df = ctx
        .table("epics")
        .await?
        .filter(col("parent_id").is_not_null())?
        .select(vec![
            col("id").alias("source_id"),
            col("parent_id").alias("target_id"),
        ])
        .context("Failed to query epic parent relationships")?;

    let mut epic_parent_stream = epic_parent_df.execute_stream().await?;
    while let Some(batch) = epic_parent_stream.try_next().await? {
        if batch.num_rows() == 0 {
            continue;
        }

        let batch = apply_table_pipeline(batch, epic_parent_pipeline.as_ref())?;

        epic_parent_writer
            .write(&batch)
            .context("Failed to write epic parent relationships batch")?;
    }

    epic_parent_writer
        .close()
        .context("Failed to finalise epic parent relationships Parquet file")?;

    Ok(epic_parent_path)
}

async fn extract_epic_issues(ctx: Arc<SessionContext>, output_dir: &Path) -> Result<PathBuf> {
    let epic_issue_path = output_dir.join(EPIC_NODE_TABLE.relationship_filename(&ISSUE_NODE_TABLE));
    let epic_issue_schema = EPIC_ISSUE_RELATIONSHIP_TABLE.to_arrow_schema();

    let mut epic_issue_writer =
        create_parquet_writer(&epic_issue_path, Arc::clone(&epic_issue_schema))?;
    let epic_issue_pipeline = pipeline_for_relationship(&EPIC_ISSUE_RELATIONSHIP_TABLE);

    let epic_issues_df = ctx
        .table("epic_issues")
        .await?
        .select(vec![
            col("epic_id").alias("source_id"),
            col("issue_id").alias("target_id"),
        ])
        .context("Failed to query epic issue relationships")?;

    let mut epic_issues_stream = epic_issues_df.execute_stream().await?;
    while let Some(batch) = epic_issues_stream.try_next().await? {
        if batch.num_rows() == 0 {
            continue;
        }

        let batch = apply_table_pipeline(batch, epic_issue_pipeline.as_ref())?;

        epic_issue_writer
            .write(&batch)
            .context("Failed to write epic issue relationships batch")?;
    }

    epic_issue_writer
        .close()
        .context("Failed to finalise epic issue relationships Parquet file")?;

    Ok(epic_issue_path)
}

async fn extract_epic_description_relationships(
    ctx: Arc<SessionContext>,
    output_dir: &Path,
) -> Result<PathBuf> {
    let epic_description_rel_path =
        output_dir.join(EPIC_NODE_TABLE.relationship_filename(&EPIC_DESCRIPTION_NODE_TABLE));
    let description_schema = DESCRIPTION_RELATIONSHIP_TABLE.to_arrow_schema();

    let mut description_writer =
        create_parquet_writer(&epic_description_rel_path, Arc::clone(&description_schema))?;
    let description_pipeline = pipeline_for_relationship(&DESCRIPTION_RELATIONSHIP_TABLE);

    let description_df = ctx
        .table("epics")
        .await?
        .select(vec![
            col("id").alias("source_id"),
            col("id").alias("target_id"),
        ])
        .context("Failed to query epic description relationships")?;

    let mut description_stream = description_df.execute_stream().await?;
    while let Some(batch) = description_stream.try_next().await? {
        if batch.num_rows() == 0 {
            continue;
        }

        let batch = apply_table_pipeline(batch, description_pipeline.as_ref())?;

        description_writer
            .write(&batch)
            .context("Failed to write epic description relationships batch")?;
    }

    description_writer
        .close()
        .context("Failed to finalise epic description relationships Parquet file")?;

    Ok(epic_description_rel_path)
}

async fn extract_related_epics(ctx: Arc<SessionContext>, output_dir: &Path) -> Result<PathBuf> {
    let related_epics_path = output_dir.join(format!(
        "{}_{}_to_{}.parquet",
        RELATED_EPIC_RELATIONSHIP_TABLE.name, EPIC_NODE_TABLE.name, EPIC_NODE_TABLE.name
    ));
    let related_epics_schema = RELATED_EPIC_RELATIONSHIP_TABLE.to_arrow_schema();
    let related_epics_pipeline = pipeline_for_relationship(&RELATED_EPIC_RELATIONSHIP_TABLE);

    let mut related_epics_writer =
        create_parquet_writer(&related_epics_path, Arc::clone(&related_epics_schema))?;

    let related_epics_df = ctx
        .table("related_epic_links")
        .await?
        .select(vec![
            col("source_id").alias("source_id"),
            col("target_id").alias("target_id"),
            col("link_type").alias("link_type"),
        ])
        .context("Failed to query related epic links")?;

    let mut related_epics_stream = related_epics_df.execute_stream().await?;
    while let Some(batch) = related_epics_stream.try_next().await? {
        if batch.num_rows() == 0 {
            continue;
        }

        let batch = apply_table_pipeline(batch, related_epics_pipeline.as_ref())?;

        related_epics_writer
            .write(&batch)
            .context("Failed to write related epic links batch")?;
    }

    related_epics_writer
        .close()
        .context("Failed to finalise related epic links Parquet file")?;

    Ok(related_epics_path)
}
