use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;

use anyhow::{Context, Result};
use deltalake::arrow::array::{
    ArrayRef, BooleanArray, Int64Array, ListArray, RecordBatch, StringArray,
};
use deltalake::arrow::datatypes::{DataType, Field, Int64Type, Schema, SchemaRef};
use deltalake::datafusion::prelude::SessionContext;
use deltalake::kernel::schema::{ArrayType, DataType as KernelDataType, StructField};
use deltalake::operations::create::CreateBuilder;
use deltalake::{DeltaOps, DeltaTable, DeltaTableBuilder};

/// Supported logical column types for GitLab tables.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ColumnType {
    Int64,
    Boolean,
    String,
    Int64List,
}

impl ColumnType {
    fn arrow_type(self) -> DataType {
        match self {
            ColumnType::Int64 => DataType::Int64,
            ColumnType::Boolean => DataType::Boolean,
            ColumnType::String => DataType::Utf8,
            ColumnType::Int64List => {
                DataType::List(Arc::new(Field::new("item", DataType::Int64, true)))
            }
        }
    }

    fn kernel_type(self) -> KernelDataType {
        match self {
            ColumnType::Int64 => KernelDataType::LONG,
            ColumnType::Boolean => KernelDataType::BOOLEAN,
            ColumnType::String => KernelDataType::STRING,
            ColumnType::Int64List => {
                KernelDataType::Array(Box::new(ArrayType::new(KernelDataType::LONG, true)))
            }
        }
    }
}

/// Column definition used by `TableSpec`.
#[derive(Debug, Clone)]
pub struct ColumnSpec {
    pub name: &'static str,
    pub ty: ColumnType,
    pub nullable: bool,
}

impl ColumnSpec {
    pub const fn new(name: &'static str, ty: ColumnType, nullable: bool) -> Self {
        Self { name, ty, nullable }
    }

    fn arrow_field(&self) -> Field {
        Field::new(self.name, self.ty.arrow_type(), self.nullable)
    }
}

/// Table metadata (name, primary key, column list, optional partitions).
#[derive(Debug, Clone)]
pub struct TableSpec {
    pub name: &'static str,
    pub primary_key: &'static str,
    pub columns: &'static [ColumnSpec],
    pub partition_columns: &'static [&'static str],
}

impl TableSpec {
    fn delta_fields(&self) -> Vec<StructField> {
        let mut fields = Vec::with_capacity(1 + self.columns.len());
        fields.push(StructField::new(
            self.primary_key.to_string(),
            KernelDataType::LONG,
            false,
        ));

        for column in self.columns {
            fields.push(StructField::new(
                column.name.to_string(),
                column.ty.kernel_type(),
                column.nullable,
            ));
        }

        fields
    }

    fn source_arrow_schema(&self) -> SchemaRef {
        let mut fields = Vec::with_capacity(2 + self.columns.len() * 2);
        fields.push(Field::new(self.primary_key, DataType::Int64, false));
        fields.push(Field::new("op", DataType::Utf8, false));

        for column in self.columns {
            fields.push(column.arrow_field());
        }
        for column in self.columns {
            fields.push(Field::new(
                presence_field_name(column.name),
                DataType::Boolean,
                false,
            ));
        }

        Arc::new(Schema::new(fields))
    }
}

/// Logical tables we track from GitLab.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TableKind {
    Users,
    Namespaces,
    Projects,
    Issues,
    MergeRequests,
    MergeRequestsClosingIssues,
    IssueLinks,
    Notes,
}

impl TableKind {
    pub const fn all() -> &'static [TableKind] {
        &[
            TableKind::Users,
            TableKind::Namespaces,
            TableKind::Projects,
            TableKind::Issues,
            TableKind::MergeRequests,
            TableKind::MergeRequestsClosingIssues,
            TableKind::IssueLinks,
            TableKind::Notes,
        ]
    }

    pub fn table_name(self) -> &'static str {
        self.spec().name
    }

    pub fn spec(self) -> &'static TableSpec {
        match self {
            TableKind::Users => &USERS_TABLE,
            TableKind::Namespaces => &NAMESPACES_TABLE,
            TableKind::Projects => &PROJECTS_TABLE,
            TableKind::Issues => &ISSUES_TABLE,
            TableKind::MergeRequests => &MERGE_REQUESTS_TABLE,
            TableKind::MergeRequestsClosingIssues => &MR_CLOSES_ISSUES_TABLE,
            TableKind::IssueLinks => &ISSUE_LINKS_TABLE,
            TableKind::Notes => &NOTES_TABLE,
        }
    }
}

/// Value stored for a column (non-null).
#[derive(Debug, Clone, PartialEq)]
pub enum ColumnValue {
    Int64(i64),
    Boolean(bool),
    String(String),
    Int64List(Vec<i64>),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RowOp {
    Upsert,
    Delete,
}

#[derive(Debug, Clone)]
pub struct ColumnUpdate {
    pub name: &'static str,
    pub value: Option<ColumnValue>,
}

#[derive(Debug, Clone)]
pub struct RawChange {
    pub key: i64,
    pub op: RowOp,
    pub updates: Vec<ColumnUpdate>,
}

impl RawChange {
    pub fn upsert(key: i64) -> Self {
        Self {
            key,
            op: RowOp::Upsert,
            updates: Vec::new(),
        }
    }

    pub fn delete(key: i64) -> Self {
        Self {
            key,
            op: RowOp::Delete,
            updates: Vec::new(),
        }
    }

    pub fn set(mut self, name: &'static str, value: Option<ColumnValue>) -> Self {
        self.updates.push(ColumnUpdate { name, value });
        self
    }

    pub fn push_update(&mut self, name: &'static str, value: Option<ColumnValue>) {
        self.updates.push(ColumnUpdate { name, value });
    }

    fn value_for(&self, column: &str) -> Option<&ColumnUpdate> {
        self.updates.iter().find(|update| update.name == column)
    }
}

/// Builder that collects Arrow arrays for a single column type.
struct ColumnArrayBuilder {
    ty: ColumnType,
    bool_values: Vec<Option<bool>>,
    int64_values: Vec<Option<i64>>,
    string_values: Vec<Option<String>>,
    list_values: Vec<Option<Vec<i64>>>,
}

impl ColumnArrayBuilder {
    fn new(ty: ColumnType, capacity: usize) -> Self {
        Self {
            ty,
            bool_values: Vec::with_capacity(capacity),
            int64_values: Vec::with_capacity(capacity),
            string_values: Vec::with_capacity(capacity),
            list_values: Vec::with_capacity(capacity),
        }
    }

    fn push_value(&mut self, value: Option<&ColumnValue>) {
        match self.ty {
            ColumnType::Boolean => self.bool_values.push(value.and_then(|val| match val {
                ColumnValue::Boolean(b) => Some(*b),
                _ => None,
            })),
            ColumnType::Int64 => self.int64_values.push(value.and_then(|val| match val {
                ColumnValue::Int64(v) => Some(*v),
                _ => None,
            })),
            ColumnType::String => self.string_values.push(value.and_then(|val| match val {
                ColumnValue::String(v) => Some(v.clone()),
                _ => None,
            })),
            ColumnType::Int64List => self.list_values.push(value.and_then(|val| match val {
                ColumnValue::Int64List(values) => Some(values.clone()),
                _ => None,
            })),
        }
    }

    fn push_null(&mut self) {
        self.push_value(None);
    }

    fn build(self) -> ArrayRef {
        match self.ty {
            ColumnType::Boolean => Arc::new(BooleanArray::from(self.bool_values)) as ArrayRef,
            ColumnType::Int64 => Arc::new(Int64Array::from(self.int64_values)) as ArrayRef,
            ColumnType::String => Arc::new(StringArray::from(self.string_values)) as ArrayRef,
            ColumnType::Int64List => {
                let iter = self
                    .list_values
                    .into_iter()
                    .map(|opt| opt.map(|vals| vals.into_iter().map(Some)));
                Arc::new(ListArray::from_iter_primitive::<Int64Type, _, _>(iter)) as ArrayRef
            }
        }
    }
}

fn presence_field_name(column: &str) -> String {
    format!("{}_present", column)
}

pub struct DeltaLakeWriter {
    delta_root: PathBuf,
}

impl DeltaLakeWriter {
    pub fn new(delta_root: PathBuf) -> Self {
        Self { delta_root }
    }

    fn table_path(&self, table: TableKind) -> PathBuf {
        self.delta_root.join(table.spec().name)
    }

    pub async fn apply_changes(&self, table: TableKind, changes: Vec<RawChange>) -> Result<()> {
        if changes.is_empty() {
            return Ok(());
        }

        let spec = table.spec();
        let batch = self.build_source_batch(spec, &changes)?;

        let table_path = self.table_path(table);
        let uri = table_path.to_string_lossy();
        let delta_table = match DeltaTableBuilder::from_uri(&uri).load().await {
            Ok(table) => table,
            Err(_) => self.create_table(&uri, spec).await?,
        };

        let ctx = SessionContext::new();
        let source_df = ctx.read_batch(batch.clone())?;

        let predicate = build_merge_predicate(spec);

        let mut merge_builder = DeltaOps(delta_table)
            .merge(source_df, predicate.as_str())
            .with_source_alias("source")
            .with_target_alias("target");

        merge_builder =
            merge_builder.when_matched_delete(|delete| delete.predicate("source.op = 'DELETE'"))?;

        merge_builder = merge_builder.when_matched_update(|mut update| {
            update = update.predicate("source.op != 'DELETE'");
            for column in spec.columns {
                let expr = format!(
                    "CASE WHEN source.{col}_present THEN source.{col} ELSE target.{col} END",
                    col = column.name
                );
                update = update.update(column.name, expr);
            }
            update
        })?;

        merge_builder = merge_builder.when_not_matched_insert(|mut insert| {
            insert = insert.predicate("source.op != 'DELETE'");
            insert = insert.set(spec.primary_key, format!("source.{}", spec.primary_key));
            for column in spec.columns {
                insert = insert.set(column.name, format!("source.{}", column.name));
            }
            insert
        })?;

        merge_builder.await?;
        Ok(())
    }

    fn build_source_batch(&self, spec: &TableSpec, changes: &[RawChange]) -> Result<RecordBatch> {
        let len = changes.len();
        let schema = spec.source_arrow_schema();

        let mut pk_values = Vec::with_capacity(len);
        let mut op_values = Vec::with_capacity(len);

        let mut column_builders: HashMap<&'static str, ColumnArrayBuilder> = spec
            .columns
            .iter()
            .map(|column| (column.name, ColumnArrayBuilder::new(column.ty, len)))
            .collect();

        let mut presence_values: HashMap<&'static str, Vec<bool>> = spec
            .columns
            .iter()
            .map(|column| (column.name, Vec::with_capacity(len)))
            .collect();

        for change in changes {
            pk_values.push(change.key);
            match change.op {
                RowOp::Upsert => op_values.push("UPSERT".to_string()),
                RowOp::Delete => op_values.push("DELETE".to_string()),
            }

            for column in spec.columns {
                let builder = column_builders
                    .get_mut(column.name)
                    .expect("missing column builder");
                let presence = presence_values
                    .get_mut(column.name)
                    .expect("missing presence vector");

                if let Some(update) = change.value_for(column.name) {
                    presence.push(true);
                    match &update.value {
                        Some(value) => builder.push_value(Some(value)),
                        None => builder.push_null(),
                    }
                } else {
                    presence.push(false);
                    builder.push_null();
                }
            }
        }

        let mut columns: Vec<ArrayRef> = Vec::with_capacity(schema.fields().len());
        columns.push(Arc::new(Int64Array::from(pk_values)) as ArrayRef);
        columns.push(Arc::new(StringArray::from(op_values)) as ArrayRef);

        for column in spec.columns {
            let builder = column_builders.remove(column.name).unwrap();
            columns.push(builder.build());
        }
        for column in spec.columns {
            let presence = presence_values.remove(column.name).unwrap();
            columns.push(Arc::new(BooleanArray::from(presence)) as ArrayRef);
        }

        RecordBatch::try_new(schema, columns).context("Failed to construct MERGE batch")
    }

    async fn create_table(&self, uri: &str, spec: &TableSpec) -> Result<DeltaTable> {
        let partition_cols: Vec<String> = spec
            .partition_columns
            .iter()
            .map(|s| s.to_string())
            .collect();

        let mut builder = CreateBuilder::new()
            .with_location(uri)
            .with_columns(spec.delta_fields());

        if !partition_cols.is_empty() {
            builder = builder.with_partition_columns(partition_cols);
        }

        builder.await.context("Failed to create Delta table")
    }
}

fn build_merge_predicate(spec: &TableSpec) -> String {
    format!("target.{pk} = source.{pk}", pk = spec.primary_key)
}

// ---- Table definitions --------------------------------------------------

static USERS_COLUMNS: &[ColumnSpec] = &[
    ColumnSpec::new("username", ColumnType::String, true),
    ColumnSpec::new("name", ColumnType::String, true),
    ColumnSpec::new("email", ColumnType::String, true),
    ColumnSpec::new("state", ColumnType::String, true),
    ColumnSpec::new("admin", ColumnType::Boolean, true),
    ColumnSpec::new("organization_id", ColumnType::Int64, true),
    ColumnSpec::new("created_at", ColumnType::String, true),
    ColumnSpec::new("updated_at", ColumnType::String, true),
];

static USERS_TABLE: TableSpec = TableSpec {
    name: "users",
    primary_key: "id",
    columns: USERS_COLUMNS,
    partition_columns: &[],
};

static NAMESPACES_COLUMNS: &[ColumnSpec] = &[
    ColumnSpec::new("name", ColumnType::String, true),
    ColumnSpec::new("path", ColumnType::String, true),
    ColumnSpec::new("description", ColumnType::String, true),
    ColumnSpec::new("type", ColumnType::String, true),
    ColumnSpec::new("visibility_level", ColumnType::Int64, true),
    ColumnSpec::new("traversal_ids", ColumnType::Int64List, false),
    ColumnSpec::new("parent_id", ColumnType::Int64, true),
    ColumnSpec::new("organization_id", ColumnType::Int64, true),
    ColumnSpec::new("created_at", ColumnType::String, true),
    ColumnSpec::new("updated_at", ColumnType::String, true),
];

static NAMESPACES_TABLE: TableSpec = TableSpec {
    name: "namespaces",
    primary_key: "id",
    columns: NAMESPACES_COLUMNS,
    partition_columns: &[],
};

static PROJECTS_COLUMNS: &[ColumnSpec] = &[
    ColumnSpec::new("name", ColumnType::String, true),
    ColumnSpec::new("path", ColumnType::String, true),
    ColumnSpec::new("namespace_id", ColumnType::Int64, true),
    ColumnSpec::new("visibility_level", ColumnType::Int64, true),
    ColumnSpec::new("description", ColumnType::String, true),
    ColumnSpec::new("archived", ColumnType::Boolean, true),
    ColumnSpec::new("created_at", ColumnType::String, true),
    ColumnSpec::new("updated_at", ColumnType::String, true),
    ColumnSpec::new("last_activity_at", ColumnType::String, true),
];

static PROJECTS_TABLE: TableSpec = TableSpec {
    name: "projects",
    primary_key: "id",
    columns: PROJECTS_COLUMNS,
    partition_columns: &[],
};

static ISSUES_COLUMNS: &[ColumnSpec] = &[
    ColumnSpec::new("title", ColumnType::String, true),
    ColumnSpec::new("description", ColumnType::String, true),
    ColumnSpec::new("project_id", ColumnType::Int64, true),
    ColumnSpec::new("namespace_id", ColumnType::Int64, true),
    ColumnSpec::new("author_id", ColumnType::Int64, true),
    ColumnSpec::new("state_id", ColumnType::Int64, true),
    ColumnSpec::new("iid", ColumnType::Int64, true),
    ColumnSpec::new("confidential", ColumnType::Boolean, true),
    ColumnSpec::new("created_at", ColumnType::String, true),
    ColumnSpec::new("updated_at", ColumnType::String, true),
    ColumnSpec::new("closed_at", ColumnType::String, true),
    ColumnSpec::new("closed_by_id", ColumnType::Int64, true),
    ColumnSpec::new("due_date", ColumnType::String, true),
];

static ISSUES_TABLE: TableSpec = TableSpec {
    name: "issues",
    primary_key: "id",
    columns: ISSUES_COLUMNS,
    partition_columns: &["namespace_id"],
};

static MERGE_REQUESTS_COLUMNS: &[ColumnSpec] = &[
    ColumnSpec::new("title", ColumnType::String, true),
    ColumnSpec::new("description", ColumnType::String, true),
    ColumnSpec::new("target_project_id", ColumnType::Int64, true),
    ColumnSpec::new("source_project_id", ColumnType::Int64, true),
    ColumnSpec::new("author_id", ColumnType::Int64, true),
    ColumnSpec::new("state_id", ColumnType::Int64, true),
    ColumnSpec::new("iid", ColumnType::Int64, true),
    ColumnSpec::new("draft", ColumnType::Boolean, true),
    ColumnSpec::new("source_branch", ColumnType::String, true),
    ColumnSpec::new("target_branch", ColumnType::String, true),
    ColumnSpec::new("merge_status", ColumnType::String, true),
    ColumnSpec::new("created_at", ColumnType::String, true),
    ColumnSpec::new("updated_at", ColumnType::String, true),
    ColumnSpec::new("merged_at", ColumnType::String, true),
];

static MERGE_REQUESTS_TABLE: TableSpec = TableSpec {
    name: "merge_requests",
    primary_key: "id",
    columns: MERGE_REQUESTS_COLUMNS,
    partition_columns: &["target_project_id"],
};

static MR_CLOSES_ISSUES_COLUMNS: &[ColumnSpec] = &[
    ColumnSpec::new("merge_request_id", ColumnType::Int64, true),
    ColumnSpec::new("issue_id", ColumnType::Int64, true),
    ColumnSpec::new("project_id", ColumnType::Int64, true),
    ColumnSpec::new("from_mr_description", ColumnType::Boolean, true),
    ColumnSpec::new("created_at", ColumnType::String, true),
];

static MR_CLOSES_ISSUES_TABLE: TableSpec = TableSpec {
    name: "merge_requests_closing_issues",
    primary_key: "id",
    columns: MR_CLOSES_ISSUES_COLUMNS,
    partition_columns: &["project_id"],
};

static ISSUE_LINKS_COLUMNS: &[ColumnSpec] = &[
    ColumnSpec::new("source_id", ColumnType::Int64, true),
    ColumnSpec::new("target_id", ColumnType::Int64, true),
    ColumnSpec::new("link_type", ColumnType::Int64, true),
    ColumnSpec::new("namespace_id", ColumnType::Int64, true),
    ColumnSpec::new("created_at", ColumnType::String, true),
];

static ISSUE_LINKS_TABLE: TableSpec = TableSpec {
    name: "issue_links",
    primary_key: "id",
    columns: ISSUE_LINKS_COLUMNS,
    partition_columns: &["namespace_id"],
};

static NOTES_COLUMNS: &[ColumnSpec] = &[
    ColumnSpec::new("note", ColumnType::String, true),
    ColumnSpec::new("noteable_type", ColumnType::String, true),
    ColumnSpec::new("noteable_id", ColumnType::Int64, true),
    ColumnSpec::new("author_id", ColumnType::Int64, true),
    ColumnSpec::new("project_id", ColumnType::Int64, true),
    ColumnSpec::new("namespace_id", ColumnType::Int64, true),
    ColumnSpec::new("system", ColumnType::Boolean, true),
    ColumnSpec::new("confidential", ColumnType::Boolean, true),
    ColumnSpec::new("internal", ColumnType::Boolean, true),
    ColumnSpec::new("created_at", ColumnType::String, true),
    ColumnSpec::new("updated_at", ColumnType::String, true),
];

static NOTES_TABLE: TableSpec = TableSpec {
    name: "notes",
    primary_key: "id",
    columns: NOTES_COLUMNS,
    partition_columns: &["namespace_id"],
};

// ---- Tests --------------------------------------------------------------

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::*;
    use deltalake::arrow::datatypes::DataType;
    use deltalake::datafusion::prelude::SessionContext;
    use deltalake::delta_datafusion::{DeltaScanConfigBuilder, DeltaTableProvider};
    use tempfile::tempdir;

    fn string_value(row: &HashMap<String, Option<String>>, key: &str) -> Option<String> {
        row.get(key).cloned().unwrap_or(None)
    }

    fn bool_value(row: &HashMap<String, Option<String>>, key: &str) -> Option<bool> {
        row.get(key)
            .cloned()
            .unwrap_or(None)
            .and_then(|v| match v.as_str() {
                "true" => Some(true),
                "false" => Some(false),
                _ => None,
            })
    }

    fn int_value(row: &HashMap<String, Option<String>>, key: &str) -> Option<i64> {
        row.get(key)
            .cloned()
            .unwrap_or(None)
            .and_then(|v| v.parse::<i64>().ok())
    }

    async fn collect_rows(path: &Path) -> Result<Vec<HashMap<String, Option<String>>>> {
        let uri = path.to_string_lossy().to_string();
        let mut table = DeltaTableBuilder::from_uri(&uri).load().await?;
        table.update().await?;

        let snapshot_state = table.snapshot()?.clone();
        let scan_config = DeltaScanConfigBuilder::new().build(&snapshot_state)?;
        let provider = DeltaTableProvider::try_new(snapshot_state, table.log_store(), scan_config)?;

        let ctx = SessionContext::new();
        ctx.register_table("delta_table", Arc::new(provider))?;
        let batches = ctx
            .sql("SELECT * FROM delta_table")
            .await?
            .collect()
            .await?;

        let mut rows = Vec::new();
        for batch in batches {
            for row in 0..batch.num_rows() {
                let mut map = HashMap::new();
                for (idx, field) in batch.schema().fields().iter().enumerate() {
                    let column = batch.column(idx);
                    let value = value_as_string(column, row, field.name());
                    map.insert(field.name().to_string(), value);
                }
                rows.push(map);
            }
        }

        Ok(rows)
    }

    fn value_as_string(column: &ArrayRef, row: usize, name: &str) -> Option<String> {
        if column.is_null(row) {
            return None;
        }

        match column.data_type() {
            DataType::Utf8 => Some(
                column
                    .as_any()
                    .downcast_ref::<StringArray>()
                    .expect("utf8 column")
                    .value(row)
                    .to_string(),
            ),
            DataType::Boolean => Some(
                column
                    .as_any()
                    .downcast_ref::<BooleanArray>()
                    .expect("bool column")
                    .value(row)
                    .to_string(),
            ),
            DataType::Int64 => Some(
                column
                    .as_any()
                    .downcast_ref::<Int64Array>()
                    .expect("int64 column")
                    .value(row)
                    .to_string(),
            ),
            other => panic!("unsupported data type {other:?} for column {name}"),
        }
    }

    #[tokio::test]
    async fn issues_upsert_and_delete() {
        let dir = tempdir().unwrap();
        let writer = DeltaLakeWriter::new(dir.path().into());

        let insert = RawChange::upsert(1)
            .set("title", Some(ColumnValue::String("Initial".into())))
            .set("description", Some(ColumnValue::String("Original".into())))
            .set("project_id", Some(ColumnValue::Int64(10)))
            .set("namespace_id", Some(ColumnValue::Int64(99)))
            .set("author_id", Some(ColumnValue::Int64(50)))
            .set("state_id", Some(ColumnValue::Int64(1)))
            .set("confidential", Some(ColumnValue::Boolean(false)));

        writer
            .apply_changes(TableKind::Issues, vec![insert])
            .await
            .unwrap();

        let update = RawChange::upsert(1)
            .set("title", Some(ColumnValue::String("Updated".into())))
            .set("confidential", Some(ColumnValue::Boolean(true)));

        writer
            .apply_changes(TableKind::Issues, vec![update])
            .await
            .unwrap();

        let rows = collect_rows(&writer.table_path(TableKind::Issues))
            .await
            .unwrap();
        assert_eq!(rows.len(), 1);
        let row = &rows[0];
        assert_eq!(string_value(row, "title").as_deref(), Some("Updated"));
        assert_eq!(
            string_value(row, "description").as_deref(),
            Some("Original")
        );
        assert_eq!(bool_value(row, "confidential"), Some(true));

        let delete = RawChange::delete(1);
        writer
            .apply_changes(TableKind::Issues, vec![delete])
            .await
            .unwrap();

        let rows = collect_rows(&writer.table_path(TableKind::Issues))
            .await
            .unwrap();
        assert!(rows.is_empty());
    }

    #[tokio::test]
    async fn notes_nullable_confidential() {
        let dir = tempdir().unwrap();
        let writer = DeltaLakeWriter::new(dir.path().into());

        let insert = RawChange::upsert(10)
            .set("note", Some(ColumnValue::String("first".into())))
            .set("noteable_type", Some(ColumnValue::String("Issue".into())))
            .set("noteable_id", Some(ColumnValue::Int64(100)))
            .set("project_id", Some(ColumnValue::Int64(20)))
            .set("namespace_id", Some(ColumnValue::Int64(5)))
            .set("system", Some(ColumnValue::Boolean(false)))
            .set("confidential", Some(ColumnValue::Boolean(false)));

        writer
            .apply_changes(TableKind::Notes, vec![insert])
            .await
            .unwrap();

        let update = RawChange::upsert(10)
            .set("note", Some(ColumnValue::String("second".into())))
            .set("confidential", None);

        writer
            .apply_changes(TableKind::Notes, vec![update])
            .await
            .unwrap();

        let rows = collect_rows(&writer.table_path(TableKind::Notes))
            .await
            .unwrap();
        assert_eq!(rows.len(), 1);
        let row = &rows[0];
        assert_eq!(string_value(row, "note").as_deref(), Some("second"));
        assert!(bool_value(row, "confidential").is_none());
    }

    #[tokio::test]
    async fn merge_requests_partition_predicate() {
        let dir = tempdir().unwrap();
        let writer = DeltaLakeWriter::new(dir.path().into());

        let changes = vec![
            RawChange::upsert(5)
                .set("title", Some(ColumnValue::String("MR".into())))
                .set("target_project_id", Some(ColumnValue::Int64(1)))
                .set("source_project_id", Some(ColumnValue::Int64(2)))
                .set("state_id", Some(ColumnValue::Int64(1)))
                .set("draft", Some(ColumnValue::Boolean(false)))
                .set("source_branch", Some(ColumnValue::String("feature".into())))
                .set("target_branch", Some(ColumnValue::String("main".into()))),
            RawChange::upsert(6)
                .set("title", Some(ColumnValue::String("MR2".into())))
                .set("target_project_id", Some(ColumnValue::Int64(2)))
                .set("state_id", Some(ColumnValue::Int64(1)))
                .set("draft", Some(ColumnValue::Boolean(false)))
                .set("source_branch", Some(ColumnValue::String("feature".into())))
                .set("target_branch", Some(ColumnValue::String("main".into()))),
        ];

        writer
            .apply_changes(TableKind::MergeRequests, changes)
            .await
            .unwrap();

        let rows = collect_rows(&writer.table_path(TableKind::MergeRequests))
            .await
            .unwrap();
        assert_eq!(rows.len(), 2);
        assert!(rows.iter().any(|row| int_value(row, "id") == Some(5)));
        assert!(rows.iter().any(|row| int_value(row, "id") == Some(6)));
    }
}
