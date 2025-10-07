use std::path::Path;

use super::{
    GroupIndexData, NamespaceIndexer, NAMESPACE_NODE_TABLES, NAMESPACE_RELATIONSHIP_TABLES,
};
use anyhow::{anyhow, Context, Result};
use database::kuzu::{connection::KuzuConnection, database::KuzuDatabase};
use database::schema::manager::SchemaManager;

/// Build the namespace graph Kuzu database from Delta Lake sources.
pub async fn build_namespace_graph(
    delta_root: impl AsRef<Path>,
    parquet_output_dir: impl AsRef<Path>,
    kuzu_database_path: impl AsRef<Path>,
) -> Result<GroupIndexData> {
    let delta_root = delta_root.as_ref();
    let parquet_output_dir = parquet_output_dir.as_ref();
    let kuzu_database_path = kuzu_database_path.as_ref();

    let indexer = NamespaceIndexer::new(delta_root);
    let export = indexer
        .export_namespace(0, parquet_output_dir)
        .await
        .context("failed to export namespace parquet data")?;

    import_into_kuzu(&export, kuzu_database_path)
        .context("failed to import namespace parquet into kuzu")?;

    Ok(export)
}

fn import_into_kuzu(export: &GroupIndexData, kuzu_database_path: &Path) -> Result<()> {
    let kuzu = KuzuDatabase::new();
    let database_path = kuzu_database_path
        .to_str()
        .context("kuzu database path is not valid UTF-8")?;

    let database = kuzu
        .force_new_database(database_path, None)
        .ok_or_else(|| anyhow!("failed to create kuzu database"))?;

    let schema_manager = SchemaManager::with_tables(
        database.as_ref(),
        NAMESPACE_NODE_TABLES,
        NAMESPACE_RELATIONSHIP_TABLES,
    );
    schema_manager
        .initialize_schema()
        .context("failed to initialise kuzu schema")?;

    let database = kuzu
        .get_or_create_database(database_path, None)
        .ok_or_else(|| anyhow!("failed to reopen kuzu database"))?;
    let mut connection = KuzuConnection::new(database.as_ref())?;

    let parquet_dir = export
        .groups_path
        .parent()
        .context("parquet files must share a parent directory")?;

    let parquet_dir_str = parquet_dir
        .to_str()
        .context("parquet directory path is not valid UTF-8")?;

    schema_manager
        .import_graph_data_with_existing_connection(parquet_dir_str, &mut connection)
        .map_err(|err| anyhow!(err))
        .context("failed to import namespace parquet into kuzu")?;

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gitlab_lake::delta_writer::{ColumnValue, DeltaLakeWriter, RawChange, TableKind};
    use arrow::array::{Array, Int64Array};
    use arrow::record_batch::RecordBatch;
    use kuzu::Value;
    use parquet::arrow::arrow_reader::ParquetRecordBatchReaderBuilder;
    use std::fs::File;
    use std::path::{Path, PathBuf};
    use tempfile::TempDir;

    #[tokio::test]
    async fn builds_namespace_graph_into_kuzu() -> Result<()> {
        let delta_dir = TempDir::new()?;
        let parquet_dir = TempDir::new()?;
        let kuzu_dir = TempDir::new()?;

        seed_delta(&delta_dir).await?;

        let result = build_namespace_graph(
            delta_dir.path(),
            parquet_dir.path(),
            kuzu_dir.path().join("namespace_graph.db"),
        )
        .await?;

        assert_groups(&result)?;
        assert_group_relationships(&result)?;
        assert_projects(&result)?;
        assert_project_relationships(&result)?;

        assert_kuzu_import(kuzu_dir.path().join("namespace_graph.db"), &result)?;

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

        // Seed minimal users and members tables to satisfy indexer requirements
        let users = vec![
            RawChange::upsert(100)
                .set("username", Some(ColumnValue::String("testuser".into())))
                .set("name", Some(ColumnValue::String("Test User".into())))
                .set("state", Some(ColumnValue::String("active".into())))
                .set("email", Some(ColumnValue::String("test@example.com".into())))
                .set("created_at", Some(ColumnValue::String("2024-01-01".into())))
                .set("updated_at", Some(ColumnValue::String("2024-01-02".into()))),
        ];
        writer.apply_changes(TableKind::Users, users).await?;

        let members = vec![
            RawChange::upsert(1)
                .set("user_id", Some(ColumnValue::Int64(100)))
                .set("source_id", Some(ColumnValue::Int64(10)))
                .set("source_type", Some(ColumnValue::String("Project".into())))
                .set("access_level", Some(ColumnValue::Int64(40)))
                .set("notification_level", Some(ColumnValue::Int64(3)))
                .set("created_at", Some(ColumnValue::String("2024-03-01".into()))),
        ];
        writer.apply_changes(TableKind::Members, members).await?;

        Ok(())
    }

    fn assert_groups(result: &GroupIndexData) -> Result<()> {
        let batches = read_parquet(&result.groups_path)?;
        let mut ids = Vec::new();
        for batch in &batches {
            ids.extend(as_int64_array(batch, "group_id"));
        }
        assert_eq!(ids, vec![Some(1), Some(2)]);
        Ok(())
    }

    fn assert_group_relationships(result: &GroupIndexData) -> Result<()> {
        let batches = read_parquet(&result.group_relationships_path)?;
        let mut edges = Vec::new();
        for batch in &batches {
            let sources = as_int64_array(batch, "source_id");
            let targets = as_int64_array(batch, "target_id");
            edges.extend(sources.into_iter().zip(targets));
        }
        assert_eq!(edges, vec![(Some(1), Some(2))]);
        Ok(())
    }

    fn assert_projects(result: &GroupIndexData) -> Result<()> {
        let batches = read_parquet(&result.projects_path)?;
        let mut ids = Vec::new();
        for batch in &batches {
            ids.extend(as_int64_array(batch, "id"));
        }
        assert_eq!(ids, vec![Some(10), Some(11)]);
        Ok(())
    }

    fn assert_project_relationships(result: &GroupIndexData) -> Result<()> {
        let batches = read_parquet(&result.project_relationships_path)?;
        let mut edges = Vec::new();
        for batch in &batches {
            let sources = as_int64_array(batch, "source_id");
            let targets = as_int64_array(batch, "target_id");
            edges.extend(sources.into_iter().zip(targets));
        }
        assert_eq!(edges, vec![(Some(10), Some(1)), (Some(11), Some(2))]);
        Ok(())
    }

    fn assert_kuzu_import(database_path: PathBuf, export: &GroupIndexData) -> Result<()> {
        let path = database_path
            .to_str()
            .context("kuzu database path is not valid UTF-8")?;

        let kuzu = KuzuDatabase::new();
        let database = kuzu
            .get_or_create_database(path, None)
            .ok_or_else(|| anyhow!("failed to open kuzu database for assertions"))?;
        let connection = KuzuConnection::new(database.as_ref())?;

        // Count nodes
        let group_count = query_single_int(&connection, "MATCH (g:`Group`) RETURN COUNT(*)")?;
        let project_count = query_single_int(&connection, "MATCH (p:`Project`) RETURN COUNT(*)")?;
        assert_eq!(group_count, 2);
        assert_eq!(project_count, 2);

        // Verify group hierarchy edge
        let hierarchy = query_pairs(
            &connection,
            "MATCH (parent:`Group`)-[:PARENT_GROUP]->(child:`Group`) \
             RETURN parent.group_id, child.group_id ORDER BY parent.group_id, child.group_id",
        )?;
        assert_eq!(hierarchy, vec![(1, 2)]);

        // Verify project to group edges
        let project_edges = query_pairs(
            &connection,
            "MATCH (p:`Project`)-[:PROJECT_TO_GROUP]->(g:`Group`) \
             RETURN p.id, g.group_id ORDER BY p.id, g.group_id",
        )?;
        assert_eq!(project_edges, vec![(10, 1), (11, 2)]);

        // Ensure parquet and kuzu totals match to guard against partial imports
        let parquet_group_rows = count_parquet_rows(&export.groups_path)?;
        assert_eq!(parquet_group_rows as i64, group_count);

        Ok(())
    }

    fn query_single_int(connection: &KuzuConnection, query: &str) -> Result<i64> {
        let mut result = connection.query(query).map_err(|err| anyhow!(err))?;
        let row = result
            .next()
            .context("expected at least one row from query")?;
        let value = row.into_iter().next().context("expected a column in row")?;
        value_to_i64(value)
    }

    fn query_pairs(connection: &KuzuConnection, query: &str) -> Result<Vec<(i64, i64)>> {
        let mut result = connection.query(query).map_err(|err| anyhow!(err))?;
        let mut pairs = Vec::new();
        while let Some(row) = result.next() {
            let mut iter = row.into_iter();
            let first = iter.next().context("expected first column")?;
            let second = iter.next().context("expected second column")?;
            pairs.push((value_to_i64(first)?, value_to_i64(second)?));
        }
        Ok(pairs)
    }

    fn value_to_i64(value: Value) -> Result<i64> {
        match value {
            Value::Int64(v) => Ok(v),
            Value::Int32(v) => Ok(v as i64),
            Value::UInt64(v) => Ok(v as i64),
            Value::UInt32(v) => Ok(v as i64),
            other => Err(anyhow!("Unexpected value type: {:?}", other)),
        }
    }

    fn count_parquet_rows(path: &Path) -> Result<usize> {
        let batches = read_parquet(path)?;
        Ok(batches.iter().map(|batch| batch.num_rows()).sum())
    }

    fn read_parquet(path: &Path) -> Result<Vec<RecordBatch>> {
        let file = File::open(path)?;
        let builder = ParquetRecordBatchReaderBuilder::try_new(file)?;
        let reader = builder.build()?;
        let batches: std::result::Result<Vec<RecordBatch>, arrow::error::ArrowError> =
            reader.collect();
        Ok(batches?)
    }

    fn as_int64_array(batch: &RecordBatch, column: &str) -> Vec<Option<i64>> {
        let index = batch.schema().index_of(column).unwrap();
        let array = batch.column(index);
        let array = array.as_any().downcast_ref::<Int64Array>().unwrap();
        (0..array.len())
            .map(|i| {
                if array.is_null(i) {
                    None
                } else {
                    Some(array.value(i))
                }
            })
            .collect()
    }
}
