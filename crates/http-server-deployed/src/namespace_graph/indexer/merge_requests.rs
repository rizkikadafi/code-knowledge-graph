use std::path::{Path, PathBuf};
use std::sync::Arc;

use anyhow::{Context, Result};
use deltalake::datafusion::prelude::{col, SessionContext};
use futures::TryStreamExt;

use crate::namespace_graph::data_model::{
    DESCRIPTION_RELATIONSHIP_TABLE, ISSUE_NODE_TABLE, MERGE_REQUEST_NODE_TABLE,
    MR_ASSIGNEE_RELATIONSHIP_TABLE, MR_AUTHOR_RELATIONSHIP_TABLE,
    MR_CLOSES_ISSUE_RELATIONSHIP_TABLE, MR_DESCRIPTION_NODE_TABLE, MR_PROJECT_RELATIONSHIP_TABLE,
    MR_REVIEWER_RELATIONSHIP_TABLE, PROJECT_NODE_TABLE, USER_NODE_TABLE,
};

use super::{
    apply_table_pipeline, create_parquet_writer, pipeline_for_node, pipeline_for_relationship,
};

/// Extract merge requests and all MR-related relationships (excluding notes, which are extracted separately)
pub async fn extract_mr_relationships(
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
)> {
    // Extract MR nodes
    let merge_requests_path = extract_merge_requests(Arc::clone(&ctx), output_dir).await?;

    // Extract MR descriptions
    let mr_descriptions_path = extract_mr_descriptions(Arc::clone(&ctx), output_dir).await?;

    // Extract MR author relationships
    let mr_authors_path = extract_mr_authors(Arc::clone(&ctx), output_dir).await?;

    // Extract MR assignee relationships
    let mr_assignees_path = extract_mr_assignees(Arc::clone(&ctx), output_dir).await?;

    // Extract MR reviewer relationships
    let mr_reviewers_path = extract_mr_reviewers(Arc::clone(&ctx), output_dir).await?;

    // Extract MR -> project relationships
    let mr_project_path = extract_mr_project(Arc::clone(&ctx), output_dir).await?;

    // Extract MR closes issue relationships
    let mr_closes_issues_path = extract_mr_closes_issues(Arc::clone(&ctx), output_dir).await?;

    // Extract MR -> description relationships
    let mr_description_rels_path =
        extract_mr_description_relationships(Arc::clone(&ctx), output_dir).await?;

    Ok((
        merge_requests_path,
        mr_descriptions_path,
        mr_authors_path,
        mr_assignees_path,
        mr_reviewers_path,
        mr_project_path,
        mr_closes_issues_path,
        mr_description_rels_path,
    ))
}

/// Extract merge request nodes
pub async fn extract_merge_requests(
    ctx: Arc<SessionContext>,
    output_dir: &Path,
) -> Result<PathBuf> {
    let merge_requests_path = output_dir.join(MERGE_REQUEST_NODE_TABLE.parquet_filename);
    let merge_requests_schema = MERGE_REQUEST_NODE_TABLE.to_arrow_schema();

    let mut merge_requests_writer =
        create_parquet_writer(&merge_requests_path, Arc::clone(&merge_requests_schema))?;
    let mr_pipeline = pipeline_for_node(&MERGE_REQUEST_NODE_TABLE);

    // Join with project_full_path_lookup to get project full path (based on target_project_id)
    let merge_requests_df = ctx
        .table("merge_requests")
        .await?
        .join(
            ctx.table("project_full_path_lookup").await?,
            deltalake::datafusion::prelude::JoinType::Left,
            &["target_project_id"],
            &["project_id"],
            None,
        )?
        .select(vec![
            col("merge_requests.id").alias("id"),
            col("merge_requests.iid").alias("iid"),
            col("merge_requests.title").alias("title"),
            col("merge_requests.state_id").alias("state_id"),
            col("merge_requests.target_project_id").alias("target_project_id"),
            col("project_full_path_lookup.project_full_path").alias("project_full_path"),
            col("merge_requests.source_project_id").alias("source_project_id"),
            col("merge_requests.author_id").alias("author_id"),
            col("merge_requests.created_at").alias("created_at"),
            col("merge_requests.updated_at").alias("updated_at"),
            col("merge_requests.merged_at").alias("merged_at"),
        ])
        .context("Failed to query merge requests")?;

    let mut merge_requests_stream = merge_requests_df.execute_stream().await?;
    while let Some(batch) = merge_requests_stream.try_next().await? {
        if batch.num_rows() == 0 {
            continue;
        }

        // Apply transformations
        let batch = apply_table_pipeline(batch, mr_pipeline.as_ref())?;

        merge_requests_writer
            .write(&batch)
            .context("Failed to write merge requests batch")?;
    }

    let _ = merge_requests_writer
        .close()
        .context("Failed to finalise merge requests Parquet file")?;

    Ok(merge_requests_path)
}

/// Extract MR author relationships (User -> MergeRequest)
pub async fn extract_mr_authors(ctx: Arc<SessionContext>, output_dir: &Path) -> Result<PathBuf> {
    let mr_authors_path = output_dir.join(format!(
        "{}_{}_to_{}.parquet",
        MR_AUTHOR_RELATIONSHIP_TABLE.name, USER_NODE_TABLE.name, MERGE_REQUEST_NODE_TABLE.name
    ));
    let mr_author_schema = MR_AUTHOR_RELATIONSHIP_TABLE.to_arrow_schema();
    let mr_author_pipeline = pipeline_for_relationship(&MR_AUTHOR_RELATIONSHIP_TABLE);

    let mut mr_authors_writer =
        create_parquet_writer(&mr_authors_path, Arc::clone(&mr_author_schema))?;

    let mr_authors_df = ctx
        .table("merge_requests")
        .await?
        .filter(col("author_id").is_not_null())?
        .select(vec![
            col("author_id").alias("source_id"),
            col("id").alias("target_id"),
        ])
        .context("Failed to query MR authors")?;

    let mut mr_authors_stream = mr_authors_df.execute_stream().await?;
    while let Some(batch) = mr_authors_stream.try_next().await? {
        if batch.num_rows() == 0 {
            continue;
        }

        let batch = apply_table_pipeline(batch, mr_author_pipeline.as_ref())?;

        mr_authors_writer
            .write(&batch)
            .context("Failed to write MR authors batch")?;
    }

    let _ = mr_authors_writer
        .close()
        .context("Failed to finalise MR authors Parquet file")?;

    Ok(mr_authors_path)
}

/// Extract MR assignee relationships (User -> MergeRequest)
pub async fn extract_mr_assignees(ctx: Arc<SessionContext>, output_dir: &Path) -> Result<PathBuf> {
    let mr_assignees_path = output_dir.join(format!(
        "{}_{}_to_{}.parquet",
        MR_ASSIGNEE_RELATIONSHIP_TABLE.name, USER_NODE_TABLE.name, MERGE_REQUEST_NODE_TABLE.name
    ));
    let mr_assignee_schema = MR_ASSIGNEE_RELATIONSHIP_TABLE.to_arrow_schema();
    let mr_assignee_pipeline = pipeline_for_relationship(&MR_ASSIGNEE_RELATIONSHIP_TABLE);

    let mut mr_assignees_writer =
        create_parquet_writer(&mr_assignees_path, Arc::clone(&mr_assignee_schema))?;

    let mr_assignees_df = ctx
        .table("merge_request_assignees")
        .await?
        .select(vec![
            col("user_id").alias("source_id"),
            col("merge_request_id").alias("target_id"),
        ])
        .context("Failed to query MR assignees")?;

    let mut mr_assignees_stream = mr_assignees_df.execute_stream().await?;
    while let Some(batch) = mr_assignees_stream.try_next().await? {
        if batch.num_rows() == 0 {
            continue;
        }

        let batch = apply_table_pipeline(batch, mr_assignee_pipeline.as_ref())?;

        mr_assignees_writer
            .write(&batch)
            .context("Failed to write MR assignees batch")?;
    }

    let _ = mr_assignees_writer
        .close()
        .context("Failed to finalise MR assignees Parquet file")?;

    Ok(mr_assignees_path)
}

pub async fn extract_mr_reviewers(ctx: Arc<SessionContext>, output_dir: &Path) -> Result<PathBuf> {
    let mr_reviewers_path = output_dir.join(format!(
        "{}_{}_to_{}.parquet",
        MR_REVIEWER_RELATIONSHIP_TABLE.name, USER_NODE_TABLE.name, MERGE_REQUEST_NODE_TABLE.name
    ));
    let mr_reviewer_schema = MR_REVIEWER_RELATIONSHIP_TABLE.to_arrow_schema();
    let mr_reviewer_pipeline = pipeline_for_relationship(&MR_REVIEWER_RELATIONSHIP_TABLE);

    let mut mr_reviewers_writer =
        create_parquet_writer(&mr_reviewers_path, Arc::clone(&mr_reviewer_schema))?;

    let mr_reviewers_df = ctx
        .table("merge_request_reviewers")
        .await?
        .select(vec![
            col("user_id").alias("source_id"),
            col("merge_request_id").alias("target_id"),
            col("state").alias("state"),
            col("created_at").alias("created_at"),
            col("updated_at").alias("updated_at"),
        ])
        .context("Failed to query MR reviewers")?;

    let mut mr_reviewers_stream = mr_reviewers_df.execute_stream().await?;
    while let Some(batch) = mr_reviewers_stream.try_next().await? {
        if batch.num_rows() == 0 {
            continue;
        }

        let batch = apply_table_pipeline(batch, mr_reviewer_pipeline.as_ref())?;

        mr_reviewers_writer
            .write(&batch)
            .context("Failed to write MR reviewers batch")?;
    }

    mr_reviewers_writer
        .close()
        .context("Failed to finalise MR reviewers Parquet file")?;

    Ok(mr_reviewers_path)
}

/// Extract MR -> project relationships (based on target_project_id)
pub async fn extract_mr_project(ctx: Arc<SessionContext>, output_dir: &Path) -> Result<PathBuf> {
    let mr_project_path =
        output_dir.join(MERGE_REQUEST_NODE_TABLE.relationship_filename(&PROJECT_NODE_TABLE));
    let mr_project_schema = MR_PROJECT_RELATIONSHIP_TABLE.to_arrow_schema();
    let mr_project_pipeline = pipeline_for_relationship(&MR_PROJECT_RELATIONSHIP_TABLE);

    let mut mr_project_writer =
        create_parquet_writer(&mr_project_path, Arc::clone(&mr_project_schema))?;

    let mr_project_df = ctx
        .table("merge_requests")
        .await?
        .filter(col("target_project_id").is_not_null())?
        .select(vec![
            col("id").alias("source_id"),
            col("target_project_id").alias("target_id"),
        ])
        .context("Failed to query MR project relationships")?;

    let mut mr_project_stream = mr_project_df.execute_stream().await?;
    while let Some(batch) = mr_project_stream.try_next().await? {
        if batch.num_rows() == 0 {
            continue;
        }

        let batch = apply_table_pipeline(batch, mr_project_pipeline.as_ref())?;

        mr_project_writer
            .write(&batch)
            .context("Failed to write MR project batch")?;
    }

    let _ = mr_project_writer
        .close()
        .context("Failed to finalise MR project Parquet file")?;

    Ok(mr_project_path)
}

/// Extract MR closes issue relationships (MergeRequest -> Issue)
pub async fn extract_mr_closes_issues(
    ctx: Arc<SessionContext>,
    output_dir: &Path,
) -> Result<PathBuf> {
    let mr_closes_issues_path =
        output_dir.join(MERGE_REQUEST_NODE_TABLE.relationship_filename(&ISSUE_NODE_TABLE));
    let mr_closes_issue_schema = MR_CLOSES_ISSUE_RELATIONSHIP_TABLE.to_arrow_schema();
    let mr_closes_pipeline = pipeline_for_relationship(&MR_CLOSES_ISSUE_RELATIONSHIP_TABLE);

    let mut mr_closes_issues_writer =
        create_parquet_writer(&mr_closes_issues_path, Arc::clone(&mr_closes_issue_schema))?;

    let mr_closes_issues_df = ctx
        .table("merge_requests_closing_issues")
        .await?
        .select(vec![
            col("merge_request_id").alias("source_id"),
            col("issue_id").alias("target_id"),
        ])
        .context("Failed to query MR closes issues")?;

    let mut mr_closes_issues_stream = mr_closes_issues_df.execute_stream().await?;
    while let Some(batch) = mr_closes_issues_stream.try_next().await? {
        if batch.num_rows() == 0 {
            continue;
        }

        let batch = apply_table_pipeline(batch, mr_closes_pipeline.as_ref())?;

        mr_closes_issues_writer
            .write(&batch)
            .context("Failed to write MR closes issues batch")?;
    }

    let _ = mr_closes_issues_writer
        .close()
        .context("Failed to finalise MR closes issues Parquet file")?;

    Ok(mr_closes_issues_path)
}

/// Extract MR description nodes
pub async fn extract_mr_descriptions(
    ctx: Arc<SessionContext>,
    output_dir: &Path,
) -> Result<PathBuf> {
    let mr_descriptions_path = output_dir.join(MR_DESCRIPTION_NODE_TABLE.parquet_filename);
    let mr_description_schema = MR_DESCRIPTION_NODE_TABLE.to_arrow_schema();

    let mut mr_descriptions_writer =
        create_parquet_writer(&mr_descriptions_path, Arc::clone(&mr_description_schema))?;
    let mr_description_pipeline = pipeline_for_node(&MR_DESCRIPTION_NODE_TABLE);

    let mr_descriptions_df = ctx
        .table("merge_requests")
        .await?
        .select(vec![
            col("id").alias("merge_request_id"),
            col("description"),
            col("updated_at"),
        ])
        .context("Failed to query MR descriptions")?;

    let mut mr_descriptions_stream = mr_descriptions_df.execute_stream().await?;
    while let Some(batch) = mr_descriptions_stream.try_next().await? {
        if batch.num_rows() == 0 {
            continue;
        }

        let batch = apply_table_pipeline(batch, mr_description_pipeline.as_ref())?;

        mr_descriptions_writer
            .write(&batch)
            .context("Failed to write MR descriptions batch")?;
    }

    let _ = mr_descriptions_writer
        .close()
        .context("Failed to finalise MR descriptions Parquet file")?;

    Ok(mr_descriptions_path)
}

/// Extract MR -> description relationships
pub async fn extract_mr_description_relationships(
    ctx: Arc<SessionContext>,
    output_dir: &Path,
) -> Result<PathBuf> {
    let mr_description_rels_path =
        output_dir.join(MERGE_REQUEST_NODE_TABLE.relationship_filename(&MR_DESCRIPTION_NODE_TABLE));
    let mr_description_rel_schema = DESCRIPTION_RELATIONSHIP_TABLE.to_arrow_schema();

    let mut mr_description_rels_writer = create_parquet_writer(
        &mr_description_rels_path,
        Arc::clone(&mr_description_rel_schema),
    )?;
    let mr_description_rel_pipeline = pipeline_for_relationship(&DESCRIPTION_RELATIONSHIP_TABLE);

    let mr_description_rels_df = ctx
        .table("merge_requests")
        .await?
        .select(vec![
            col("id").alias("source_id"),
            col("id").alias("target_id"), // merge_request_id is the primary key for descriptions
        ])
        .context("Failed to query MR description relationships")?;

    let mut mr_description_rels_stream = mr_description_rels_df.execute_stream().await?;
    while let Some(batch) = mr_description_rels_stream.try_next().await? {
        if batch.num_rows() == 0 {
            continue;
        }

        let batch = apply_table_pipeline(batch, mr_description_rel_pipeline.as_ref())?;

        mr_description_rels_writer
            .write(&batch)
            .context("Failed to write MR description relationships batch")?;
    }

    let _ = mr_description_rels_writer
        .close()
        .context("Failed to finalise MR description relationships Parquet file")?;

    Ok(mr_description_rels_path)
}
