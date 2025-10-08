use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use anyhow::{Context, Result};
use arrow::array::Array;
use deltalake::datafusion::prelude::{col, lit, JoinType, SessionContext};
use futures::TryStreamExt;

use crate::namespace_graph::data_model::{
    BRANCH_NODE_TABLE, MERGE_REQUEST_NODE_TABLE, MR_SOURCE_BRANCH_RELATIONSHIP_TABLE,
    MR_TARGET_BRANCH_RELATIONSHIP_TABLE, PROJECT_BRANCH_RELATIONSHIP_TABLE, PROJECT_NODE_TABLE,
    USER_NODE_TABLE, USER_PUSHED_BRANCH_RELATIONSHIP_TABLE,
};

use super::create_parquet_writer;

pub async fn extract_branch_relationships(
    ctx: Arc<SessionContext>,
    output_dir: &Path,
) -> Result<(PathBuf, PathBuf, PathBuf, PathBuf, PathBuf)> {
    let branches_path = extract_branches(Arc::clone(&ctx), output_dir).await?;
    let project_branch_path = extract_project_branches(Arc::clone(&ctx), output_dir).await?;
    let mr_source_branch_path = extract_mr_source_branches(Arc::clone(&ctx), output_dir).await?;
    let mr_target_branch_path = extract_mr_target_branches(Arc::clone(&ctx), output_dir).await?;
    let user_pushed_branch_path = extract_user_push_events(Arc::clone(&ctx), output_dir).await?;

    Ok((
        branches_path,
        project_branch_path,
        mr_source_branch_path,
        mr_target_branch_path,
        user_pushed_branch_path,
    ))
}

/// Extract unique branches from merge requests source/target branches
async fn extract_branches(ctx: Arc<SessionContext>, output_dir: &Path) -> Result<PathBuf> {
    let branches_path = output_dir.join(BRANCH_NODE_TABLE.parquet_filename);
    let branches_schema = BRANCH_NODE_TABLE.to_arrow_schema();

    let mut branches_writer = create_parquet_writer(&branches_path, Arc::clone(&branches_schema))?;

    // Collect all unique (project_id, branch_name) combinations from MR source branches
    let source_branches_df = ctx
        .table("merge_requests")
        .await?
        .filter(col("source_project_id").is_not_null())?
        .filter(col("source_branch").is_not_null())?
        .select(vec![
            col("source_project_id").alias("project_id"),
            col("source_branch").alias("name"),
        ])
        .context("Failed to query source branches")?
        .distinct()
        .context("Failed to deduplicate source branches")?;

    // Collect all unique (project_id, branch_name) combinations from MR target branches
    let target_branches_df = ctx
        .table("merge_requests")
        .await?
        .filter(col("target_project_id").is_not_null())?
        .filter(col("target_branch").is_not_null())?
        .select(vec![
            col("target_project_id").alias("project_id"),
            col("target_branch").alias("name"),
        ])
        .context("Failed to query target branches")?
        .distinct()
        .context("Failed to deduplicate target branches")?;

    // Union both source and target branches and alias to avoid ambiguity
    let all_branches_df = source_branches_df
        .union(target_branches_df)
        .context("Failed to union source and target branches")?
        .distinct()
        .context("Failed to deduplicate all branches")?
        .select(vec![
            col("project_id").alias("branch_project_id"),
            col("name").alias("branch_name"),
        ])
        .context("Failed to alias branch columns")?;

    // Join with project_full_path_lookup to get project full path
    let all_branches_with_path_df = all_branches_df
        .join(
            ctx.table("project_full_path_lookup").await?,
            JoinType::Left,
            &["branch_project_id"],
            &["project_id"],
            None,
        )?
        .select(vec![
            col("branch_project_id").alias("project_id"),
            col("branch_name").alias("name"),
            col("project_full_path"),
        ])
        .context("Failed to join branches with project_full_path_lookup")?;

    // Collect into a HashMap to assign unique IDs and store project_full_path
    let mut branch_map: HashMap<(i64, String), (i64, Option<String>)> = HashMap::new();
    let mut next_id = 1i64;

    let mut stream = all_branches_with_path_df.execute_stream().await?;
    while let Some(batch) = stream.try_next().await? {
        if batch.num_rows() == 0 {
            continue;
        }

        let project_id_col = batch
            .column_by_name("project_id")
            .context("Missing project_id column")?
            .as_any()
            .downcast_ref::<arrow::array::Int64Array>()
            .context("project_id should be Int64")?;

        let name_col = batch
            .column_by_name("name")
            .context("Missing name column")?
            .as_any()
            .downcast_ref::<arrow::array::StringArray>()
            .context("name should be String")?;

        let project_full_path_col = batch
            .column_by_name("project_full_path")
            .context("Missing project_full_path column")?
            .as_any()
            .downcast_ref::<arrow::array::StringArray>()
            .context("project_full_path should be String")?;

        for row in 0..batch.num_rows() {
            if !project_id_col.is_null(row) && !name_col.is_null(row) {
                let project_id = project_id_col.value(row);
                let name = name_col.value(row).to_string();
                let project_full_path = if !project_full_path_col.is_null(row) {
                    Some(project_full_path_col.value(row).to_string())
                } else {
                    None
                };
                let key = (project_id, name);

                branch_map.entry(key).or_insert_with(|| {
                    let id = next_id;
                    next_id += 1;
                    (id, project_full_path)
                });
            }
        }
    }

    // Write branches with assigned IDs to parquet
    let mut id_vec = Vec::with_capacity(branch_map.len());
    let mut project_id_vec = Vec::with_capacity(branch_map.len());
    let mut project_full_path_vec = Vec::with_capacity(branch_map.len());
    let mut name_vec = Vec::with_capacity(branch_map.len());

    for ((project_id, name), (id, project_full_path)) in branch_map.iter() {
        id_vec.push(Some(*id));
        project_id_vec.push(Some(*project_id));
        project_full_path_vec.push(project_full_path.as_deref());
        name_vec.push(Some(name.as_str()));
    }

    if !id_vec.is_empty() {
        use arrow::array::{Int64Array, StringArray};
        use arrow::record_batch::RecordBatch;

        let batch = RecordBatch::try_new(
            Arc::clone(&branches_schema),
            vec![
                Arc::new(Int64Array::from(id_vec)),
                Arc::new(Int64Array::from(project_id_vec)),
                Arc::new(StringArray::from(project_full_path_vec)),
                Arc::new(StringArray::from(name_vec)),
                Arc::new(StringArray::from(vec![None::<&str>; branch_map.len()])), // head_sha nullable
            ],
        )
        .context("Failed to create branches batch")?;

        branches_writer
            .write(&batch)
            .context("Failed to write branches batch")?;
    }

    branches_writer
        .close()
        .context("Failed to finalise branches Parquet file")?;

    // Store branch map for later use in relationships
    // For now, we'll recompute it in relationship functions
    // TODO: Consider caching this if performance becomes an issue

    Ok(branches_path)
}

/// Extract Project -> Branch (HAS_BRANCH) relationships
async fn extract_project_branches(ctx: Arc<SessionContext>, output_dir: &Path) -> Result<PathBuf> {
    let project_branch_path =
        output_dir.join(PROJECT_NODE_TABLE.relationship_filename(&BRANCH_NODE_TABLE));
    let project_branch_schema = PROJECT_BRANCH_RELATIONSHIP_TABLE.to_arrow_schema();

    let mut project_branch_writer =
        create_parquet_writer(&project_branch_path, Arc::clone(&project_branch_schema))?;

    // Rebuild the branch map to get IDs
    let branch_map = build_branch_map(Arc::clone(&ctx)).await?;

    // Get all unique project -> branch relationships
    let source_df = ctx
        .table("merge_requests")
        .await?
        .filter(col("source_project_id").is_not_null())?
        .filter(col("source_branch").is_not_null())?
        .select(vec![col("source_project_id"), col("source_branch")])
        .context("Failed to query source branch projects")?
        .distinct()
        .context("Failed to deduplicate")?;

    let target_df = ctx
        .table("merge_requests")
        .await?
        .filter(col("target_project_id").is_not_null())?
        .filter(col("target_branch").is_not_null())?
        .select(vec![col("target_project_id"), col("target_branch")])
        .context("Failed to query target branch projects")?
        .distinct()
        .context("Failed to deduplicate")?;

    // Collect relationships
    let mut relationships = Vec::new();

    let mut source_stream = source_df.execute_stream().await?;
    while let Some(batch) = source_stream.try_next().await? {
        extract_project_branch_rels(
            &batch,
            &branch_map,
            &mut relationships,
            "source_project_id",
            "source_branch",
        )?;
    }

    let mut target_stream = target_df.execute_stream().await?;
    while let Some(batch) = target_stream.try_next().await? {
        extract_project_branch_rels(
            &batch,
            &branch_map,
            &mut relationships,
            "target_project_id",
            "target_branch",
        )?;
    }

    // Deduplicate relationships
    relationships.sort();
    relationships.dedup();

    // Write to parquet
    if !relationships.is_empty() {
        use arrow::array::Int64Array;
        use arrow::record_batch::RecordBatch;

        let (source_ids, target_ids): (Vec<_>, Vec<_>) = relationships.into_iter().unzip();

        let batch = RecordBatch::try_new(
            Arc::clone(&project_branch_schema),
            vec![
                Arc::new(Int64Array::from(source_ids)),
                Arc::new(Int64Array::from(target_ids)),
            ],
        )
        .context("Failed to create project-branch relationships batch")?;

        project_branch_writer
            .write(&batch)
            .context("Failed to write project-branch batch")?;
    }

    project_branch_writer
        .close()
        .context("Failed to finalise project-branch Parquet file")?;

    Ok(project_branch_path)
}

/// Extract MR -> SOURCE_BRANCH relationships
async fn extract_mr_source_branches(
    ctx: Arc<SessionContext>,
    output_dir: &Path,
) -> Result<PathBuf> {
    let mr_source_branch_path = output_dir.join(format!(
        "{}_{}_to_{}.parquet",
        MR_SOURCE_BRANCH_RELATIONSHIP_TABLE.name,
        MERGE_REQUEST_NODE_TABLE.name,
        BRANCH_NODE_TABLE.name
    ));
    let mr_source_branch_schema = MR_SOURCE_BRANCH_RELATIONSHIP_TABLE.to_arrow_schema();

    let mut mr_source_branch_writer =
        create_parquet_writer(&mr_source_branch_path, Arc::clone(&mr_source_branch_schema))?;

    let branch_map = build_branch_map(Arc::clone(&ctx)).await?;

    let source_df = ctx
        .table("merge_requests")
        .await?
        .filter(col("source_project_id").is_not_null())?
        .filter(col("source_branch").is_not_null())?
        .select(vec![
            col("id"),
            col("source_project_id"),
            col("source_branch"),
        ])
        .context("Failed to query MR source branches")?;

    let mut relationships = Vec::new();
    let mut stream = source_df.execute_stream().await?;

    while let Some(batch) = stream.try_next().await? {
        if batch.num_rows() == 0 {
            continue;
        }

        let mr_id_col = batch
            .column_by_name("id")
            .context("Missing id column")?
            .as_any()
            .downcast_ref::<arrow::array::Int64Array>()
            .context("id should be Int64")?;

        let project_id_col = batch
            .column_by_name("source_project_id")
            .context("Missing source_project_id column")?
            .as_any()
            .downcast_ref::<arrow::array::Int64Array>()
            .context("source_project_id should be Int64")?;

        let branch_col = batch
            .column_by_name("source_branch")
            .context("Missing source_branch column")?
            .as_any()
            .downcast_ref::<arrow::array::StringArray>()
            .context("source_branch should be String")?;

        for row in 0..batch.num_rows() {
            if !mr_id_col.is_null(row) && !project_id_col.is_null(row) && !branch_col.is_null(row) {
                let mr_id = mr_id_col.value(row);
                let project_id = project_id_col.value(row);
                let branch_name = branch_col.value(row).to_string();
                let key = (project_id, branch_name);

                if let Some(&branch_id) = branch_map.get(&key) {
                    relationships.push((Some(mr_id), Some(branch_id)));
                }
            }
        }
    }

    if !relationships.is_empty() {
        use arrow::array::Int64Array;
        use arrow::record_batch::RecordBatch;

        let (source_ids, target_ids): (Vec<_>, Vec<_>) = relationships.into_iter().unzip();

        let batch = RecordBatch::try_new(
            Arc::clone(&mr_source_branch_schema),
            vec![
                Arc::new(Int64Array::from(source_ids)),
                Arc::new(Int64Array::from(target_ids)),
            ],
        )
        .context("Failed to create MR source branch relationships batch")?;

        mr_source_branch_writer
            .write(&batch)
            .context("Failed to write MR source branch batch")?;
    }

    mr_source_branch_writer
        .close()
        .context("Failed to finalise MR source branch Parquet file")?;

    Ok(mr_source_branch_path)
}

/// Extract MR -> TARGET_BRANCH relationships
async fn extract_mr_target_branches(
    ctx: Arc<SessionContext>,
    output_dir: &Path,
) -> Result<PathBuf> {
    let mr_target_branch_path = output_dir.join(format!(
        "{}_{}_to_{}.parquet",
        MR_TARGET_BRANCH_RELATIONSHIP_TABLE.name,
        MERGE_REQUEST_NODE_TABLE.name,
        BRANCH_NODE_TABLE.name
    ));
    let mr_target_branch_schema = MR_TARGET_BRANCH_RELATIONSHIP_TABLE.to_arrow_schema();

    let mut mr_target_branch_writer =
        create_parquet_writer(&mr_target_branch_path, Arc::clone(&mr_target_branch_schema))?;

    let branch_map = build_branch_map(Arc::clone(&ctx)).await?;

    let target_df = ctx
        .table("merge_requests")
        .await?
        .filter(col("target_project_id").is_not_null())?
        .filter(col("target_branch").is_not_null())?
        .select(vec![
            col("id"),
            col("target_project_id"),
            col("target_branch"),
        ])
        .context("Failed to query MR target branches")?;

    let mut relationships = Vec::new();
    let mut stream = target_df.execute_stream().await?;

    while let Some(batch) = stream.try_next().await? {
        if batch.num_rows() == 0 {
            continue;
        }

        let mr_id_col = batch
            .column_by_name("id")
            .context("Missing id column")?
            .as_any()
            .downcast_ref::<arrow::array::Int64Array>()
            .context("id should be Int64")?;

        let project_id_col = batch
            .column_by_name("target_project_id")
            .context("Missing target_project_id column")?
            .as_any()
            .downcast_ref::<arrow::array::Int64Array>()
            .context("target_project_id should be Int64")?;

        let branch_col = batch
            .column_by_name("target_branch")
            .context("Missing target_branch column")?
            .as_any()
            .downcast_ref::<arrow::array::StringArray>()
            .context("target_branch should be String")?;

        for row in 0..batch.num_rows() {
            if !mr_id_col.is_null(row) && !project_id_col.is_null(row) && !branch_col.is_null(row) {
                let mr_id = mr_id_col.value(row);
                let project_id = project_id_col.value(row);
                let branch_name = branch_col.value(row).to_string();
                let key = (project_id, branch_name);

                if let Some(&branch_id) = branch_map.get(&key) {
                    relationships.push((Some(mr_id), Some(branch_id)));
                }
            }
        }
    }

    if !relationships.is_empty() {
        use arrow::array::Int64Array;
        use arrow::record_batch::RecordBatch;

        let (source_ids, target_ids): (Vec<_>, Vec<_>) = relationships.into_iter().unzip();

        let batch = RecordBatch::try_new(
            Arc::clone(&mr_target_branch_schema),
            vec![
                Arc::new(Int64Array::from(source_ids)),
                Arc::new(Int64Array::from(target_ids)),
            ],
        )
        .context("Failed to create MR target branch relationships batch")?;

        mr_target_branch_writer
            .write(&batch)
            .context("Failed to write MR target branch batch")?;
    }

    mr_target_branch_writer
        .close()
        .context("Failed to finalise MR target branch Parquet file")?;

    Ok(mr_target_branch_path)
}

/// Extract User -> Branch (PUSHED_TO_BRANCH) relationships from push_events
async fn extract_user_push_events(ctx: Arc<SessionContext>, output_dir: &Path) -> Result<PathBuf> {
    let user_pushed_branch_path = output_dir.join(format!(
        "{}_{}_to_{}.parquet",
        USER_PUSHED_BRANCH_RELATIONSHIP_TABLE.name, USER_NODE_TABLE.name, BRANCH_NODE_TABLE.name
    ));
    let user_pushed_branch_schema = USER_PUSHED_BRANCH_RELATIONSHIP_TABLE.to_arrow_schema();

    let mut user_pushed_branch_writer = create_parquet_writer(
        &user_pushed_branch_path,
        Arc::clone(&user_pushed_branch_schema),
    )?;

    // Check if events and push_event_payloads tables exist
    let tables = ctx
        .catalog("datafusion")
        .unwrap()
        .schema("public")
        .unwrap()
        .table_names();
    if !tables.contains(&"events".to_string())
        || !tables.contains(&"push_event_payloads".to_string())
    {
        // Tables don't exist yet, write empty file
        user_pushed_branch_writer
            .close()
            .context("Failed to finalise empty user push events Parquet file")?;
        return Ok(user_pushed_branch_path);
    }

    let branch_map = build_branch_map(Arc::clone(&ctx)).await?;

    // Join events with push_event_payloads to get branch push info
    // events.action = 5 is PUSH action
    let push_events_df = ctx
        .table("events")
        .await?
        .filter(col("action").eq(lit(5i16)))?
        .filter(col("author_id").is_not_null())?
        .filter(col("project_id").is_not_null())?
        .join(
            ctx.table("push_event_payloads").await?,
            JoinType::Inner,
            &["id"],
            &["event_id"],
            None,
        )?
        .filter(col("push_event_payloads.ref").is_not_null())?
        .filter(col("push_event_payloads.ref_type").eq(lit(0i16)))? // ref_type 0 = branch
        .select(vec![
            col("events.id").alias("push_event_id"),
            col("events.author_id"),
            col("events.project_id"),
            col("events.created_at").alias("pushed_at"),
            col("push_event_payloads.ref").alias("branch_ref"),
            col("push_event_payloads.commit_count"),
        ])
        .context("Failed to query push events")?;

    let mut relationships = Vec::new();
    let mut stream = push_events_df.execute_stream().await?;

    while let Some(batch) = stream.try_next().await? {
        if batch.num_rows() == 0 {
            continue;
        }

        let event_id_col = batch
            .column_by_name("push_event_id")
            .context("Missing push_event_id column")?
            .as_any()
            .downcast_ref::<arrow::array::Int64Array>()
            .context("push_event_id should be Int64")?;

        let author_id_col = batch
            .column_by_name("author_id")
            .context("Missing author_id column")?
            .as_any()
            .downcast_ref::<arrow::array::Int64Array>()
            .context("author_id should be Int64")?;

        let project_id_col = batch
            .column_by_name("project_id")
            .context("Missing project_id column")?
            .as_any()
            .downcast_ref::<arrow::array::Int64Array>()
            .context("project_id should be Int64")?;

        let pushed_at_col = batch
            .column_by_name("pushed_at")
            .context("Missing pushed_at column")?
            .as_any()
            .downcast_ref::<arrow::array::TimestampNanosecondArray>()
            .context("pushed_at should be Timestamp")?;

        let branch_ref_col = batch
            .column_by_name("branch_ref")
            .context("Missing branch_ref column")?
            .as_any()
            .downcast_ref::<arrow::array::StringArray>()
            .context("branch_ref should be String")?;

        let commit_count_col = batch
            .column_by_name("commit_count")
            .context("Missing commit_count column")?
            .as_any()
            .downcast_ref::<arrow::array::Int64Array>()
            .context("commit_count should be Int64")?;

        for row in 0..batch.num_rows() {
            if !author_id_col.is_null(row)
                && !project_id_col.is_null(row)
                && !branch_ref_col.is_null(row)
            {
                let event_id = if !event_id_col.is_null(row) {
                    Some(event_id_col.value(row))
                } else {
                    None
                };
                let author_id = author_id_col.value(row);
                let project_id = project_id_col.value(row);
                let pushed_at = if !pushed_at_col.is_null(row) {
                    Some(pushed_at_col.value(row))
                } else {
                    None
                };
                let branch_ref = branch_ref_col.value(row);
                let commit_count = if !commit_count_col.is_null(row) {
                    Some(commit_count_col.value(row))
                } else {
                    None
                };

                // Extract branch name from ref (refs/heads/branch-name)
                let branch_name = branch_ref
                    .strip_prefix("refs/heads/")
                    .unwrap_or(branch_ref)
                    .to_string();

                let key = (project_id, branch_name);
                if let Some(&branch_id) = branch_map.get(&key) {
                    relationships.push((
                        Some(author_id),
                        Some(branch_id),
                        event_id,
                        pushed_at,
                        commit_count,
                    ));
                }
            }
        }
    }

    if !relationships.is_empty() {
        use arrow::array::{Int64Array, TimestampNanosecondArray};
        use arrow::record_batch::RecordBatch;

        let mut user_ids = Vec::new();
        let mut branch_ids = Vec::new();
        let mut event_ids = Vec::new();
        let mut pushed_ats = Vec::new();
        let mut commit_counts = Vec::new();

        for (u, b, e, t, c) in relationships {
            user_ids.push(u);
            branch_ids.push(b);
            event_ids.push(e);
            pushed_ats.push(t);
            commit_counts.push(c);
        }

        let batch = RecordBatch::try_new(
            Arc::clone(&user_pushed_branch_schema),
            vec![
                Arc::new(Int64Array::from(user_ids)),
                Arc::new(Int64Array::from(branch_ids)),
                Arc::new(Int64Array::from(event_ids)),
                Arc::new(TimestampNanosecondArray::from(pushed_ats)),
                Arc::new(Int64Array::from(commit_counts)),
            ],
        )
        .context("Failed to create user pushed branch relationships batch")?;

        user_pushed_branch_writer
            .write(&batch)
            .context("Failed to write user pushed branch batch")?;
    }

    user_pushed_branch_writer
        .close()
        .context("Failed to finalise user pushed branch Parquet file")?;

    Ok(user_pushed_branch_path)
}

/// Build a map of (project_id, branch_name) -> branch_id
async fn build_branch_map(ctx: Arc<SessionContext>) -> Result<HashMap<(i64, String), i64>> {
    let mut branch_map: HashMap<(i64, String), i64> = HashMap::new();
    let mut next_id = 1i64;

    // Collect source branches
    let source_df = ctx
        .table("merge_requests")
        .await?
        .filter(col("source_project_id").is_not_null())?
        .filter(col("source_branch").is_not_null())?
        .select(vec![
            col("source_project_id").alias("project_id"),
            col("source_branch").alias("name"),
        ])
        .context("Failed to query source branches")?
        .distinct()
        .context("Failed to deduplicate source branches")?;

    // Collect target branches
    let target_df = ctx
        .table("merge_requests")
        .await?
        .filter(col("target_project_id").is_not_null())?
        .filter(col("target_branch").is_not_null())?
        .select(vec![
            col("target_project_id").alias("project_id"),
            col("target_branch").alias("name"),
        ])
        .context("Failed to query target branches")?
        .distinct()
        .context("Failed to deduplicate target branches")?;

    // Union and deduplicate
    let all_branches_df = source_df
        .union(target_df)
        .context("Failed to union branches")?
        .distinct()
        .context("Failed to deduplicate all branches")?;

    let mut stream = all_branches_df.execute_stream().await?;
    while let Some(batch) = stream.try_next().await? {
        if batch.num_rows() == 0 {
            continue;
        }

        let project_id_col = batch
            .column_by_name("project_id")
            .context("Missing project_id column")?
            .as_any()
            .downcast_ref::<arrow::array::Int64Array>()
            .context("project_id should be Int64")?;

        let name_col = batch
            .column_by_name("name")
            .context("Missing name column")?
            .as_any()
            .downcast_ref::<arrow::array::StringArray>()
            .context("name should be String")?;

        for row in 0..batch.num_rows() {
            if !project_id_col.is_null(row) && !name_col.is_null(row) {
                let project_id = project_id_col.value(row);
                let name = name_col.value(row).to_string();
                let key = (project_id, name);

                branch_map.entry(key).or_insert_with(|| {
                    let id = next_id;
                    next_id += 1;
                    id
                });
            }
        }
    }

    Ok(branch_map)
}

/// Helper to extract project-branch relationships from a batch
fn extract_project_branch_rels(
    batch: &arrow::record_batch::RecordBatch,
    branch_map: &HashMap<(i64, String), i64>,
    relationships: &mut Vec<(Option<i64>, Option<i64>)>,
    project_col_name: &str,
    branch_col_name: &str,
) -> Result<()> {
    if batch.num_rows() == 0 {
        return Ok(());
    }

    let project_id_col = batch
        .column_by_name(project_col_name)
        .with_context(|| format!("Missing {} column", project_col_name))?
        .as_any()
        .downcast_ref::<arrow::array::Int64Array>()
        .with_context(|| format!("{} should be Int64", project_col_name))?;

    let branch_col = batch
        .column_by_name(branch_col_name)
        .with_context(|| format!("Missing {} column", branch_col_name))?
        .as_any()
        .downcast_ref::<arrow::array::StringArray>()
        .with_context(|| format!("{} should be String", branch_col_name))?;

    for row in 0..batch.num_rows() {
        if !project_id_col.is_null(row) && !branch_col.is_null(row) {
            let project_id = project_id_col.value(row);
            let branch_name = branch_col.value(row).to_string();
            let key = (project_id, branch_name);

            if let Some(&branch_id) = branch_map.get(&key) {
                relationships.push((Some(project_id), Some(branch_id)));
            }
        }
    }

    Ok(())
}
