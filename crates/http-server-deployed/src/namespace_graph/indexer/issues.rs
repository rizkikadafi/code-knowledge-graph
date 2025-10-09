use std::path::{Path, PathBuf};
use std::sync::Arc;

use anyhow::{Context, Result};
use deltalake::datafusion::prelude::{col, SessionContext};
use futures::TryStreamExt;

use crate::namespace_graph::data_model::{
    DESCRIPTION_RELATIONSHIP_TABLE, ISSUE_ASSIGNEE_RELATIONSHIP_TABLE,
    ISSUE_AUTHOR_RELATIONSHIP_TABLE, ISSUE_DESCRIPTION_NODE_TABLE, ISSUE_LINK_RELATIONSHIP_TABLE,
    ISSUE_NODE_TABLE, ISSUE_PROJECT_RELATIONSHIP_TABLE, PROJECT_NODE_TABLE, USER_NODE_TABLE,
};

use super::{
    apply_table_pipeline, create_parquet_writer, pipeline_for_node, pipeline_for_relationship,
};

/// Extract issues and all issue-related relationships (excluding notes, which are extracted separately)
pub async fn extract_issue_relationships(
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
)> {
    // Extract issue nodes
    let issues_path = extract_issues(Arc::clone(&ctx), output_dir).await?;

    // Extract issue descriptions
    let issue_descriptions_path = extract_issue_descriptions(Arc::clone(&ctx), output_dir).await?;

    // Extract issue author relationships
    let issue_authors_path = extract_issue_authors(Arc::clone(&ctx), output_dir).await?;

    // Extract issue assignee relationships
    let issue_assignees_path = extract_issue_assignees(Arc::clone(&ctx), output_dir).await?;

    // Extract issue -> project relationships
    let issue_project_path = extract_issue_project(Arc::clone(&ctx), output_dir).await?;

    // Extract issue link relationships
    let issue_links_path = extract_issue_links(Arc::clone(&ctx), output_dir).await?;

    // Extract issue -> description relationships
    let issue_description_rels_path =
        extract_issue_description_relationships(Arc::clone(&ctx), output_dir).await?;

    Ok((
        issues_path,
        issue_descriptions_path,
        issue_authors_path,
        issue_assignees_path,
        issue_project_path,
        issue_links_path,
        issue_description_rels_path,
    ))
}

/// Extract issue nodes
pub async fn extract_issues(ctx: Arc<SessionContext>, output_dir: &Path) -> Result<PathBuf> {
    let issues_path = output_dir.join(ISSUE_NODE_TABLE.parquet_filename);
    let issues_schema = ISSUE_NODE_TABLE.to_arrow_schema();

    let mut issues_writer = create_parquet_writer(&issues_path, Arc::clone(&issues_schema))?;
    let issue_pipeline = pipeline_for_node(&ISSUE_NODE_TABLE);

    // Join with project_full_path_lookup to get project full path
    let issues_df = ctx
        .table("issues")
        .await?
        .join(
            ctx.table("project_full_path_lookup").await?,
            deltalake::datafusion::prelude::JoinType::Left,
            &["project_id"],
            &["project_id"],
            None,
        )?
        .select(vec![
            col("issues.id").alias("id"),
            col("issues.iid").alias("iid"),
            col("issues.title").alias("title"),
            col("issues.state_id").alias("state_id"),
            col("issues.project_id").alias("project_id"),
            col("project_full_path_lookup.project_full_path").alias("project_full_path"),
            col("issues.author_id").alias("author_id"),
            col("issues.created_at").alias("created_at"),
            col("issues.updated_at").alias("updated_at"),
            col("issues.closed_at").alias("closed_at"),
        ])
        .context("Failed to query issues")?;

    let mut issues_stream = issues_df.execute_stream().await?;
    while let Some(batch) = issues_stream.try_next().await? {
        if batch.num_rows() == 0 {
            continue;
        }

        // Apply transformations
        let batch = apply_table_pipeline(batch, issue_pipeline.as_ref())?;

        issues_writer
            .write(&batch)
            .context("Failed to write issues batch")?;
    }

    let _ = issues_writer
        .close()
        .context("Failed to finalise issues Parquet file")?;

    Ok(issues_path)
}

/// Extract issue author relationships (User -> Issue)
pub async fn extract_issue_authors(ctx: Arc<SessionContext>, output_dir: &Path) -> Result<PathBuf> {
    let issue_authors_path = output_dir.join(format!(
        "{}_{}_to_{}.parquet",
        ISSUE_AUTHOR_RELATIONSHIP_TABLE.name, USER_NODE_TABLE.name, ISSUE_NODE_TABLE.name
    ));
    let issue_author_schema = ISSUE_AUTHOR_RELATIONSHIP_TABLE.to_arrow_schema();
    let issue_author_pipeline = pipeline_for_relationship(&ISSUE_AUTHOR_RELATIONSHIP_TABLE);

    let mut issue_authors_writer =
        create_parquet_writer(&issue_authors_path, Arc::clone(&issue_author_schema))?;

    let issue_authors_df = ctx
        .table("issues")
        .await?
        .filter(col("author_id").is_not_null())?
        .select(vec![
            col("author_id").alias("source_id"),
            col("id").alias("target_id"),
        ])
        .context("Failed to query issue authors")?;

    let mut issue_authors_stream = issue_authors_df.execute_stream().await?;
    while let Some(batch) = issue_authors_stream.try_next().await? {
        if batch.num_rows() == 0 {
            continue;
        }

        let batch = apply_table_pipeline(batch, issue_author_pipeline.as_ref())?;

        issue_authors_writer
            .write(&batch)
            .context("Failed to write issue authors batch")?;
    }

    let _ = issue_authors_writer
        .close()
        .context("Failed to finalise issue authors Parquet file")?;

    Ok(issue_authors_path)
}

/// Extract issue assignee relationships (User -> Issue)
pub async fn extract_issue_assignees(
    ctx: Arc<SessionContext>,
    output_dir: &Path,
) -> Result<PathBuf> {
    let issue_assignees_path = output_dir.join(format!(
        "{}_{}_to_{}.parquet",
        ISSUE_ASSIGNEE_RELATIONSHIP_TABLE.name, USER_NODE_TABLE.name, ISSUE_NODE_TABLE.name
    ));
    let issue_assignee_schema = ISSUE_ASSIGNEE_RELATIONSHIP_TABLE.to_arrow_schema();
    let issue_assignee_pipeline = pipeline_for_relationship(&ISSUE_ASSIGNEE_RELATIONSHIP_TABLE);

    let mut issue_assignees_writer =
        create_parquet_writer(&issue_assignees_path, Arc::clone(&issue_assignee_schema))?;

    let issue_assignees_df = ctx
        .table("issue_assignees")
        .await?
        .select(vec![
            col("user_id").alias("source_id"),
            col("issue_id").alias("target_id"),
        ])
        .context("Failed to query issue assignees")?;

    let mut issue_assignees_stream = issue_assignees_df.execute_stream().await?;
    while let Some(batch) = issue_assignees_stream.try_next().await? {
        if batch.num_rows() == 0 {
            continue;
        }

        let batch = apply_table_pipeline(batch, issue_assignee_pipeline.as_ref())?;

        issue_assignees_writer
            .write(&batch)
            .context("Failed to write issue assignees batch")?;
    }

    let _ = issue_assignees_writer
        .close()
        .context("Failed to finalise issue assignees Parquet file")?;

    Ok(issue_assignees_path)
}

/// Extract issue -> project relationships
pub async fn extract_issue_project(ctx: Arc<SessionContext>, output_dir: &Path) -> Result<PathBuf> {
    let issue_project_path =
        output_dir.join(ISSUE_NODE_TABLE.relationship_filename(&PROJECT_NODE_TABLE));
    let issue_project_schema = ISSUE_PROJECT_RELATIONSHIP_TABLE.to_arrow_schema();
    let issue_project_pipeline = pipeline_for_relationship(&ISSUE_PROJECT_RELATIONSHIP_TABLE);

    let mut issue_project_writer =
        create_parquet_writer(&issue_project_path, Arc::clone(&issue_project_schema))?;

    let issue_project_df = ctx
        .table("issues")
        .await?
        .filter(col("project_id").is_not_null())?
        .select(vec![
            col("id").alias("source_id"),
            col("project_id").alias("target_id"),
        ])
        .context("Failed to query issue project relationships")?;

    let mut issue_project_stream = issue_project_df.execute_stream().await?;
    while let Some(batch) = issue_project_stream.try_next().await? {
        if batch.num_rows() == 0 {
            continue;
        }

        let batch = apply_table_pipeline(batch, issue_project_pipeline.as_ref())?;

        issue_project_writer
            .write(&batch)
            .context("Failed to write issue project batch")?;
    }

    let _ = issue_project_writer
        .close()
        .context("Failed to finalise issue project Parquet file")?;

    Ok(issue_project_path)
}

/// Extract issue link relationships (Issue -> Issue)
pub async fn extract_issue_links(ctx: Arc<SessionContext>, output_dir: &Path) -> Result<PathBuf> {
    let issue_links_path =
        output_dir.join(ISSUE_NODE_TABLE.relationship_filename(&ISSUE_NODE_TABLE));
    let issue_link_schema = ISSUE_LINK_RELATIONSHIP_TABLE.to_arrow_schema();
    let issue_link_pipeline = pipeline_for_relationship(&ISSUE_LINK_RELATIONSHIP_TABLE);

    let mut issue_links_writer =
        create_parquet_writer(&issue_links_path, Arc::clone(&issue_link_schema))?;

    let issue_links_df = ctx
        .table("issue_links")
        .await?
        .select(vec![col("source_id"), col("target_id"), col("link_type")])
        .context("Failed to query issue links")?;

    let mut issue_links_stream = issue_links_df.execute_stream().await?;
    while let Some(batch) = issue_links_stream.try_next().await? {
        if batch.num_rows() == 0 {
            continue;
        }

        let batch = apply_table_pipeline(batch, issue_link_pipeline.as_ref())?;

        issue_links_writer
            .write(&batch)
            .context("Failed to write issue links batch")?;
    }

    let _ = issue_links_writer
        .close()
        .context("Failed to finalise issue links Parquet file")?;

    Ok(issue_links_path)
}

/// Extract issue description nodes
pub async fn extract_issue_descriptions(
    ctx: Arc<SessionContext>,
    output_dir: &Path,
) -> Result<PathBuf> {
    let issue_descriptions_path = output_dir.join(ISSUE_DESCRIPTION_NODE_TABLE.parquet_filename);
    let issue_description_schema = ISSUE_DESCRIPTION_NODE_TABLE.to_arrow_schema();

    let mut issue_descriptions_writer = create_parquet_writer(
        &issue_descriptions_path,
        Arc::clone(&issue_description_schema),
    )?;
    let issue_description_pipeline = pipeline_for_node(&ISSUE_DESCRIPTION_NODE_TABLE);

    let issue_descriptions_df = ctx
        .table("issues")
        .await?
        .select(vec![
            col("id").alias("issue_id"),
            col("description"),
            col("updated_at"),
        ])
        .context("Failed to query issue descriptions")?;

    let mut issue_descriptions_stream = issue_descriptions_df.execute_stream().await?;
    while let Some(batch) = issue_descriptions_stream.try_next().await? {
        if batch.num_rows() == 0 {
            continue;
        }

        let batch = apply_table_pipeline(batch, issue_description_pipeline.as_ref())?;

        issue_descriptions_writer
            .write(&batch)
            .context("Failed to write issue descriptions batch")?;
    }

    let _ = issue_descriptions_writer
        .close()
        .context("Failed to finalise issue descriptions Parquet file")?;

    Ok(issue_descriptions_path)
}

/// Extract issue -> description relationships
pub async fn extract_issue_description_relationships(
    ctx: Arc<SessionContext>,
    output_dir: &Path,
) -> Result<PathBuf> {
    let issue_description_rels_path =
        output_dir.join(ISSUE_NODE_TABLE.relationship_filename(&ISSUE_DESCRIPTION_NODE_TABLE));
    let issue_description_rel_schema = DESCRIPTION_RELATIONSHIP_TABLE.to_arrow_schema();

    let mut issue_description_rels_writer = create_parquet_writer(
        &issue_description_rels_path,
        Arc::clone(&issue_description_rel_schema),
    )?;
    let issue_description_rel_pipeline = pipeline_for_relationship(&DESCRIPTION_RELATIONSHIP_TABLE);

    let issue_description_rels_df = ctx
        .table("issues")
        .await?
        .select(vec![
            col("id").alias("source_id"),
            col("id").alias("target_id"), // issue_id is the primary key for descriptions
        ])
        .context("Failed to query issue description relationships")?;

    let mut issue_description_rels_stream = issue_description_rels_df.execute_stream().await?;
    while let Some(batch) = issue_description_rels_stream.try_next().await? {
        if batch.num_rows() == 0 {
            continue;
        }

        let batch = apply_table_pipeline(batch, issue_description_rel_pipeline.as_ref())?;

        issue_description_rels_writer
            .write(&batch)
            .context("Failed to write issue description relationships batch")?;
    }

    let _ = issue_description_rels_writer
        .close()
        .context("Failed to finalise issue description relationships Parquet file")?;

    Ok(issue_description_rels_path)
}
