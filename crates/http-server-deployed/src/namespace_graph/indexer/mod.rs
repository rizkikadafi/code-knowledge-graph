use std::collections::HashSet;
use std::fs::File;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use anyhow::{Context, Result};
use arrow::compute::{filter_record_batch, is_not_null};
use arrow::datatypes::Schema;
use database::schema::types::{NodeTable, RelationshipTable};
use deltalake::datafusion::prelude::SessionContext;
use deltalake::delta_datafusion::{DeltaScanConfigBuilder, DeltaTableProvider};
use deltalake::DeltaTableBuilder;
use parquet::arrow::ArrowWriter;
use parquet::basic::Compression;
use parquet::file::properties::WriterProperties;

use crate::namespace_graph::transformations::{
    apply_pipeline, build_node_pipeline, build_relationship_pipeline, TransformationPipeline,
};

mod branches;
mod ci;
mod epics;
mod issues;
mod merge_requests;
mod namespaces;
mod notes;
mod vulnerabilities;

use branches::extract_branch_relationships;
use ci::CiIndexData;
use epics::extract_epic_relationships;
pub use issues::extract_issue_relationships;
pub use merge_requests::extract_mr_relationships;
pub use namespaces::{
    extract_group_members, extract_groups, extract_project_members, extract_projects, extract_users,
};
pub use notes::extract_notes;
use vulnerabilities::VulnerabilityIndexData;

pub struct NamespaceIndexer {
    delta_root: PathBuf,
    session: Arc<SessionContext>,
    registered_tables: Mutex<HashSet<String>>,
}

#[allow(dead_code)]
pub struct GroupIndexData {
    pub groups_path: PathBuf,
    pub group_relationships_path: PathBuf,
    pub projects_path: PathBuf,
    pub project_relationships_path: PathBuf,
    pub users_path: PathBuf,
    pub project_member_relationships_path: PathBuf,
    pub group_member_relationships_path: PathBuf,
    pub issues_path: PathBuf,
    pub issue_descriptions_path: PathBuf,
    pub issue_notes_path: PathBuf,
    pub issue_authors_path: PathBuf,
    pub issue_assignees_path: PathBuf,
    pub issue_project_path: PathBuf,
    pub issue_links_path: PathBuf,
    pub issue_description_rels_path: PathBuf,
    pub note_on_issue_path: PathBuf,
    pub issue_note_authors_path: PathBuf,
    pub merge_requests_path: PathBuf,
    pub mr_descriptions_path: PathBuf,
    pub mr_notes_path: PathBuf,
    pub mr_authors_path: PathBuf,
    pub mr_assignees_path: PathBuf,
    pub mr_reviewers_path: PathBuf,
    pub mr_project_path: PathBuf,
    pub mr_closes_issues_path: PathBuf,
    pub mr_description_rels_path: PathBuf,
    pub note_on_mr_path: PathBuf,
    pub mr_note_authors_path: PathBuf,
    pub epics_path: PathBuf,
    pub epic_descriptions_path: PathBuf,
    pub epic_authors_path: PathBuf,
    pub epic_assignees_path: PathBuf,
    pub epic_group_path: PathBuf,
    pub epic_parent_path: PathBuf,
    pub epic_issue_path: PathBuf,
    pub epic_description_rels_path: PathBuf,
    pub related_epics_path: PathBuf,
    pub branches_path: PathBuf,
    pub project_branch_path: PathBuf,
    pub mr_source_branch_path: PathBuf,
    pub mr_target_branch_path: PathBuf,
    pub user_pushed_branch_path: PathBuf,
    pub ci: CiIndexData,
    pub vulnerabilities: VulnerabilityIndexData,
}

impl NamespaceIndexer {
    pub fn new(delta_root: impl AsRef<Path>) -> Self {
        Self {
            delta_root: delta_root.as_ref().to_path_buf(),
            session: Arc::new(SessionContext::new()),
            registered_tables: Mutex::new(HashSet::new()),
        }
    }

    pub fn delta_root(&self) -> &Path {
        &self.delta_root
    }

    pub async fn export_namespace(
        &self,
        _namespace_id: i64,
        output_dir: impl AsRef<Path>,
    ) -> Result<GroupIndexData> {
        let output_dir = output_dir.as_ref();
        std::fs::create_dir_all(output_dir).with_context(|| {
            format!("Failed to create output directory {}", output_dir.display())
        })?;

        let ctx = Arc::clone(&self.session);

        // Register all required delta tables
        self.register_delta_table("namespaces", self.delta_root.join("namespaces"))
            .await
            .context("Failed to register namespaces table")?;
        self.register_delta_table("projects", self.delta_root.join("projects"))
            .await
            .context("Failed to register projects table")?;
        self.register_delta_table("users", self.delta_root.join("users"))
            .await
            .context("Failed to register users table")?;
        self.register_delta_table("members", self.delta_root.join("members"))
            .await
            .context("Failed to register members table")?;
        self.register_delta_table("issues", self.delta_root.join("issues"))
            .await
            .context("Failed to register issues table")?;
        self.register_delta_table("merge_requests", self.delta_root.join("merge_requests"))
            .await
            .context("Failed to register merge_requests table")?;
        self.register_delta_table("issue_assignees", self.delta_root.join("issue_assignees"))
            .await
            .context("Failed to register issue_assignees table")?;
        self.register_delta_table(
            "merge_request_assignees",
            self.delta_root.join("merge_request_assignees"),
        )
        .await
        .context("Failed to register merge_request_assignees table")?;
        self.register_delta_table(
            "merge_request_reviewers",
            self.delta_root.join("merge_request_reviewers"),
        )
        .await
        .context("Failed to register merge_request_reviewers table")?;
        self.register_delta_table("issue_links", self.delta_root.join("issue_links"))
            .await
            .context("Failed to register issue_links table")?;
        self.register_delta_table(
            "merge_requests_closing_issues",
            self.delta_root.join("merge_requests_closing_issues"),
        )
        .await
        .context("Failed to register merge_requests_closing_issues table")?;
        self.register_delta_table("epics", self.delta_root.join("epics"))
            .await
            .context("Failed to register epics table")?;
        self.register_delta_table("epic_issues", self.delta_root.join("epic_issues"))
            .await
            .context("Failed to register epic_issues table")?;
        self.register_delta_table(
            "related_epic_links",
            self.delta_root.join("related_epic_links"),
        )
        .await
        .context("Failed to register related_epic_links table")?;

        let ci_tables = [
            ("p_ci_pipelines", "p_ci_pipelines"),
            ("p_ci_stages", "p_ci_stages"),
            ("p_ci_builds", "p_ci_builds"),
            ("p_ci_pipeline_variables", "p_ci_pipeline_variables"),
            ("p_ci_runner_machine_builds", "p_ci_runner_machine_builds"),
            ("ci_running_builds", "ci_running_builds"),
            ("ci_runners", "ci_runners"),
            ("ci_runner_machines", "ci_runner_machines"),
            ("ci_runner_projects", "ci_runner_projects"),
            ("ci_runner_namespaces", "ci_runner_namespaces"),
            ("ci_pipeline_metadata", "ci_pipeline_metadata"),
        ];

        for (table_name, description) in ci_tables {
            let path = self.delta_root.join(table_name);
            if path.exists() && path.join("_delta_log").exists() {
                self.register_delta_table(table_name, path)
                    .await
                    .with_context(|| format!("Failed to register {description} table"))?;
            }
        }

        let vulnerability_tables = [
            ("vulnerabilities", "vulnerabilities"),
            ("vulnerability_occurrences", "vulnerability_occurrences"),
            ("vulnerability_scanners", "vulnerability_scanners"),
            ("vulnerability_identifiers", "vulnerability_identifiers"),
            ("vulnerability_feedback", "vulnerability_feedback"),
            (
                "vulnerability_merge_request_links",
                "vulnerability_merge_request_links",
            ),
            ("vulnerability_issue_links", "vulnerability_issue_links"),
        ];

        for (table_name, description) in vulnerability_tables {
            let path = self.delta_root.join(table_name);
            if path.exists() && path.join("_delta_log").exists() {
                self.register_delta_table(table_name, path)
                    .await
                    .with_context(|| format!("Failed to register {description} table"))?;
            }
        }

        // Register notes table if it exists (optional for tests without notes)
        let notes_path = self.delta_root.join("notes");
        if notes_path.exists() && notes_path.join("_delta_log").exists() {
            self.register_delta_table("notes", notes_path)
                .await
                .context("Failed to register notes table")?;
        }

        // Extract groups and group relationships
        let (groups_path, group_relationships_path) =
            extract_groups(Arc::clone(&ctx), output_dir).await?;

        // Extract projects and project relationships
        let (projects_path, project_relationships_path) =
            extract_projects(Arc::clone(&ctx), output_dir).await?;

        // Extract users
        let users_path = extract_users(Arc::clone(&ctx), output_dir).await?;

        // Extract project memberships
        let project_member_relationships_path =
            extract_project_members(Arc::clone(&ctx), output_dir).await?;

        // Extract group memberships
        let group_member_relationships_path =
            extract_group_members(Arc::clone(&ctx), output_dir).await?;

        // Build path lookup for namespaces and projects (minimal memory footprint)
        use crate::namespace_graph::path_builder::build_path_lookup;
        let path_lookup = build_path_lookup(Arc::clone(&ctx))
            .await
            .context("Failed to build path lookup")?;

        // Register lookup tables in DataFusion for SQL joins
        path_lookup
            .register_in_context(Arc::clone(&ctx))
            .await
            .context("Failed to register path lookup tables")?;

        // Extract all notes in one pass (both issue and MR notes)
        let notes_export = extract_notes(Arc::clone(&ctx), output_dir).await?;

        // Extract issues and issue relationships (without notes)
        let (
            issues_path,
            issue_descriptions_path,
            issue_authors_path,
            issue_assignees_path,
            issue_project_path,
            issue_links_path,
            issue_description_rels_path,
        ) = extract_issue_relationships(Arc::clone(&ctx), output_dir).await?;

        // Extract merge requests and MR relationships (without notes)
        let (
            merge_requests_path,
            mr_descriptions_path,
            mr_authors_path,
            mr_assignees_path,
            mr_reviewers_path,
            mr_project_path,
            mr_closes_issues_path,
            mr_description_rels_path,
        ) = extract_mr_relationships(Arc::clone(&ctx), output_dir).await?;

        let (
            epics_path,
            epic_descriptions_path,
            epic_authors_path,
            epic_assignees_path,
            epic_group_path,
            epic_parent_path,
            epic_issue_path,
            epic_description_rels_path,
            related_epics_path,
        ) = extract_epic_relationships(Arc::clone(&ctx), output_dir).await?;

        let (
            branches_path,
            project_branch_path,
            mr_source_branch_path,
            mr_target_branch_path,
            user_pushed_branch_path,
        ) = extract_branch_relationships(Arc::clone(&ctx), output_dir).await?;

        let vulnerabilities =
            vulnerabilities::extract_vulnerability_data(Arc::clone(&ctx), output_dir).await?;
        let ci = ci::extract_ci_data(Arc::clone(&ctx), output_dir).await?;

        Ok(GroupIndexData {
            groups_path,
            group_relationships_path,
            projects_path,
            project_relationships_path,
            users_path,
            project_member_relationships_path,
            group_member_relationships_path,
            issues_path,
            issue_descriptions_path,
            issue_notes_path: notes_export.issue_notes_path,
            issue_authors_path,
            issue_assignees_path,
            issue_project_path,
            issue_links_path,
            issue_description_rels_path,
            note_on_issue_path: notes_export.note_on_issue_path,
            issue_note_authors_path: notes_export.issue_note_authors_path,
            merge_requests_path,
            mr_descriptions_path,
            mr_notes_path: notes_export.mr_notes_path,
            mr_authors_path,
            mr_assignees_path,
            mr_reviewers_path,
            mr_project_path,
            mr_closes_issues_path,
            mr_description_rels_path,
            note_on_mr_path: notes_export.note_on_mr_path,
            mr_note_authors_path: notes_export.mr_note_authors_path,
            epics_path,
            epic_descriptions_path,
            epic_authors_path,
            epic_assignees_path,
            epic_group_path,
            epic_parent_path,
            epic_issue_path,
            epic_description_rels_path,
            related_epics_path,
            branches_path,
            project_branch_path,
            mr_source_branch_path,
            mr_target_branch_path,
            user_pushed_branch_path,
            ci,
            vulnerabilities,
        })
    }

    async fn register_delta_table(&self, table_name: &str, table_path: PathBuf) -> Result<()> {
        {
            if self
                .registered_tables
                .lock()
                .expect("registered_tables mutex poisoned")
                .contains(table_name)
            {
                return Ok(());
            }
        }

        if !table_path.exists() || !table_path.join("_delta_log").exists() {
            tracing::debug!(
                table_name,
                path = %table_path.display(),
                "Skipping registration for Delta table without log"
            );
            return Ok(());
        }

        let uri = table_path
            .to_str()
            .context("Failed to convert Delta path to string")?;
        // Load the table without calling .update() to use the snapshot that exists
        // at load time. This prevents race conditions where CDC events arrive between
        // registering different tables, causing inconsistencies between node and relationship extractions.
        let table = DeltaTableBuilder::from_uri(uri)
            .load()
            .await
            .context("Unable to load Delta table")?;

        let snapshot_state = table
            .snapshot()
            .context("Delta table has no snapshot")?
            .clone();
        let scan_config = DeltaScanConfigBuilder::new()
            .build(&snapshot_state)
            .context("Failed to build Delta scan config")?;
        let provider = DeltaTableProvider::try_new(snapshot_state, table.log_store(), scan_config)
            .context("Failed to create Delta provider")?;

        self.session
            .register_table(table_name, Arc::new(provider))
            .context("Failed to register table in DataFusion")?;

        self.registered_tables
            .lock()
            .expect("registered_tables mutex poisoned")
            .insert(table_name.to_string());

        Ok(())
    }
}

pub fn create_parquet_writer(path: &Path, schema: Arc<Schema>) -> Result<ArrowWriter<File>> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)
            .with_context(|| format!("Failed to create directory {}", parent.display()))?;
    }

    let file = File::create(path)
        .with_context(|| format!("Failed to create Parquet file {}", path.display()))?;
    let props = WriterProperties::builder()
        .set_compression(Compression::SNAPPY)
        .build();

    ArrowWriter::try_new(file, schema, Some(props)).context("Failed to create Parquet writer")
}

pub fn build_relationship_batch(
    batch: &arrow::record_batch::RecordBatch,
    schema: &Arc<Schema>,
    source_column: &str,
    target_column: &str,
    filter_column: &str,
) -> Result<Option<arrow::record_batch::RecordBatch>> {
    let filter_idx = batch
        .schema()
        .index_of(filter_column)
        .with_context(|| format!("batch missing {filter_column} column"))?;
    let mask = is_not_null(batch.column(filter_idx).as_ref())?;
    if mask.true_count() == 0 {
        return Ok(None);
    }

    let filtered = filter_record_batch(batch, &mask)?;
    let source_idx = filtered
        .schema()
        .index_of(source_column)
        .with_context(|| format!("filtered batch missing {source_column} column"))?;
    let target_idx = filtered
        .schema()
        .index_of(target_column)
        .with_context(|| format!("filtered batch missing {target_column} column"))?;

    let source = filtered.column(source_idx).clone();
    let target = filtered.column(target_idx).clone();

    let rel_batch =
        arrow::record_batch::RecordBatch::try_new(Arc::clone(schema), vec![source, target])?;

    Ok(Some(rel_batch))
}

/// Apply GitLab namespace transformations to a record batch using the configured pipeline:
/// - Transform visibility_level from int to human-readable string (0->private, 10->internal, 20->public)
/// - Transform timestamp columns (e.g. created_at, updated_at) into Arrow `Timestamp(Microsecond)` values
pub fn pipeline_for_node(table: &NodeTable) -> Option<TransformationPipeline> {
    build_node_pipeline(table)
}

pub fn pipeline_for_relationship(table: &RelationshipTable) -> Option<TransformationPipeline> {
    build_relationship_pipeline(table)
}

pub fn apply_table_pipeline(
    batch: arrow::record_batch::RecordBatch,
    pipeline: Option<&TransformationPipeline>,
) -> Result<arrow::record_batch::RecordBatch> {
    apply_pipeline(batch, pipeline).context("Failed to apply transformation pipeline")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gitlab_lake::delta_writer::{ColumnValue, DeltaLakeWriter, RawChange, TableKind};
    use arrow::array::{Array, Int64Array, TimestampMicrosecondArray};
    use arrow::record_batch::RecordBatch;
    use parquet::arrow::arrow_reader::ParquetRecordBatchReaderBuilder;
    use std::fs::File;
    use std::path::Path;
    use tempfile::TempDir;

    #[tokio::test]
    async fn exports_groups_projects_and_relationships() -> Result<()> {
        let delta_dir = TempDir::new()?;
        let output_dir = TempDir::new()?;

        seed_delta(&delta_dir).await?;

        let indexer = NamespaceIndexer::new(delta_dir.path());
        let export = indexer
            .export_namespace(0, output_dir.path())
            .await
            .context("export_namespace failed")?;

        assert_groups(&export)?;
        assert_group_relationships(&export)?;
        assert_projects(&export)?;
        assert_project_relationships(&export)?;
        assert_users(&export)?;
        assert_project_memberships(&export)?;
        assert_group_memberships(&export)?;
        assert_issues(&export)?;
        assert_issue_authors(&export)?;
        assert_issue_assignees(&export)?;
        assert_issue_links(&export)?;
        assert_merge_requests(&export)?;
        assert_mr_authors(&export)?;
        assert_mr_assignees(&export)?;
        assert_mr_reviewers(&export)?;
        assert_mr_closes_issues(&export)?;
        assert_epics(&export)?;
        assert_epic_relationships(&export)?;
        assert_related_epics(&export)?;
        assert_branches(&export)?;
        assert_branch_relationships(&export)?;

        Ok(())
    }

    #[tokio::test]
    async fn test_issue_link_with_type() -> Result<()> {
        let delta_dir = TempDir::new()?;
        let output_dir = TempDir::new()?;

        seed_delta(&delta_dir).await?;

        let indexer = NamespaceIndexer::new(delta_dir.path());
        let export = indexer.export_namespace(0, output_dir.path()).await?;

        // Verify issue links have link_type column
        let batches = read_parquet(&export.issue_links_path)?;
        let link_types = collect_string_column(&batches, "link_type");

        assert_eq!(link_types.len(), 1);
        assert_eq!(link_types[0].as_deref(), Some("relates_to"));

        Ok(())
    }

    #[tokio::test]
    #[ignore] // Run manually with: cargo test test_production_delta_consistency -- --ignored --nocapture
    async fn test_production_delta_consistency() -> Result<()> {
        use tracing_subscriber;

        // Initialize logging
        let _ = tracing_subscriber::fmt()
            .with_max_level(tracing::Level::INFO)
            .try_init();

        let delta_root = std::path::PathBuf::from(std::env::var("HOME").unwrap())
            .join(".gkg")
            .join("delta");

        if !delta_root.exists() {
            eprintln!(
                "⚠️  Production Delta Lake not found at: {}",
                delta_root.display()
            );
            eprintln!("   Skipping test");
            return Ok(());
        }

        let output_dir = TempDir::new()?;
        eprintln!("📁 Output directory: {}", output_dir.path().display());
        eprintln!("   (This directory will be preserved for inspection)");
        eprintln!();

        let indexer = NamespaceIndexer::new(&delta_root);
        let export = indexer.export_namespace(0, output_dir.path()).await?;

        eprintln!("✅ Export completed successfully");
        eprintln!();

        // Check MR notes consistency
        eprintln!("🔍 Checking MR notes consistency...");
        let mr_notes_batches = read_parquet(&export.mr_notes_path)?;
        let mr_note_ids: Vec<i64> = mr_notes_batches
            .iter()
            .flat_map(|batch| {
                let id_array = batch.column_by_name("id").unwrap();
                let id_array = id_array.as_any().downcast_ref::<Int64Array>().unwrap();
                (0..id_array.len())
                    .filter_map(|i| {
                        if id_array.is_valid(i) {
                            Some(id_array.value(i))
                        } else {
                            None
                        }
                    })
                    .collect::<Vec<_>>()
            })
            .collect();

        eprintln!("   MR notes extracted: {} notes", mr_note_ids.len());
        eprintln!(
            "   Note IDs range: {} to {}",
            mr_note_ids.iter().min().unwrap_or(&0),
            mr_note_ids.iter().max().unwrap_or(&0)
        );

        // Check NOTE_ON relationship
        let note_on_batches = read_parquet(&export.note_on_mr_path)?;
        let note_on_source_ids: Vec<i64> = note_on_batches
            .iter()
            .flat_map(|batch| {
                let source_array = batch.column_by_name("source_id").unwrap();
                let source_array = source_array.as_any().downcast_ref::<Int64Array>().unwrap();
                (0..source_array.len())
                    .filter_map(|i| {
                        if source_array.is_valid(i) {
                            Some(source_array.value(i))
                        } else {
                            None
                        }
                    })
                    .collect::<Vec<_>>()
            })
            .collect();

        eprintln!(
            "   NOTE_ON relationships: {} relationships",
            note_on_source_ids.len()
        );
        eprintln!(
            "   Source IDs range: {} to {}",
            note_on_source_ids.iter().min().unwrap_or(&0),
            note_on_source_ids.iter().max().unwrap_or(&0)
        );

        // Check AUTHORED relationship
        let authored_batches = read_parquet(&export.mr_note_authors_path)?;
        let authored_target_ids: Vec<i64> = authored_batches
            .iter()
            .flat_map(|batch| {
                let target_array = batch.column_by_name("target_id").unwrap();
                let target_array = target_array.as_any().downcast_ref::<Int64Array>().unwrap();
                (0..target_array.len())
                    .filter_map(|i| {
                        if target_array.is_valid(i) {
                            Some(target_array.value(i))
                        } else {
                            None
                        }
                    })
                    .collect::<Vec<_>>()
            })
            .collect();

        eprintln!(
            "   AUTHORED relationships: {} relationships",
            authored_target_ids.len()
        );
        eprintln!(
            "   Target IDs range: {} to {}",
            authored_target_ids.iter().min().unwrap_or(&0),
            authored_target_ids.iter().max().unwrap_or(&0)
        );
        eprintln!();

        // Check for inconsistencies
        let mr_note_id_set: std::collections::HashSet<_> = mr_note_ids.iter().collect();
        let note_on_orphans: Vec<_> = note_on_source_ids
            .iter()
            .filter(|id| !mr_note_id_set.contains(id))
            .collect();
        let authored_orphans: Vec<_> = authored_target_ids
            .iter()
            .filter(|id| !mr_note_id_set.contains(id))
            .collect();

        if !note_on_orphans.is_empty() {
            eprintln!(
                "❌ NOTE_ON has {} orphaned note IDs not in mr_notes:",
                note_on_orphans.len()
            );
            for id in note_on_orphans.iter().take(10) {
                eprintln!("   - Note ID: {}", id);
            }
            if note_on_orphans.len() > 10 {
                eprintln!("   ... and {} more", note_on_orphans.len() - 10);
            }
        } else {
            eprintln!("✅ NOTE_ON relationships are consistent");
        }

        if !authored_orphans.is_empty() {
            eprintln!(
                "❌ AUTHORED has {} orphaned note IDs not in mr_notes:",
                authored_orphans.len()
            );
            for id in authored_orphans.iter().take(10) {
                eprintln!("   - Note ID: {}", id);
            }
            if authored_orphans.len() > 10 {
                eprintln!("   ... and {} more", authored_orphans.len() - 10);
            }
        } else {
            eprintln!("✅ AUTHORED relationships are consistent");
        }

        eprintln!();
        eprintln!("📊 Summary:");
        eprintln!("   MR notes: {}", mr_note_ids.len());
        eprintln!("   NOTE_ON rels: {}", note_on_source_ids.len());
        eprintln!("   AUTHORED rels: {}", authored_target_ids.len());
        eprintln!("   Orphaned in NOTE_ON: {}", note_on_orphans.len());
        eprintln!("   Orphaned in AUTHORED: {}", authored_orphans.len());

        // Prevent temp directory cleanup so we can inspect files
        std::mem::forget(output_dir);

        // Fail the test if there are inconsistencies
        assert!(note_on_orphans.is_empty(), "NOTE_ON has orphaned note IDs");
        assert!(
            authored_orphans.is_empty(),
            "AUTHORED has orphaned note IDs"
        );

        Ok(())
    }

    #[tokio::test]
    async fn test_transformations_applied_to_issues() -> Result<()> {
        let delta_dir = TempDir::new()?;
        let output_dir = TempDir::new()?;

        seed_delta(&delta_dir).await?;

        let indexer = NamespaceIndexer::new(delta_dir.path());
        let export = indexer.export_namespace(0, output_dir.path()).await?;

        // Verify that timestamp transformations convert GitLab strings into Arrow timestamps
        let batches = read_parquet(&export.issues_path)?;
        let schema = batches[0].schema();
        let created_field = schema
            .field_with_name("created_at")
            .expect("created_at column should exist");
        assert_eq!(
            created_field.data_type(),
            &arrow::datatypes::DataType::Timestamp(arrow::datatypes::TimeUnit::Microsecond, None)
        );

        let created_at_values = collect_timestamp_column(&batches, "created_at");
        assert!(!created_at_values.is_empty());

        let mut created_at_iso: Vec<String> = created_at_values
            .into_iter()
            .map(|opt| opt.expect("created_at should be present"))
            .map(micros_to_iso_string)
            .collect();
        created_at_iso.sort();

        assert_eq!(
            created_at_iso,
            vec![
                "2024-04-01T00:00:00.000000Z".to_string(),
                "2024-04-03T00:00:00.000000Z".to_string()
            ]
        );

        Ok(())
    }

    #[tokio::test]
    async fn test_transformations_applied_to_merge_requests() -> Result<()> {
        let delta_dir = TempDir::new()?;
        let output_dir = TempDir::new()?;

        seed_delta(&delta_dir).await?;

        let indexer = NamespaceIndexer::new(delta_dir.path());
        let export = indexer.export_namespace(0, output_dir.path()).await?;

        // Verify that timestamp transformations convert GitLab strings into Arrow timestamps
        let batches = read_parquet(&export.merge_requests_path)?;
        let schema = batches[0].schema();
        let created_field = schema
            .field_with_name("created_at")
            .expect("created_at column should exist");
        assert_eq!(
            created_field.data_type(),
            &arrow::datatypes::DataType::Timestamp(arrow::datatypes::TimeUnit::Microsecond, None)
        );

        let created_at_values = collect_timestamp_column(&batches, "created_at");
        assert!(!created_at_values.is_empty());

        let mut created_at_iso: Vec<String> = created_at_values
            .into_iter()
            .map(|opt| opt.expect("created_at should be present"))
            .map(micros_to_iso_string)
            .collect();
        created_at_iso.sort();

        assert_eq!(
            created_at_iso,
            vec![
                "2024-05-01T00:00:00.000000Z".to_string(),
                "2024-05-04T00:00:00.000000Z".to_string()
            ]
        );

        Ok(())
    }

    #[tokio::test]
    async fn test_issue_project_relationship() -> Result<()> {
        let delta_dir = TempDir::new()?;
        let output_dir = TempDir::new()?;

        seed_delta(&delta_dir).await?;

        let indexer = NamespaceIndexer::new(delta_dir.path());
        let export = indexer.export_namespace(0, output_dir.path()).await?;

        // Verify issue→project relationships
        let batches = read_parquet(&export.issue_project_path)?;
        let source_ids = collect_i64_column(&batches, "source_id"); // issue_id
        let target_ids = collect_i64_column(&batches, "target_id"); // project_id

        assert_eq!(source_ids.len(), 2);
        let relationships: Vec<(i64, i64)> = source_ids
            .iter()
            .zip(target_ids.iter())
            .map(|(src, tgt)| (src.unwrap(), tgt.unwrap()))
            .collect();

        assert!(relationships.contains(&(1000, 10))); // Issue 1000 → Project 10
        assert!(relationships.contains(&(1001, 11))); // Issue 1001 → Project 11

        Ok(())
    }

    #[tokio::test]
    async fn test_mr_project_relationship() -> Result<()> {
        let delta_dir = TempDir::new()?;
        let output_dir = TempDir::new()?;

        seed_delta(&delta_dir).await?;

        let indexer = NamespaceIndexer::new(delta_dir.path());
        let export = indexer.export_namespace(0, output_dir.path()).await?;

        // Verify MR→project relationships
        let batches = read_parquet(&export.mr_project_path)?;
        let source_ids = collect_i64_column(&batches, "source_id"); // mr_id
        let target_ids = collect_i64_column(&batches, "target_id"); // project_id

        assert_eq!(source_ids.len(), 2);
        let relationships: Vec<(i64, i64)> = source_ids
            .iter()
            .zip(target_ids.iter())
            .map(|(src, tgt)| (src.unwrap(), tgt.unwrap()))
            .collect();

        assert!(relationships.contains(&(2000, 10))); // MR 2000 → Project 10
        assert!(relationships.contains(&(2001, 11))); // MR 2001 → Project 11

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
                .set("created_at", Some(gitlab_timestamp("2024-01-01")))
                .set("updated_at", Some(gitlab_timestamp("2024-01-02"))),
            RawChange::upsert(2)
                .set("name", Some(ColumnValue::String("Child".into())))
                .set("path", Some(ColumnValue::String("child".into())))
                .set(
                    "description",
                    Some(ColumnValue::String("Child group".into())),
                )
                .set("type", Some(ColumnValue::String("Group".into())))
                .set("visibility_level", Some(ColumnValue::Int64(10)))
                .set("traversal_ids", Some(ColumnValue::Int64List(vec![1, 2])))
                .set("parent_id", Some(ColumnValue::Int64(1)))
                .set("organization_id", Some(ColumnValue::Int64(1)))
                .set("created_at", Some(gitlab_timestamp("2024-01-03")))
                .set("updated_at", Some(gitlab_timestamp("2024-01-04"))),
            RawChange::upsert(99)
                .set("name", Some(ColumnValue::String("Personal".into())))
                .set("path", Some(ColumnValue::String("personal".into())))
                .set(
                    "description",
                    Some(ColumnValue::String("Should be filtered".into())),
                )
                .set("type", Some(ColumnValue::String("User".into())))
                .set("visibility_level", Some(ColumnValue::Int64(30)))
                .set("traversal_ids", Some(ColumnValue::Int64List(vec![99])))
                .set("parent_id", None)
                .set("organization_id", Some(ColumnValue::Int64(1))),
        ];
        writer
            .apply_changes(TableKind::Namespaces, namespaces)
            .await?;

        let projects = vec![
            RawChange::upsert(10)
                .set("name", Some(ColumnValue::String("Root Project".into())))
                .set("path", Some(ColumnValue::String("root-project".into())))
                .set(
                    "description",
                    Some(ColumnValue::String("Root project".into())),
                )
                .set("namespace_id", Some(ColumnValue::Int64(1)))
                .set("visibility_level", Some(ColumnValue::Int64(20)))
                .set("archived", Some(ColumnValue::Boolean(false)))
                .set("created_at", Some(gitlab_timestamp("2024-02-01")))
                .set("updated_at", Some(gitlab_timestamp("2024-02-02")))
                .set("last_activity_at", Some(gitlab_timestamp("2024-02-03"))),
            RawChange::upsert(11)
                .set("name", Some(ColumnValue::String("Child Project".into())))
                .set("path", Some(ColumnValue::String("child-project".into())))
                .set(
                    "description",
                    Some(ColumnValue::String("Child project".into())),
                )
                .set("namespace_id", Some(ColumnValue::Int64(2)))
                .set("visibility_level", Some(ColumnValue::Int64(10)))
                .set("archived", Some(ColumnValue::Boolean(false)))
                .set("created_at", Some(gitlab_timestamp("2024-02-04")))
                .set("updated_at", Some(gitlab_timestamp("2024-02-05")))
                .set("last_activity_at", Some(gitlab_timestamp("2024-02-06"))),
        ];
        writer.apply_changes(TableKind::Projects, projects).await?;

        // Seed users
        let users = vec![
            RawChange::upsert(100)
                .set("username", Some(ColumnValue::String("alice".into())))
                .set("name", Some(ColumnValue::String("Alice Smith".into())))
                .set("state", Some(ColumnValue::String("active".into())))
                .set(
                    "email",
                    Some(ColumnValue::String("alice@example.com".into())),
                )
                .set("created_at", Some(gitlab_timestamp("2024-01-01")))
                .set("updated_at", Some(gitlab_timestamp("2024-01-02"))),
            RawChange::upsert(101)
                .set("username", Some(ColumnValue::String("bob".into())))
                .set("name", Some(ColumnValue::String("Bob Jones".into())))
                .set("state", Some(ColumnValue::String("active".into())))
                .set("email", Some(ColumnValue::String("bob@example.com".into())))
                .set("created_at", Some(gitlab_timestamp("2024-01-03")))
                .set("updated_at", Some(gitlab_timestamp("2024-01-04"))),
        ];
        writer.apply_changes(TableKind::Users, users).await?;

        // Seed members (project and group memberships)
        let members = vec![
            // Alice is a maintainer of project 10
            RawChange::upsert(1)
                .set("user_id", Some(ColumnValue::Int64(100)))
                .set("source_id", Some(ColumnValue::Int64(10)))
                .set("source_type", Some(ColumnValue::String("Project".into())))
                .set("access_level", Some(ColumnValue::Int64(40))) // Maintainer
                .set("state", Some(ColumnValue::Int64(0)))
                .set("notification_level", Some(ColumnValue::Int64(3)))
                .set("created_at", Some(gitlab_timestamp("2024-03-01"))),
            // Bob is a developer of project 11
            RawChange::upsert(2)
                .set("user_id", Some(ColumnValue::Int64(101)))
                .set("source_id", Some(ColumnValue::Int64(11)))
                .set("source_type", Some(ColumnValue::String("Project".into())))
                .set("access_level", Some(ColumnValue::Int64(30))) // Developer
                .set("state", Some(ColumnValue::Int64(0)))
                .set("notification_level", Some(ColumnValue::Int64(3)))
                .set("created_at", Some(gitlab_timestamp("2024-03-02"))),
            // Alice is an owner of group 1
            RawChange::upsert(3)
                .set("user_id", Some(ColumnValue::Int64(100)))
                .set("source_id", Some(ColumnValue::Int64(1)))
                .set("source_type", Some(ColumnValue::String("Namespace".into())))
                .set("access_level", Some(ColumnValue::Int64(50))) // Owner
                .set("state", Some(ColumnValue::Int64(0)))
                .set("notification_level", Some(ColumnValue::Int64(3)))
                .set("created_at", Some(gitlab_timestamp("2024-03-03"))),
            // Bob is a maintainer of group 2
            RawChange::upsert(4)
                .set("user_id", Some(ColumnValue::Int64(101)))
                .set("source_id", Some(ColumnValue::Int64(2)))
                .set("source_type", Some(ColumnValue::String("Namespace".into())))
                .set("access_level", Some(ColumnValue::Int64(40))) // Maintainer
                .set("state", Some(ColumnValue::Int64(0)))
                .set("notification_level", Some(ColumnValue::Int64(3)))
                .set("created_at", Some(gitlab_timestamp("2024-03-04"))),
        ];
        writer.apply_changes(TableKind::Members, members).await?;

        // Seed issues
        let issues = vec![
            // Issue 1000 in project 10, authored by Alice
            RawChange::upsert(1000)
                .set("iid", Some(ColumnValue::Int64(1)))
                .set(
                    "title",
                    Some(ColumnValue::String("Fix bug in login".into())),
                )
                .set(
                    "description",
                    Some(ColumnValue::String("Users cannot log in".into())),
                )
                .set("state_id", Some(ColumnValue::Int64(1))) // opened
                .set("project_id", Some(ColumnValue::Int64(10)))
                .set("author_id", Some(ColumnValue::Int64(100)))
                .set("created_at", Some(gitlab_timestamp("2024-04-01")))
                .set("updated_at", Some(gitlab_timestamp("2024-04-02"))),
            // Issue 1001 in project 11, authored by Bob
            RawChange::upsert(1001)
                .set("iid", Some(ColumnValue::Int64(1)))
                .set("title", Some(ColumnValue::String("Add new feature".into())))
                .set(
                    "description",
                    Some(ColumnValue::String("Implement dark mode".into())),
                )
                .set("state_id", Some(ColumnValue::Int64(2))) // closed
                .set("project_id", Some(ColumnValue::Int64(11)))
                .set("author_id", Some(ColumnValue::Int64(101)))
                .set("created_at", Some(gitlab_timestamp("2024-04-03")))
                .set("updated_at", Some(gitlab_timestamp("2024-04-04")))
                .set("closed_at", Some(gitlab_timestamp("2024-04-05"))),
        ];
        writer.apply_changes(TableKind::Issues, issues).await?;

        // Seed issue assignees
        let issue_assignees = vec![
            // Bob is assigned to issue 1000
            RawChange::upsert(1000)
                .with_composite_key("issue_id", 1000)
                .with_composite_key("user_id", 101)
                .set("namespace_id", Some(ColumnValue::Int64(0))),
            // Alice is assigned to issue 1001
            RawChange::upsert(1001)
                .with_composite_key("issue_id", 1001)
                .with_composite_key("user_id", 100)
                .set("namespace_id", Some(ColumnValue::Int64(0))),
        ];
        writer
            .apply_changes(TableKind::IssueAssignees, issue_assignees)
            .await?;

        // Seed merge requests
        let merge_requests = vec![
            // MR 2000 in project 10, authored by Bob, targets project 10
            RawChange::upsert(2000)
                .set("iid", Some(ColumnValue::Int64(1)))
                .set("title", Some(ColumnValue::String("Fix login bug".into())))
                .set("description", Some(ColumnValue::String("Fixes #1".into())))
                .set("state_id", Some(ColumnValue::Int64(3))) // merged
                .set("target_project_id", Some(ColumnValue::Int64(10)))
                .set("source_project_id", Some(ColumnValue::Int64(10)))
                .set(
                    "source_branch",
                    Some(ColumnValue::String("fix-login".into())),
                )
                .set("target_branch", Some(ColumnValue::String("main".into())))
                .set("author_id", Some(ColumnValue::Int64(101)))
                .set("created_at", Some(gitlab_timestamp("2024-05-01")))
                .set("updated_at", Some(gitlab_timestamp("2024-05-02")))
                .set("merged_at", Some(gitlab_timestamp("2024-05-03"))),
            // MR 2001 in project 11, authored by Alice
            RawChange::upsert(2001)
                .set("iid", Some(ColumnValue::Int64(1)))
                .set(
                    "title",
                    Some(ColumnValue::String("Implement dark mode".into())),
                )
                .set(
                    "description",
                    Some(ColumnValue::String("Adds dark mode support".into())),
                )
                .set("state_id", Some(ColumnValue::Int64(1))) // opened
                .set("target_project_id", Some(ColumnValue::Int64(11)))
                .set("source_project_id", Some(ColumnValue::Int64(11)))
                .set(
                    "source_branch",
                    Some(ColumnValue::String("feature/dark-mode".into())),
                )
                .set("target_branch", Some(ColumnValue::String("main".into())))
                .set("author_id", Some(ColumnValue::Int64(100)))
                .set("created_at", Some(gitlab_timestamp("2024-05-04")))
                .set("updated_at", Some(gitlab_timestamp("2024-05-05"))),
        ];
        writer
            .apply_changes(TableKind::MergeRequests, merge_requests)
            .await?;

        // Seed MR assignees
        let mr_assignees = vec![
            // Alice is assigned to MR 2000
            RawChange::upsert(1)
                .set("merge_request_id", Some(ColumnValue::Int64(2000)))
                .set("user_id", Some(ColumnValue::Int64(100)))
                .set("state", Some(ColumnValue::Int64(0)))
                .set("created_at", Some(gitlab_timestamp("2024-05-01"))),
            // Bob is assigned to MR 2001
            RawChange::upsert(2)
                .set("merge_request_id", Some(ColumnValue::Int64(2001)))
                .set("user_id", Some(ColumnValue::Int64(101)))
                .set("state", Some(ColumnValue::Int64(0)))
                .set("created_at", Some(gitlab_timestamp("2024-05-04"))),
        ];
        writer
            .apply_changes(TableKind::MergeRequestAssignees, mr_assignees)
            .await?;

        // Seed MR reviewers
        let mr_reviewers = vec![RawChange::upsert(1)
            .set("merge_request_id", Some(ColumnValue::Int64(2000)))
            .set("user_id", Some(ColumnValue::Int64(101)))
            .set("state", Some(ColumnValue::Int64(3)))
            .set("created_at", Some(gitlab_timestamp("2024-05-02")))
            .set("updated_at", Some(gitlab_timestamp("2024-05-03")))
            .set("project_id", Some(ColumnValue::Int64(10)))];
        writer
            .apply_changes(TableKind::MergeRequestReviewers, mr_reviewers)
            .await?;

        // Seed issue links (1000 is related to 1001)
        let issue_links = vec![RawChange::upsert(1)
            .set("source_id", Some(ColumnValue::Int64(1000)))
            .set("target_id", Some(ColumnValue::Int64(1001)))
            .set("link_type", Some(ColumnValue::Int64(0))) // relates_to
            .set("created_at", Some(gitlab_timestamp("2024-04-06")))];
        writer
            .apply_changes(TableKind::IssueLinks, issue_links)
            .await?;

        // Seed MR closes issues (MR 2000 closes issue 1000)
        let mr_closes_issues = vec![RawChange::upsert(1)
            .set("merge_request_id", Some(ColumnValue::Int64(2000)))
            .set("issue_id", Some(ColumnValue::Int64(1000)))
            .set("project_id", Some(ColumnValue::Int64(10)))
            .set("from_mr_description", Some(ColumnValue::Boolean(true)))];
        writer
            .apply_changes(TableKind::MergeRequestsClosingIssues, mr_closes_issues)
            .await?;

        let epics = vec![
            RawChange::upsert(3000)
                .set("iid", Some(ColumnValue::Int64(1)))
                .set(
                    "title",
                    Some(ColumnValue::String("Platform Improvements".into())),
                )
                .set("state_id", Some(ColumnValue::Int64(1)))
                .set("group_id", Some(ColumnValue::Int64(1)))
                .set("author_id", Some(ColumnValue::Int64(100)))
                .set("assignee_id", Some(ColumnValue::Int64(101)))
                .set(
                    "description",
                    Some(ColumnValue::String("Top-level platform work".into())),
                )
                .set("confidential", Some(ColumnValue::Boolean(false)))
                .set("color", Some(ColumnValue::String("#1068bf".into())))
                .set("start_date", Some(ColumnValue::String("2024-06-01".into())))
                .set("end_date", Some(ColumnValue::String("2024-06-30".into())))
                .set("created_at", Some(gitlab_timestamp("2024-06-01")))
                .set("updated_at", Some(gitlab_timestamp("2024-06-02"))),
            RawChange::upsert(3001)
                .set("iid", Some(ColumnValue::Int64(2)))
                .set(
                    "title",
                    Some(ColumnValue::String("Authentication Cleanup".into())),
                )
                .set("state_id", Some(ColumnValue::Int64(2)))
                .set("group_id", Some(ColumnValue::Int64(1)))
                .set("author_id", Some(ColumnValue::Int64(101)))
                .set("assignee_id", Some(ColumnValue::Int64(100)))
                .set(
                    "description",
                    Some(ColumnValue::String("Scope: tighten token handling".into())),
                )
                .set("confidential", Some(ColumnValue::Boolean(false)))
                .set("parent_id", Some(ColumnValue::Int64(3000)))
                .set("color", Some(ColumnValue::String("#004080".into())))
                .set("start_date", Some(ColumnValue::String("2024-06-05".into())))
                .set("end_date", Some(ColumnValue::String("2024-07-05".into())))
                .set("created_at", Some(gitlab_timestamp("2024-06-05")))
                .set("updated_at", Some(gitlab_timestamp("2024-06-06")))
                .set("closed_at", Some(gitlab_timestamp("2024-06-20"))),
        ];
        writer.apply_changes(TableKind::Epics, epics).await?;

        let epic_issues = vec![RawChange::upsert(1)
            .set("epic_id", Some(ColumnValue::Int64(3000)))
            .set("issue_id", Some(ColumnValue::Int64(1000)))
            .set("relative_position", Some(ColumnValue::Int64(100)))
            .set("namespace_id", Some(ColumnValue::Int64(1)))];
        writer
            .apply_changes(TableKind::EpicIssues, epic_issues)
            .await?;

        let related_epic_links = vec![RawChange::upsert(1)
            .set("source_id", Some(ColumnValue::Int64(3000)))
            .set("target_id", Some(ColumnValue::Int64(3001)))
            .set("link_type", Some(ColumnValue::Int64(0)))
            .set("group_id", Some(ColumnValue::Int64(1)))
            .set("created_at", Some(gitlab_timestamp("2024-06-06")))
            .set("updated_at", Some(gitlab_timestamp("2024-06-07")))];
        writer
            .apply_changes(TableKind::RelatedEpicLinks, related_epic_links)
            .await?;

        let epic_secondary_links = vec![RawChange::upsert(2)
            .set("source_id", Some(ColumnValue::Int64(3001)))
            .set("target_id", Some(ColumnValue::Int64(3000)))
            .set("link_type", Some(ColumnValue::Int64(1)))
            .set("group_id", Some(ColumnValue::Int64(1)))
            .set("created_at", Some(gitlab_timestamp("2024-06-06")))
            .set("updated_at", Some(gitlab_timestamp("2024-06-08")))];
        writer
            .apply_changes(TableKind::RelatedEpicLinks, epic_secondary_links)
            .await?;

        // Seed empty notes table (required by indexer but no notes in this test)
        let notes: Vec<RawChange> = vec![];
        writer.apply_changes(TableKind::Notes, notes).await?;

        Ok(())
    }

    fn assert_groups(export: &GroupIndexData) -> Result<()> {
        let batches = read_parquet(&export.groups_path)?;
        let ids = collect_i64_column(&batches, "group_id");
        // Now exports all namespaces (Groups and Users): IDs 1, 2, 99
        assert_eq!(ids, vec![Some(1), Some(2), Some(99)]);

        let root_namespace_ids = collect_i64_column(&batches, "root_namespace_id");
        assert_eq!(root_namespace_ids, vec![Some(1), Some(2), Some(99)]);

        // Check that visibility_level has been transformed to human-readable strings
        let visibilities = collect_string_column(&batches, "visibility_level");
        assert_eq!(
            visibilities,
            vec![
                Some("public".to_string()),
                Some("internal".to_string()),
                Some("unknown".to_string())
            ]
        );

        Ok(())
    }

    fn assert_group_relationships(export: &GroupIndexData) -> Result<()> {
        let batches = read_parquet(&export.group_relationships_path)?;
        let sources = collect_i64_column(&batches, "source_id");
        let targets = collect_i64_column(&batches, "target_id");

        assert_eq!(sources, vec![Some(1)]);
        assert_eq!(targets, vec![Some(2)]);

        Ok(())
    }

    fn assert_projects(export: &GroupIndexData) -> Result<()> {
        let batches = read_parquet(&export.projects_path)?;
        let ids = collect_i64_column(&batches, "id");
        assert_eq!(ids, vec![Some(10), Some(11)]);

        let namespaces = collect_i64_column(&batches, "namespace_id");
        assert_eq!(namespaces, vec![Some(1), Some(2)]);

        // Check that full_path column exists and contains hierarchical paths
        let full_paths = collect_string_column(&batches, "full_path");
        assert_eq!(full_paths.len(), 2);
        // Projects should have full hierarchical paths (namespace + project path)
        assert!(full_paths[0].as_ref().unwrap().contains("/"));
        assert!(full_paths[1].as_ref().unwrap().contains("/"));

        Ok(())
    }

    fn assert_project_relationships(export: &GroupIndexData) -> Result<()> {
        let batches = read_parquet(&export.project_relationships_path)?;
        let sources = collect_i64_column(&batches, "source_id");
        let targets = collect_i64_column(&batches, "target_id");

        assert_eq!(sources, vec![Some(10), Some(11)]);
        assert_eq!(targets, vec![Some(1), Some(2)]);

        Ok(())
    }

    fn read_parquet(path: &Path) -> Result<Vec<RecordBatch>> {
        let file = File::open(path)
            .with_context(|| format!("failed to open parquet file {}", path.display()))?;
        let builder = ParquetRecordBatchReaderBuilder::try_new(file)?;
        let reader = builder.build()?;
        let batches: std::result::Result<Vec<RecordBatch>, arrow::error::ArrowError> =
            reader.collect();
        Ok(batches?)
    }

    fn collect_i64_column(batches: &[RecordBatch], column: &str) -> Vec<Option<i64>> {
        let mut result = Vec::new();
        for batch in batches {
            let index = batch
                .schema()
                .index_of(column)
                .expect("column should exist in batch");
            let array = batch.column(index);
            let array = array
                .as_any()
                .downcast_ref::<Int64Array>()
                .expect("column should be Int64");
            result.extend((0..array.len()).map(|row| {
                if array.is_null(row) {
                    None
                } else {
                    Some(array.value(row))
                }
            }));
        }
        result
    }

    fn collect_string_column(batches: &[RecordBatch], column: &str) -> Vec<Option<String>> {
        let mut result = Vec::new();
        for batch in batches {
            let index = batch
                .schema()
                .index_of(column)
                .expect("column should exist in batch");
            let array = batch.column(index);
            let array = array
                .as_any()
                .downcast_ref::<arrow::array::StringArray>()
                .expect("column should be String");
            result.extend((0..array.len()).map(|row| {
                if array.is_null(row) {
                    None
                } else {
                    Some(array.value(row).to_string())
                }
            }));
        }
        result
    }

    fn collect_timestamp_column(batches: &[RecordBatch], column: &str) -> Vec<Option<i64>> {
        let mut result = Vec::new();
        for batch in batches {
            let index = batch
                .schema()
                .index_of(column)
                .expect("column should exist in batch");
            let array = batch.column(index);
            let array = array
                .as_any()
                .downcast_ref::<TimestampMicrosecondArray>()
                .expect("column should be Timestamp(Microsecond)");
            result.extend((0..array.len()).map(|row| {
                if array.is_null(row) {
                    None
                } else {
                    Some(array.value(row))
                }
            }));
        }
        result
    }

    fn micros_to_iso_string(micros: i64) -> String {
        use chrono::{DateTime, SecondsFormat, Utc};

        DateTime::<Utc>::from_timestamp_micros(micros)
            .expect("valid microsecond timestamp")
            .to_rfc3339_opts(SecondsFormat::Micros, true)
    }

    fn gitlab_timestamp(value: &str) -> ColumnValue {
        use chrono::{DateTime, NaiveDate, Utc};

        let dt = if value.contains('T') {
            DateTime::parse_from_rfc3339(value)
                .expect("valid RFC3339 timestamp")
                .with_timezone(&Utc)
        } else {
            let date = NaiveDate::parse_from_str(value, "%Y-%m-%d").expect("valid YYYY-MM-DD date");
            let naive = date.and_hms_opt(0, 0, 0).expect("valid midnight timestamp");
            DateTime::<Utc>::from_naive_utc_and_offset(naive, Utc)
        };

        ColumnValue::String(format!("{}_{:09}", dt.timestamp(), dt.timestamp_subsec_nanos()).into())
    }

    fn assert_users(export: &GroupIndexData) -> Result<()> {
        let batches = read_parquet(&export.users_path)?;
        let ids = collect_i64_column(&batches, "id");
        // Should have 2 users: Alice (100) and Bob (101) - order may vary
        assert_eq!(ids.len(), 2);
        assert!(ids.contains(&Some(100)));
        assert!(ids.contains(&Some(101)));

        let usernames = collect_string_column(&batches, "username");
        assert_eq!(usernames.len(), 2);
        assert!(usernames.contains(&Some("alice".to_string())));
        assert!(usernames.contains(&Some("bob".to_string())));

        Ok(())
    }

    fn assert_project_memberships(export: &GroupIndexData) -> Result<()> {
        let batches = read_parquet(&export.project_member_relationships_path)?;
        let source_ids = collect_i64_column(&batches, "source_id"); // user_id
        let target_ids = collect_i64_column(&batches, "target_id"); // project_id
        let access_levels = collect_string_column(&batches, "access_level");
        let states = collect_string_column(&batches, "state");

        // Should have 2 project memberships: Alice->Project 10, Bob->Project 11
        assert_eq!(source_ids.len(), 2);
        assert_eq!(target_ids.len(), 2);
        assert_eq!(access_levels.len(), 2);
        assert_eq!(states.len(), 2);

        // Check that all memberships are present
        let memberships: Vec<(i64, i64, &str)> = source_ids
            .iter()
            .zip(target_ids.iter())
            .zip(access_levels.iter())
            .map(|((src, tgt), lvl)| (src.unwrap(), tgt.unwrap(), lvl.as_deref().unwrap()))
            .collect();

        assert!(memberships.contains(&(100, 10, "maintainer")));
        assert!(memberships.contains(&(101, 11, "developer")));

        let state_set: std::collections::HashSet<(i64, String)> = source_ids
            .iter()
            .zip(states.iter())
            .filter_map(|(user, state)| user.and_then(|u| state.clone().map(|s| (u, s))))
            .collect();
        assert!(state_set.contains(&(100, "active".into())));
        assert!(state_set.contains(&(101, "active".into())));

        Ok(())
    }

    fn assert_group_memberships(export: &GroupIndexData) -> Result<()> {
        let batches = read_parquet(&export.group_member_relationships_path)?;
        let source_ids = collect_i64_column(&batches, "source_id"); // user_id
        let target_ids = collect_i64_column(&batches, "target_id"); // group_id
        let access_levels = collect_string_column(&batches, "access_level");
        let states = collect_string_column(&batches, "state");

        // Should have 2 group memberships: Alice->Group 1, Bob->Group 2
        assert_eq!(source_ids.len(), 2);
        assert_eq!(target_ids.len(), 2);
        assert_eq!(access_levels.len(), 2);

        // Check that all memberships are present
        let memberships: Vec<(i64, i64, &str)> = source_ids
            .iter()
            .zip(target_ids.iter())
            .zip(access_levels.iter())
            .map(|((src, tgt), lvl)| (src.unwrap(), tgt.unwrap(), lvl.as_deref().unwrap()))
            .collect();

        assert!(memberships.contains(&(100, 1, "owner")));
        assert!(memberships.contains(&(101, 2, "maintainer")));

        let group_state_set: std::collections::HashSet<(i64, String)> = source_ids
            .iter()
            .zip(states.iter())
            .filter_map(|(user, state)| user.and_then(|u| state.clone().map(|s| (u, s))))
            .collect();
        assert!(group_state_set.contains(&(100, "active".into())));
        assert!(group_state_set.contains(&(101, "active".into())));

        Ok(())
    }

    fn assert_issues(export: &GroupIndexData) -> Result<()> {
        let batches = read_parquet(&export.issues_path)?;
        let ids = collect_i64_column(&batches, "id");
        assert_eq!(ids.len(), 2);
        assert!(ids.contains(&Some(1000)));
        assert!(ids.contains(&Some(1001)));

        let project_ids = collect_i64_column(&batches, "project_id");
        assert!(project_ids.contains(&Some(10)));
        assert!(project_ids.contains(&Some(11)));

        // Verify project_full_path is populated
        let project_full_paths = collect_string_column(&batches, "project_full_path");
        assert_eq!(
            project_full_paths.len(),
            2,
            "Should have project_full_path for all issues"
        );

        // Verify no nulls in project_full_path
        for (i, path) in project_full_paths.iter().enumerate() {
            assert!(
                path.is_some(),
                "Issue at index {} should have non-null project_full_path",
                i
            );
        }

        // Issue 1000 belongs to project 10 (namespace 1 "root" + project path "root-project") = "root/root-project"
        // Issue 1001 belongs to project 11 (namespace 2 parent=1, path="child" + project path "child-project") = "root/child/child-project"
        // Note: The full path is computed from namespace hierarchy + project path segment
        let has_root_path = project_full_paths.iter().any(|p| {
            p.as_ref()
                .map(|s| s == "root/root-project")
                .unwrap_or(false)
        });
        let has_child_path = project_full_paths.iter().any(|p| {
            p.as_ref()
                .map(|s| s == "root/child/child-project")
                .unwrap_or(false)
        });

        assert!(
            has_root_path,
            "Should have issue with project_full_path='root/root-project'. Got: {:?}",
            project_full_paths
        );
        assert!(
            has_child_path,
            "Should have issue with project_full_path='root/child/child-project'. Got: {:?}",
            project_full_paths
        );

        Ok(())
    }

    fn assert_issue_authors(export: &GroupIndexData) -> Result<()> {
        let batches = read_parquet(&export.issue_authors_path)?;
        let source_ids = collect_i64_column(&batches, "source_id"); // author_id
        let target_ids = collect_i64_column(&batches, "target_id"); // issue_id

        assert_eq!(source_ids.len(), 2);
        let relationships: Vec<(i64, i64)> = source_ids
            .iter()
            .zip(target_ids.iter())
            .map(|(src, tgt)| (src.unwrap(), tgt.unwrap()))
            .collect();

        assert!(relationships.contains(&(100, 1000))); // Alice authored issue 1000
        assert!(relationships.contains(&(101, 1001))); // Bob authored issue 1001

        Ok(())
    }

    fn assert_issue_assignees(export: &GroupIndexData) -> Result<()> {
        let batches = read_parquet(&export.issue_assignees_path)?;
        let source_ids = collect_i64_column(&batches, "source_id"); // user_id
        let target_ids = collect_i64_column(&batches, "target_id"); // issue_id

        assert_eq!(source_ids.len(), 2);
        let relationships: Vec<(i64, i64)> = source_ids
            .iter()
            .zip(target_ids.iter())
            .map(|(src, tgt)| (src.unwrap(), tgt.unwrap()))
            .collect();

        assert!(relationships.contains(&(101, 1000))); // Bob assigned to issue 1000
        assert!(relationships.contains(&(100, 1001))); // Alice assigned to issue 1001

        Ok(())
    }

    fn assert_issue_links(export: &GroupIndexData) -> Result<()> {
        let batches = read_parquet(&export.issue_links_path)?;
        let source_ids = collect_i64_column(&batches, "source_id");
        let target_ids = collect_i64_column(&batches, "target_id");
        let link_types = collect_string_column(&batches, "link_type");

        assert_eq!(source_ids.len(), 1);
        assert_eq!(source_ids[0], Some(1000));
        assert_eq!(target_ids[0], Some(1001));
        assert_eq!(link_types[0].as_deref(), Some("relates_to"));

        Ok(())
    }

    fn assert_merge_requests(export: &GroupIndexData) -> Result<()> {
        let batches = read_parquet(&export.merge_requests_path)?;
        let ids = collect_i64_column(&batches, "id");
        assert_eq!(ids.len(), 2);
        assert!(ids.contains(&Some(2000)));
        assert!(ids.contains(&Some(2001)));

        let target_project_ids = collect_i64_column(&batches, "target_project_id");
        assert!(target_project_ids.contains(&Some(10)));
        assert!(target_project_ids.contains(&Some(11)));

        // Verify project_full_path is populated (based on target_project_id)
        let project_full_paths = collect_string_column(&batches, "project_full_path");
        assert_eq!(
            project_full_paths.len(),
            2,
            "Should have project_full_path for all merge requests"
        );

        // Verify no nulls in project_full_path
        for (i, path) in project_full_paths.iter().enumerate() {
            assert!(
                path.is_some(),
                "MR at index {} should have non-null project_full_path",
                i
            );
        }

        // MR 2000 targets project 10 (namespace 1 "root" + project path "root-project") = "root/root-project"
        // MR 2001 targets project 11 (namespace 2 parent=1, path="child" + project path "child-project") = "root/child/child-project"
        // Note: The full path is computed from namespace hierarchy + project path segment
        let has_root_path = project_full_paths.iter().any(|p| {
            p.as_ref()
                .map(|s| s == "root/root-project")
                .unwrap_or(false)
        });
        let has_child_path = project_full_paths.iter().any(|p| {
            p.as_ref()
                .map(|s| s == "root/child/child-project")
                .unwrap_or(false)
        });

        assert!(
            has_root_path,
            "Should have MR with project_full_path='root/root-project'. Got: {:?}",
            project_full_paths
        );
        assert!(
            has_child_path,
            "Should have MR with project_full_path='root/child/child-project'. Got: {:?}",
            project_full_paths
        );

        Ok(())
    }

    fn assert_mr_authors(export: &GroupIndexData) -> Result<()> {
        let batches = read_parquet(&export.mr_authors_path)?;
        let source_ids = collect_i64_column(&batches, "source_id"); // author_id
        let target_ids = collect_i64_column(&batches, "target_id"); // mr_id

        assert_eq!(source_ids.len(), 2);
        let relationships: Vec<(i64, i64)> = source_ids
            .iter()
            .zip(target_ids.iter())
            .map(|(src, tgt)| (src.unwrap(), tgt.unwrap()))
            .collect();

        assert!(relationships.contains(&(101, 2000))); // Bob authored MR 2000
        assert!(relationships.contains(&(100, 2001))); // Alice authored MR 2001

        Ok(())
    }

    fn assert_mr_assignees(export: &GroupIndexData) -> Result<()> {
        let batches = read_parquet(&export.mr_assignees_path)?;
        let source_ids = collect_i64_column(&batches, "source_id"); // user_id
        let target_ids = collect_i64_column(&batches, "target_id"); // mr_id

        assert_eq!(source_ids.len(), 2);
        let relationships: Vec<(i64, i64)> = source_ids
            .iter()
            .zip(target_ids.iter())
            .map(|(src, tgt)| (src.unwrap(), tgt.unwrap()))
            .collect();

        assert!(relationships.contains(&(100, 2000))); // Alice assigned to MR 2000
        assert!(relationships.contains(&(101, 2001))); // Bob assigned to MR 2001

        Ok(())
    }

    fn assert_mr_reviewers(export: &GroupIndexData) -> Result<()> {
        let batches = read_parquet(&export.mr_reviewers_path)?;
        let source_ids = collect_i64_column(&batches, "source_id");
        let target_ids = collect_i64_column(&batches, "target_id");
        let states = collect_string_column(&batches, "state");

        assert_eq!(source_ids.len(), 1);
        assert_eq!(target_ids.len(), 1);
        assert_eq!(states.len(), 1);

        assert_eq!(source_ids[0], Some(101));
        assert_eq!(target_ids[0], Some(2000));
        assert_eq!(states[0].as_deref(), Some("approved"));

        Ok(())
    }

    fn assert_mr_closes_issues(export: &GroupIndexData) -> Result<()> {
        let batches = read_parquet(&export.mr_closes_issues_path)?;
        let source_ids = collect_i64_column(&batches, "source_id"); // mr_id
        let target_ids = collect_i64_column(&batches, "target_id"); // issue_id

        assert_eq!(source_ids.len(), 1);
        assert_eq!(source_ids[0], Some(2000)); // MR 2000
        assert_eq!(target_ids[0], Some(1000)); // closes issue 1000

        Ok(())
    }

    fn assert_epics(export: &GroupIndexData) -> Result<()> {
        use std::collections::HashMap;

        let epic_batches = read_parquet(&export.epics_path)?;
        let epic_ids = collect_i64_column(&epic_batches, "id");
        assert_eq!(epic_ids, vec![Some(3000), Some(3001)]);

        let epic_titles = collect_string_column(&epic_batches, "title");
        assert_eq!(
            epic_titles,
            vec![
                Some("Platform Improvements".to_string()),
                Some("Authentication Cleanup".to_string())
            ]
        );

        let epic_authors = collect_i64_column(&epic_batches, "author_id");
        assert_eq!(epic_authors, vec![Some(100), Some(101)]);

        let epic_group_paths = collect_string_column(&epic_batches, "group_full_path");
        assert!(epic_group_paths
            .iter()
            .all(|path| path.as_deref() == Some("root")));

        let description_batches = read_parquet(&export.epic_descriptions_path)?;
        let desc_ids = collect_i64_column(&description_batches, "epic_id");
        assert_eq!(desc_ids, vec![Some(3000), Some(3001)]);

        let mut description_map: HashMap<i64, String> = HashMap::new();
        for batch in description_batches {
            let id_col = batch
                .column_by_name("epic_id")
                .expect("epic_id column")
                .as_any()
                .downcast_ref::<arrow::array::Int64Array>()
                .expect("epic_id should be Int64");
            let desc_col = batch
                .column_by_name("description")
                .expect("description column")
                .as_any()
                .downcast_ref::<arrow::array::StringArray>()
                .expect("description should be String");

            for row in 0..batch.num_rows() {
                if !id_col.is_null(row) && !desc_col.is_null(row) {
                    description_map.insert(id_col.value(row), desc_col.value(row).to_string());
                }
            }
        }

        assert_eq!(
            description_map.get(&3000).map(String::as_str),
            Some("Top-level platform work")
        );
        assert_eq!(
            description_map.get(&3001).map(String::as_str),
            Some("Scope: tighten token handling")
        );

        Ok(())
    }

    fn assert_epic_relationships(export: &GroupIndexData) -> Result<()> {
        let group_batches = read_parquet(&export.epic_group_path)?;
        let mut group_sources = collect_i64_column(&group_batches, "source_id");
        group_sources.sort();
        assert_eq!(group_sources, vec![Some(3000), Some(3001)]);
        let group_targets = collect_i64_column(&group_batches, "target_id");
        assert!(group_targets.iter().all(|target| *target == Some(1)));

        let parent_batches = read_parquet(&export.epic_parent_path)?;
        let parent_sources = collect_i64_column(&parent_batches, "source_id");
        let parent_targets = collect_i64_column(&parent_batches, "target_id");
        assert_eq!(parent_sources, vec![Some(3001)]);
        assert_eq!(parent_targets, vec![Some(3000)]);

        let epic_issue_batches = read_parquet(&export.epic_issue_path)?;
        let epic_issue_sources = collect_i64_column(&epic_issue_batches, "source_id");
        let epic_issue_targets = collect_i64_column(&epic_issue_batches, "target_id");
        assert_eq!(epic_issue_sources, vec![Some(3000)]);
        assert_eq!(epic_issue_targets, vec![Some(1000)]);

        let description_rel_batches = read_parquet(&export.epic_description_rels_path)?;
        let description_sources = collect_i64_column(&description_rel_batches, "source_id");
        let description_targets = collect_i64_column(&description_rel_batches, "target_id");
        assert_eq!(description_sources, vec![Some(3000), Some(3001)]);
        assert_eq!(description_sources, description_targets);

        Ok(())
    }

    fn assert_related_epics(export: &GroupIndexData) -> Result<()> {
        let batches = read_parquet(&export.related_epics_path)?;
        let sources = collect_i64_column(&batches, "source_id");
        let targets = collect_i64_column(&batches, "target_id");
        let link_types = collect_string_column(&batches, "link_type");

        let mut relationships: Vec<(i64, i64, &str)> = sources
            .iter()
            .zip(targets.iter())
            .zip(link_types.iter())
            .map(|((src, tgt), link)| (src.unwrap(), tgt.unwrap(), link.as_deref().unwrap()))
            .collect();

        relationships.sort();
        assert_eq!(
            relationships,
            vec![(3000, 3001, "relates_to"), (3001, 3000, "blocks")]
        );

        Ok(())
    }

    fn assert_branches(export: &GroupIndexData) -> Result<()> {
        let batches = read_parquet(&export.branches_path)?;
        let mut branches = Vec::new();

        for batch in batches {
            let id_col = batch
                .column_by_name("id")
                .expect("id column")
                .as_any()
                .downcast_ref::<arrow::array::Int64Array>()
                .expect("id should be Int64");
            let project_id_col = batch
                .column_by_name("project_id")
                .expect("project_id column")
                .as_any()
                .downcast_ref::<arrow::array::Int64Array>()
                .expect("project_id should be Int64");
            let project_full_path_col = batch
                .column_by_name("project_full_path")
                .expect("project_full_path column")
                .as_any()
                .downcast_ref::<arrow::array::StringArray>()
                .expect("project_full_path should be String");
            let name_col = batch
                .column_by_name("name")
                .expect("name column")
                .as_any()
                .downcast_ref::<arrow::array::StringArray>()
                .expect("name should be String");

            for row in 0..batch.num_rows() {
                if !id_col.is_null(row) && !project_id_col.is_null(row) && !name_col.is_null(row) {
                    let project_full_path = if !project_full_path_col.is_null(row) {
                        Some(project_full_path_col.value(row).to_string())
                    } else {
                        None
                    };
                    branches.push((
                        id_col.value(row),
                        project_id_col.value(row),
                        project_full_path,
                        name_col.value(row).to_string(),
                    ));
                }
            }
        }

        branches.sort();

        // We should have 4 unique branches:
        // 1. (10, "fix-login")
        // 2. (10, "main")
        // 3. (11, "feature/dark-mode")
        // 4. (11, "main")
        assert_eq!(branches.len(), 4);

        // Verify branch names
        let branch_names: Vec<String> = branches
            .iter()
            .map(|(_, _, _, name)| name.clone())
            .collect();
        assert!(branch_names.contains(&"fix-login".to_string()));
        assert!(branch_names.contains(&"main".to_string()));
        assert!(branch_names.contains(&"feature/dark-mode".to_string()));

        // Verify that project_full_path is populated for all branches
        for (_, _, project_full_path, _) in &branches {
            assert!(
                project_full_path.is_some(),
                "project_full_path should be populated"
            );
        }

        Ok(())
    }

    fn assert_branch_relationships(export: &GroupIndexData) -> Result<()> {
        // Check Project -> Branch relationships
        let project_branch_batches = read_parquet(&export.project_branch_path)?;
        let mut project_branches = Vec::new();

        for batch in project_branch_batches {
            let source_col = batch
                .column_by_name("source_id")
                .expect("source_id column")
                .as_any()
                .downcast_ref::<arrow::array::Int64Array>()
                .expect("source_id should be Int64");
            let target_col = batch
                .column_by_name("target_id")
                .expect("target_id column")
                .as_any()
                .downcast_ref::<arrow::array::Int64Array>()
                .expect("target_id should be Int64");

            for row in 0..batch.num_rows() {
                if !source_col.is_null(row) && !target_col.is_null(row) {
                    project_branches.push((source_col.value(row), target_col.value(row)));
                }
            }
        }

        // Should have project -> branch relationships for all branches
        assert!(project_branches.len() >= 4);
        assert!(project_branches.iter().any(|(proj_id, _)| *proj_id == 10));
        assert!(project_branches.iter().any(|(proj_id, _)| *proj_id == 11));

        // Check MR -> Source Branch relationships
        let mr_source_batches = read_parquet(&export.mr_source_branch_path)?;
        let mr_source_count = mr_source_batches
            .iter()
            .map(|b| b.num_rows())
            .sum::<usize>();
        assert_eq!(mr_source_count, 2); // Two MRs with source branches

        // Check MR -> Target Branch relationships
        let mr_target_batches = read_parquet(&export.mr_target_branch_path)?;
        let mr_target_count = mr_target_batches
            .iter()
            .map(|b| b.num_rows())
            .sum::<usize>();
        assert_eq!(mr_target_count, 2); // Two MRs with target branches

        // Check User -> Branch push relationships (should be empty since we don't have push events)
        let user_push_batches = read_parquet(&export.user_pushed_branch_path)?;
        let user_push_count = user_push_batches
            .iter()
            .map(|b| b.num_rows())
            .sum::<usize>();
        assert_eq!(user_push_count, 0); // No push events seeded

        Ok(())
    }
}
