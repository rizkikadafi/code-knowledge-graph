use std::path::{Path, PathBuf};
use std::sync::Arc;

use anyhow::{Context, Result};
use deltalake::datafusion::prelude::{col, lit, JoinType, SessionContext};
use futures::TryStreamExt;

use crate::namespace_graph::data_model::{
    GROUP_MEMBER_RELATIONSHIP_TABLE, GROUP_NODE_TABLE, PARENT_GROUP_RELATIONSHIP_TABLE,
    PROJECT_MEMBER_RELATIONSHIP_TABLE, PROJECT_NODE_TABLE, PROJECT_TO_GROUP_RELATIONSHIP_TABLE,
    USER_NODE_TABLE,
};
use crate::namespace_graph::path_builder::{
    build_namespace_hierarchical_paths, build_project_hierarchical_paths,
};

use super::{
    apply_table_pipeline, build_relationship_batch, create_parquet_writer, pipeline_for_node,
    pipeline_for_relationship,
};

/// Extract groups and their parent relationships
pub async fn extract_groups(
    ctx: Arc<SessionContext>,
    output_dir: &Path,
) -> Result<(PathBuf, PathBuf)> {
    let groups_path = output_dir.join(GROUP_NODE_TABLE.parquet_filename);
    let group_relationships_path =
        output_dir.join(GROUP_NODE_TABLE.relationship_filename(&GROUP_NODE_TABLE));

    let group_schema = GROUP_NODE_TABLE.to_arrow_schema();
    let group_rel_schema = PARENT_GROUP_RELATIONSHIP_TABLE.to_arrow_schema();

    let mut group_writer = create_parquet_writer(&groups_path, Arc::clone(&group_schema))?;
    let mut group_relationship_writer =
        create_parquet_writer(&group_relationships_path, Arc::clone(&group_rel_schema))?;
    let group_pipeline = pipeline_for_node(&GROUP_NODE_TABLE);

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
        let batch = apply_table_pipeline(batch, group_pipeline.as_ref())?;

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

    Ok((groups_path, group_relationships_path))
}

/// Extract projects and their namespace relationships
pub async fn extract_projects(
    ctx: Arc<SessionContext>,
    output_dir: &Path,
) -> Result<(PathBuf, PathBuf)> {
    let projects_path = output_dir.join(PROJECT_NODE_TABLE.parquet_filename);
    let project_relationships_path =
        output_dir.join(PROJECT_NODE_TABLE.relationship_filename(&GROUP_NODE_TABLE));

    let project_schema = PROJECT_NODE_TABLE.to_arrow_schema();
    let project_rel_schema = PROJECT_TO_GROUP_RELATIONSHIP_TABLE.to_arrow_schema();

    let mut project_writer = create_parquet_writer(&projects_path, Arc::clone(&project_schema))?;
    let mut project_relationship_writer =
        create_parquet_writer(&project_relationships_path, Arc::clone(&project_rel_schema))?;
    let project_pipeline = pipeline_for_node(&PROJECT_NODE_TABLE);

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
        let batch = apply_table_pipeline(batch, project_pipeline.as_ref())?;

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

    Ok((projects_path, project_relationships_path))
}

/// Extract users (all unique users from members table)
pub async fn extract_users(ctx: Arc<SessionContext>, output_dir: &Path) -> Result<PathBuf> {
    let users_path = output_dir.join(USER_NODE_TABLE.parquet_filename);
    let user_schema = USER_NODE_TABLE.to_arrow_schema();

    let mut user_writer = create_parquet_writer(&users_path, Arc::clone(&user_schema))?;
    let user_pipeline = pipeline_for_node(&USER_NODE_TABLE);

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
        let batch = apply_table_pipeline(batch, user_pipeline.as_ref())?;

        user_writer
            .write(&batch)
            .context("Failed to write users batch")?;
    }

    let _ = user_writer
        .close()
        .context("Failed to finalise users Parquet file")?;

    Ok(users_path)
}

/// Extract project memberships (members where source_type = 'Project')
pub async fn extract_project_members(
    ctx: Arc<SessionContext>,
    output_dir: &Path,
) -> Result<PathBuf> {
    let project_member_relationships_path =
        output_dir.join(USER_NODE_TABLE.relationship_filename(&PROJECT_NODE_TABLE));
    let project_member_rel_schema = PROJECT_MEMBER_RELATIONSHIP_TABLE.to_arrow_schema();

    let mut project_member_relationship_writer = create_parquet_writer(
        &project_member_relationships_path,
        Arc::clone(&project_member_rel_schema),
    )?;
    let project_member_pipeline = pipeline_for_relationship(&PROJECT_MEMBER_RELATIONSHIP_TABLE);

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
            col("state"),
        ])
        .context("Failed to query project memberships")?;

    let mut project_member_stream = project_members_df.execute_stream().await?;
    while let Some(batch) = project_member_stream.try_next().await? {
        if batch.num_rows() == 0 {
            continue;
        }

        let batch = apply_table_pipeline(batch, project_member_pipeline.as_ref())?;

        project_member_relationship_writer
            .write(&batch)
            .context("Failed to write project membership batch")?;
    }

    let _ = project_member_relationship_writer
        .close()
        .context("Failed to finalise project membership relationships Parquet file")?;

    Ok(project_member_relationships_path)
}

/// Extract group memberships (members where source_type = 'Namespace')
/// Note: Rails uses 'Namespace' as the source_type for GroupMember, not 'Group'
pub async fn extract_group_members(ctx: Arc<SessionContext>, output_dir: &Path) -> Result<PathBuf> {
    let group_member_relationships_path =
        output_dir.join(USER_NODE_TABLE.relationship_filename(&GROUP_NODE_TABLE));
    let group_member_rel_schema = GROUP_MEMBER_RELATIONSHIP_TABLE.to_arrow_schema();

    let mut group_member_relationship_writer = create_parquet_writer(
        &group_member_relationships_path,
        Arc::clone(&group_member_rel_schema),
    )?;
    let group_member_pipeline = pipeline_for_relationship(&GROUP_MEMBER_RELATIONSHIP_TABLE);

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
            col("state"),
        ])
        .context("Failed to query group memberships")?;

    let mut group_member_stream = group_members_df.execute_stream().await?;
    while let Some(batch) = group_member_stream.try_next().await? {
        if batch.num_rows() == 0 {
            continue;
        }

        let batch = apply_table_pipeline(batch, group_member_pipeline.as_ref())?;

        group_member_relationship_writer
            .write(&batch)
            .context("Failed to write group membership batch")?;
    }

    let _ = group_member_relationship_writer
        .close()
        .context("Failed to finalise group membership relationships Parquet file")?;

    Ok(group_member_relationships_path)
}
