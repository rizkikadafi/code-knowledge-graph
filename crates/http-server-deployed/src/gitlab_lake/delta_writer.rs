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

use crate::gitlab_lake::tables::*;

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
    pub primary_key: &'static [&'static str],
    pub columns: &'static [ColumnSpec],
    pub partition_columns: &'static [&'static str],
}

impl TableSpec {
    fn delta_fields(&self) -> Vec<StructField> {
        use tracing::info;

        let mut fields = Vec::with_capacity(self.primary_key.len() + self.columns.len());

        info!(
            table = %self.name,
            primary_keys = ?self.primary_key,
            column_count = self.columns.len(),
            "delta_fields: Starting schema generation"
        );

        for pk in self.primary_key {
            info!(
                table = %self.name,
                field = pk,
                field_type = "LONG",
                nullable = false,
                "delta_fields: Adding primary key field"
            );
            fields.push(StructField::new(
                pk.to_string(),
                KernelDataType::LONG,
                false,
            ));
        }

        for column in self.columns {
            // Skip columns that are already in the primary key to avoid duplicates
            if !self.primary_key.contains(&column.name) {
                fields.push(StructField::new(
                    column.name.to_string(),
                    column.ty.kernel_type(),
                    column.nullable,
                ));
            } else {
                info!(
                    table = %self.name,
                    field = column.name,
                    "delta_fields: SKIPPING column (already in primary key)"
                );
            }
        }

        let field_names: Vec<&String> = fields.iter().map(|f| f.name()).collect();
        info!(
            table = %self.name,
            final_field_count = fields.len(),
            final_fields = ?field_names,
            "delta_fields: Schema generation complete"
        );

        fields
    }

    fn source_arrow_schema(&self) -> SchemaRef {
        let mut fields = Vec::with_capacity(self.primary_key.len() + 1 + self.columns.len() * 2);

        for pk in self.primary_key {
            fields.push(Field::new(*pk, DataType::Int64, false));
        }
        fields.push(Field::new("op", DataType::Utf8, false));

        // Skip columns that are already in the primary key to avoid duplicates
        for column in self.columns {
            if !self.primary_key.contains(&column.name) {
                fields.push(column.arrow_field());
            }
        }
        for column in self.columns {
            if !self.primary_key.contains(&column.name) {
                fields.push(Field::new(
                    presence_field_name(column.name),
                    DataType::Boolean,
                    false,
                ));
            }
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
    Members,
    IssueAssignees,
    MergeRequestAssignees,
    MergeRequestReviewers,
    Epics,
    EpicIssues,
    EpicUserMentions,
    RelatedEpicLinks,
    Events,
    PushEventPayloads,
    CiPipelines,
    CiStages,
    CiBuilds,
    CiPipelineVariables,
    CiRunnerMachineBuilds,
    CiRunningBuilds,
    CiRunners,
    CiRunnerMachines,
    CiRunnerProjects,
    CiRunnerNamespaces,
    CiRunnerTaggings,
    CiPipelineMetadata,
    Vulnerabilities,
    VulnerabilityOccurrences,
    VulnerabilityScanners,
    VulnerabilityIdentifiers,
    VulnerabilityFeedback,
    VulnerabilityMergeRequestLinks,
    VulnerabilityIssueLinks,
    VulnerabilityReads,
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
            TableKind::Members,
            TableKind::IssueAssignees,
            TableKind::MergeRequestAssignees,
            TableKind::MergeRequestReviewers,
            TableKind::Epics,
            TableKind::EpicIssues,
            TableKind::EpicUserMentions,
            TableKind::RelatedEpicLinks,
            TableKind::Events,
            TableKind::PushEventPayloads,
            TableKind::CiPipelines,
            TableKind::CiStages,
            TableKind::CiBuilds,
            TableKind::CiPipelineVariables,
            TableKind::CiRunnerMachineBuilds,
            TableKind::CiRunningBuilds,
            TableKind::CiRunners,
            TableKind::CiRunnerMachines,
            TableKind::CiRunnerProjects,
            TableKind::CiRunnerNamespaces,
            TableKind::CiRunnerTaggings,
            TableKind::CiPipelineMetadata,
            TableKind::Vulnerabilities,
            TableKind::VulnerabilityOccurrences,
            TableKind::VulnerabilityScanners,
            TableKind::VulnerabilityIdentifiers,
            TableKind::VulnerabilityFeedback,
            TableKind::VulnerabilityMergeRequestLinks,
            TableKind::VulnerabilityIssueLinks,
            TableKind::VulnerabilityReads,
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
            TableKind::Members => &MEMBERS_TABLE,
            TableKind::IssueAssignees => &ISSUE_ASSIGNEES_TABLE,
            TableKind::MergeRequestAssignees => &MERGE_REQUEST_ASSIGNEES_TABLE,
            TableKind::MergeRequestReviewers => &MERGE_REQUEST_REVIEWERS_TABLE,
            TableKind::Epics => &EPICS_TABLE,
            TableKind::EpicIssues => &EPIC_ISSUES_TABLE,
            TableKind::EpicUserMentions => &EPIC_USER_MENTIONS_TABLE,
            TableKind::RelatedEpicLinks => &RELATED_EPIC_LINKS_TABLE,
            TableKind::Events => &EVENTS_TABLE,
            TableKind::PushEventPayloads => &PUSH_EVENT_PAYLOADS_TABLE,
            TableKind::CiPipelines => &CI_PIPELINES_TABLE,
            TableKind::CiStages => &CI_STAGES_TABLE,
            TableKind::CiBuilds => &CI_BUILDS_TABLE,
            TableKind::CiPipelineVariables => &CI_PIPELINE_VARIABLES_TABLE,
            TableKind::CiRunnerMachineBuilds => &CI_RUNNER_MACHINE_BUILDS_TABLE,
            TableKind::CiRunningBuilds => &CI_RUNNING_BUILDS_TABLE,
            TableKind::CiRunners => &CI_RUNNERS_TABLE,
            TableKind::CiRunnerMachines => &CI_RUNNER_MACHINES_TABLE,
            TableKind::CiRunnerProjects => &CI_RUNNER_PROJECTS_TABLE,
            TableKind::CiRunnerNamespaces => &CI_RUNNER_NAMESPACES_TABLE,
            TableKind::CiRunnerTaggings => &CI_RUNNER_TAGGINGS_TABLE,
            TableKind::CiPipelineMetadata => &CI_PIPELINE_METADATA_TABLE,
            TableKind::Vulnerabilities => &VULNERABILITIES_TABLE,
            TableKind::VulnerabilityOccurrences => &VULNERABILITY_OCCURRENCES_TABLE,
            TableKind::VulnerabilityScanners => &VULNERABILITY_SCANNERS_TABLE,
            TableKind::VulnerabilityIdentifiers => &VULNERABILITY_IDENTIFIERS_TABLE,
            TableKind::VulnerabilityFeedback => &VULNERABILITY_FEEDBACK_TABLE,
            TableKind::VulnerabilityMergeRequestLinks => &VULNERABILITY_MERGE_REQUEST_LINKS_TABLE,
            TableKind::VulnerabilityIssueLinks => &VULNERABILITY_ISSUE_LINKS_TABLE,
            TableKind::VulnerabilityReads => &VULNERABILITY_READS_TABLE,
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
    pub composite_key: HashMap<&'static str, i64>,
    pub op: RowOp,
    pub updates: Vec<ColumnUpdate>,
}

impl RawChange {
    pub fn upsert(key: i64) -> Self {
        Self {
            key,
            composite_key: HashMap::new(),
            op: RowOp::Upsert,
            updates: Vec::new(),
        }
    }

    pub fn delete(key: i64) -> Self {
        Self {
            key,
            composite_key: HashMap::new(),
            op: RowOp::Delete,
            updates: Vec::new(),
        }
    }

    pub fn with_composite_key(mut self, key_name: &'static str, value: i64) -> Self {
        self.composite_key.insert(key_name, value);
        self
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
    session: Arc<SessionContext>,
}

impl DeltaLakeWriter {
    pub fn new(delta_root: PathBuf) -> Self {
        Self {
            delta_root,
            session: Arc::new(SessionContext::new()),
        }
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

        let source_df = self.session.read_batch(batch.clone())?;

        let predicate = build_merge_predicate(spec);

        let mut merge_builder = DeltaOps(delta_table)
            .merge(source_df, predicate.as_str())
            .with_source_alias("source")
            .with_target_alias("target");

        merge_builder =
            merge_builder.when_matched_delete(|delete| delete.predicate("source.op = 'DELETE'"))?;

        merge_builder = merge_builder.when_matched_update(|mut update| {
            update = update.predicate("source.op != 'DELETE'");
            // Skip primary key columns as they cannot be updated
            for column in spec.columns {
                if !spec.primary_key.contains(&column.name) {
                    let expr = format!(
                        "CASE WHEN source.{col}_present THEN source.{col} ELSE target.{col} END",
                        col = column.name
                    );
                    update = update.update(column.name, expr);
                }
            }
            update
        })?;

        merge_builder = merge_builder.when_not_matched_insert(|mut insert| {
            insert = insert.predicate("source.op != 'DELETE'");
            for pk in spec.primary_key {
                insert = insert.set(*pk, format!("source.{}", pk));
            }
            // Skip primary key columns as they're already set above
            for column in spec.columns {
                if !spec.primary_key.contains(&column.name) {
                    insert = insert.set(column.name, format!("source.{}", column.name));
                }
            }
            insert
        })?;

        merge_builder.await?;
        Ok(())
    }

    fn build_source_batch(&self, spec: &TableSpec, changes: &[RawChange]) -> Result<RecordBatch> {
        let len = changes.len();
        let schema = spec.source_arrow_schema();

        let mut pk_values: HashMap<&'static str, Vec<i64>> = spec
            .primary_key
            .iter()
            .map(|pk| (*pk, Vec::with_capacity(len)))
            .collect();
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
            // Handle composite keys
            // If composite_key is empty, treat as single-key table using the key field
            if change.composite_key.is_empty() {
                // Single primary key - use the key field
                if spec.primary_key.len() != 1 {
                    panic!(
                        "Table {} has {} primary keys but RawChange has no composite_key set. Use with_composite_key() to set all key fields.",
                        spec.name, spec.primary_key.len()
                    );
                }
                pk_values
                    .get_mut(spec.primary_key[0])
                    .unwrap()
                    .push(change.key);
            } else {
                // Composite key - use composite_key map for all keys
                for pk in spec.primary_key {
                    let value = change.composite_key.get(pk).copied().unwrap_or_else(|| {
                        panic!(
                            "Missing composite key field '{}' for table {}",
                            pk, spec.name
                        )
                    });
                    pk_values.get_mut(pk).unwrap().push(value);
                }
            }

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
        for pk in spec.primary_key {
            let values = pk_values.remove(pk).unwrap();
            columns.push(Arc::new(Int64Array::from(values)) as ArrayRef);
        }
        columns.push(Arc::new(StringArray::from(op_values)) as ArrayRef);

        // Skip columns that are already in the primary key to match the schema
        for column in spec.columns {
            if !spec.primary_key.contains(&column.name) {
                let builder = column_builders.remove(column.name).unwrap();
                columns.push(builder.build());
            }
        }
        for column in spec.columns {
            if !spec.primary_key.contains(&column.name) {
                let presence = presence_values.remove(column.name).unwrap();
                columns.push(Arc::new(BooleanArray::from(presence)) as ArrayRef);
            }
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
    spec.primary_key
        .iter()
        .map(|pk| format!("target.{pk} = source.{pk}"))
        .collect::<Vec<_>>()
        .join(" and ")
}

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
