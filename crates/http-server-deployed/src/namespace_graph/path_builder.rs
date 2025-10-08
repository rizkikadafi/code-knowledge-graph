//! Hierarchical path building for GitLab namespaces and projects
//!
//! This module handles building full paths like "gitlab-org/my-subgroup/my-project"
//! from individual path segments and parent relationships.

use anyhow::{Context, Result};
use deltalake::datafusion::prelude::*;
use std::collections::HashMap;
use std::sync::Arc;

/// Minimal in-memory lookup structure for namespace and project full paths
/// Only stores IDs and computed paths - minimal memory footprint
pub struct PathLookup {
    /// Maps namespace_id -> full_path (e.g., 24 -> "gitlab-org")
    pub namespace_paths: HashMap<i64, String>,
    /// Maps project_id -> full_path (e.g., 37 -> "gitlab-org/my-project")
    pub project_paths: HashMap<i64, String>,
}

impl PathLookup {
    /// Register lookup tables in DataFusion SessionContext for SQL joins
    /// Skips registration if tables already exist
    pub async fn register_in_context(&self, ctx: Arc<SessionContext>) -> Result<()> {
        // Register namespace_full_paths table if not already registered and if we have data
        if !self.namespace_paths.is_empty() && ctx.table("namespace_full_paths").await.is_err() {
            let namespace_df = self.create_namespace_dataframe(Arc::clone(&ctx))?;
            ctx.register_table("namespace_full_paths", namespace_df.into_view())
                .context("Failed to register namespace_full_paths table")?;
        }

        // Register project_full_path_lookup table if not already registered and if we have data
        if !self.project_paths.is_empty() && ctx.table("project_full_path_lookup").await.is_err() {
            let project_df = self.create_project_dataframe(Arc::clone(&ctx))?;
            ctx.register_table("project_full_path_lookup", project_df.into_view())
                .context("Failed to register project_full_path_lookup table")?;
        }

        Ok(())
    }

    fn create_namespace_dataframe(&self, ctx: Arc<SessionContext>) -> Result<DataFrame> {
        use arrow::array::{Int64Array, StringArray};
        use arrow::datatypes::{DataType, Field, Schema};
        use arrow::record_batch::RecordBatch;

        let ids: Vec<i64> = self.namespace_paths.keys().copied().collect();
        let full_paths: Vec<String> = ids
            .iter()
            .map(|id| self.namespace_paths[id].clone())
            .collect();

        let schema = Arc::new(Schema::new(vec![
            Field::new("id", DataType::Int64, false),
            Field::new("computed_full_path", DataType::Utf8, false),
        ]));

        let batch = RecordBatch::try_new(
            schema.clone(),
            vec![
                Arc::new(Int64Array::from(ids)),
                Arc::new(StringArray::from(full_paths)),
            ],
        )
        .context("Failed to create RecordBatch for namespace full paths")?;

        ctx.read_batch(batch)
            .context("Failed to create DataFrame from namespace full paths")
    }

    fn create_project_dataframe(&self, ctx: Arc<SessionContext>) -> Result<DataFrame> {
        use arrow::array::{Int64Array, StringArray};
        use arrow::datatypes::{DataType, Field, Schema};
        use arrow::record_batch::RecordBatch;

        let project_ids: Vec<i64> = self.project_paths.keys().copied().collect();
        let project_full_paths: Vec<String> = project_ids
            .iter()
            .map(|id| self.project_paths[id].clone())
            .collect();

        let schema = Arc::new(Schema::new(vec![
            Field::new("project_id", DataType::Int64, false),
            Field::new("project_full_path", DataType::Utf8, false),
        ]));

        let batch = RecordBatch::try_new(
            schema.clone(),
            vec![
                Arc::new(Int64Array::from(project_ids)),
                Arc::new(StringArray::from(project_full_paths)),
            ],
        )
        .context("Failed to create RecordBatch for project full path lookup")?;

        ctx.read_batch(batch)
            .context("Failed to create DataFrame from project full path lookup")
    }
}

/// Build PathLookup containing namespace and project full paths
///
/// This loads namespaces and projects into memory to compute hierarchical paths,
/// then returns a minimal lookup structure with only IDs and computed full paths.
pub async fn build_path_lookup(ctx: Arc<SessionContext>) -> Result<PathLookup> {
    // Step 1: Build namespace full paths
    let namespace_paths = build_namespace_paths(Arc::clone(&ctx)).await?;

    // Step 2: Build project full paths using namespace paths
    let project_paths = build_project_paths(Arc::clone(&ctx), &namespace_paths).await?;

    Ok(PathLookup {
        namespace_paths,
        project_paths,
    })
}

/// Build namespace_id -> full_path mapping
async fn build_namespace_paths(ctx: Arc<SessionContext>) -> Result<HashMap<i64, String>> {
    let namespaces_df = ctx
        .table("namespaces")
        .await
        .context("Failed to get namespaces table")?
        .filter(col("type").not_eq(lit("Project")))?
        .select(vec![col("id"), col("path"), col("parent_id")])?;

    let batches = namespaces_df
        .collect()
        .await
        .context("Failed to collect namespaces")?;

    // Only keep minimal data: id, path, parent_id
    let mut id_to_path: HashMap<i64, String> = HashMap::new();
    let mut id_to_parent: HashMap<i64, Option<i64>> = HashMap::new();

    for batch in &batches {
        let id_array = batch
            .column_by_name("id")
            .context("Missing id column")?
            .as_any()
            .downcast_ref::<arrow::array::Int64Array>()
            .context("id column is not Int64")?;

        let path_array = batch
            .column_by_name("path")
            .context("Missing path column")?
            .as_any()
            .downcast_ref::<arrow::array::StringArray>()
            .context("path column is not String")?;

        let parent_array = batch
            .column_by_name("parent_id")
            .context("Missing parent_id column")?
            .as_any()
            .downcast_ref::<arrow::array::Int64Array>()
            .context("parent_id column is not Int64")?;

        use arrow::array::Array;

        for row in 0..batch.num_rows() {
            let id = id_array.value(row);
            let path = path_array.value(row).to_string();
            let parent_id = if parent_array.is_null(row) {
                None
            } else {
                Some(parent_array.value(row))
            };

            id_to_path.insert(id, path);
            id_to_parent.insert(id, parent_id);
        }
    }

    // Build full paths by recursively traversing parents
    let mut namespace_paths: HashMap<i64, String> = HashMap::new();
    for &id in id_to_path.keys() {
        let full_path = build_full_path(id, &id_to_path, &id_to_parent);
        namespace_paths.insert(id, full_path);
    }

    Ok(namespace_paths)
}

/// Build project_id -> full_path mapping
async fn build_project_paths(
    ctx: Arc<SessionContext>,
    namespace_paths: &HashMap<i64, String>,
) -> Result<HashMap<i64, String>> {
    let projects_df = ctx
        .table("projects")
        .await
        .context("Failed to get projects table")?
        .select(vec![col("id"), col("path"), col("namespace_id")])?;

    let batches = projects_df
        .collect()
        .await
        .context("Failed to collect projects")?;

    let mut project_paths: HashMap<i64, String> = HashMap::new();

    for batch in &batches {
        let id_array = batch
            .column_by_name("id")
            .context("Missing id column")?
            .as_any()
            .downcast_ref::<arrow::array::Int64Array>()
            .context("id column is not Int64")?;

        let path_array = batch
            .column_by_name("path")
            .context("Missing path column")?
            .as_any()
            .downcast_ref::<arrow::array::StringArray>()
            .context("path column is not String")?;

        let namespace_id_array = batch
            .column_by_name("namespace_id")
            .context("Missing namespace_id column")?
            .as_any()
            .downcast_ref::<arrow::array::Int64Array>()
            .context("namespace_id column is not Int64")?;

        use arrow::array::Array;

        for row in 0..batch.num_rows() {
            let project_id = id_array.value(row);
            let project_path = path_array.value(row);
            let namespace_id = namespace_id_array.value(row);

            // Only store project_id -> full_path (minimal memory)
            if let Some(namespace_full_path) = namespace_paths.get(&namespace_id) {
                let full_path = format!("{}/{}", namespace_full_path, project_path);
                project_paths.insert(project_id, full_path);
            }
        }
    }

    Ok(project_paths)
}

/// Recursively build full path by traversing parents
fn build_full_path(
    id: i64,
    id_to_path: &HashMap<i64, String>,
    id_to_parent: &HashMap<i64, Option<i64>>,
) -> String {
    let path = id_to_path.get(&id).map(|s| s.as_str()).unwrap_or("");

    match id_to_parent.get(&id).and_then(|&parent_id| parent_id) {
        Some(parent_id) => {
            let parent_full_path = build_full_path(parent_id, id_to_path, id_to_parent);
            format!("{}/{}", parent_full_path, path)
        }
        None => path.to_string(),
    }
}

/// Build full hierarchical paths for namespaces by traversing parent relationships
///
/// Transforms:
/// - Namespace id=24, path="gitlab-org", parent_id=None → full_path="gitlab-org"
/// - Namespace id=95, path="my-sub-group", parent_id=24 → full_path="gitlab-org/my-sub-group"
///
/// This uses an iterative approach since DataFusion doesn't support recursive CTEs.
pub async fn build_namespace_hierarchical_paths(ctx: Arc<SessionContext>) -> Result<DataFrame> {
    // Reuse the build_namespace_paths function
    let namespace_paths = build_namespace_paths(Arc::clone(&ctx)).await?;

    // Create PathLookup and register tables
    let path_lookup = PathLookup {
        namespace_paths,
        project_paths: HashMap::new(), // Not needed for this function
    };
    path_lookup.register_in_context(Arc::clone(&ctx)).await?;

    // Load full namespace data and join with computed paths
    let result_df = ctx
        .table("namespaces")
        .await?
        .filter(col("type").not_eq(lit("Project")))?
        .join(
            ctx.table("namespace_full_paths").await?,
            JoinType::Inner,
            &["id"],
            &["id"],
            None,
        )?
        .select(vec![
            col("namespaces.id").alias("group_id"),
            col("computed_full_path").alias("full_path"),
            col("namespaces.parent_id").alias("parent_id"),
            col("namespaces.id").alias("root_namespace_id"),
            col("namespaces.name").alias("name"),
            col("namespaces.visibility_level").alias("visibility_level"),
            col("namespaces.description").alias("description"),
            col("namespaces.created_at").alias("created_at"),
            col("namespaces.updated_at").alias("updated_at"),
        ])?;

    Ok(result_df)
}

/// Build full hierarchical paths for projects by joining with namespace hierarchy
///
/// Transforms:
/// - Project id=37, path="test", namespace_id=95 (where namespace full_path="gitlab-org/my-sub-group")
///   → full_path="gitlab-org/my-sub-group/test"
pub async fn build_project_hierarchical_paths(ctx: Arc<SessionContext>) -> Result<DataFrame> {
    // Join projects with namespace full paths
    let result_df = ctx
        .table("projects")
        .await?
        .join(
            ctx.table("namespace_full_paths").await?,
            JoinType::Inner,
            &["namespace_id"],
            &["id"],
            None,
        )?
        .select(vec![
            col("projects.id"),
            col("projects.name"),
            // Concatenate namespace full_path with project path to create full_path
            concat(vec![
                col("computed_full_path"),
                lit("/"),
                col("projects.path"),
            ])
            .alias("full_path"),
            col("projects.description"),
            col("projects.visibility_level"),
            col("projects.created_at"),
            col("projects.updated_at"),
            col("projects.namespace_id"), // Keep for relationship building
        ])?;

    Ok(result_df)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builds_hierarchical_path() {
        let mut id_to_path = HashMap::new();
        id_to_path.insert(1, "root".to_string());
        id_to_path.insert(2, "child".to_string());
        id_to_path.insert(3, "grandchild".to_string());

        let mut id_to_parent = HashMap::new();
        id_to_parent.insert(1, None);
        id_to_parent.insert(2, Some(1));
        id_to_parent.insert(3, Some(2));

        assert_eq!(build_full_path(1, &id_to_path, &id_to_parent), "root");
        assert_eq!(build_full_path(2, &id_to_path, &id_to_parent), "root/child");
        assert_eq!(
            build_full_path(3, &id_to_path, &id_to_parent),
            "root/child/grandchild"
        );
    }
}
