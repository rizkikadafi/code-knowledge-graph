use std::path::{Path, PathBuf};
use std::sync::Arc;

use anyhow::{Context, Result};
use deltalake::arrow::datatypes::SchemaRef;
use deltalake::datafusion::prelude::{col, JoinType, SessionContext};
use futures::TryStreamExt;

use crate::namespace_graph::data_model::{
    CI_PIPELINE_NODE_TABLE, FEEDBACK_AUTHOR_RELATIONSHIP_TABLE, FEEDBACK_ISSUE_RELATIONSHIP_TABLE,
    FEEDBACK_MR_RELATIONSHIP_TABLE, FEEDBACK_PIPELINE_RELATIONSHIP_TABLE,
    FINDING_IDENTIFIER_RELATIONSHIP_TABLE, FINDING_INITIAL_PIPELINE_RELATIONSHIP_TABLE,
    FINDING_LATEST_PIPELINE_RELATIONSHIP_TABLE, FINDING_SCANNER_RELATIONSHIP_TABLE,
    ISSUE_NODE_TABLE, MERGE_REQUEST_NODE_TABLE, PROJECT_NODE_TABLE, USER_NODE_TABLE,
    VULNERABILITY_AUTHOR_RELATIONSHIP_TABLE, VULNERABILITY_CONFIRMER_RELATIONSHIP_TABLE,
    VULNERABILITY_DISMISSER_RELATIONSHIP_TABLE, VULNERABILITY_FEEDBACK_NODE_TABLE,
    VULNERABILITY_FEEDBACK_RELATIONSHIP_TABLE, VULNERABILITY_FINDING_NODE_TABLE,
    VULNERABILITY_FINDING_RELATIONSHIP_TABLE, VULNERABILITY_IDENTIFIER_NODE_TABLE,
    VULNERABILITY_ISSUE_LINK_RELATIONSHIP_TABLE, VULNERABILITY_MR_LINK_RELATIONSHIP_TABLE,
    VULNERABILITY_NODE_TABLE, VULNERABILITY_PROJECT_RELATIONSHIP_TABLE,
    VULNERABILITY_RESOLVER_RELATIONSHIP_TABLE, VULNERABILITY_SCANNER_NODE_TABLE,
};
use crate::namespace_graph::transformations::TransformationPipeline;

use super::create_parquet_writer;

/// Mapping helper for converting integer-backed enums to human-readable strings.
#[derive(Clone, Copy)]
struct EnumMapping {
    column: &'static str,
    variants: &'static [(i64, &'static str)],
    default: &'static str,
}

impl EnumMapping {
    const fn new(
        column: &'static str,
        variants: &'static [(i64, &'static str)],
        default: &'static str,
    ) -> Self {
        Self {
            column,
            variants,
            default,
        }
    }
}

const VULNERABILITY_SEVERITY_VALUES: &[(i64, &str)] = &[
    // Source: app/models/concerns/enums/vulnerability.rb::SEVERITY_LEVELS
    (1, "info"),
    (2, "unknown"),
    (4, "low"),
    (5, "medium"),
    (6, "high"),
    (7, "critical"),
];

const VULNERABILITY_STATE_VALUES: &[(i64, &str)] = &[
    // Source: app/models/concerns/enums/vulnerability.rb::VULNERABILITY_STATES
    (1, "detected"),
    (2, "dismissed"),
    (3, "resolved"),
    (4, "confirmed"),
];

const VULNERABILITY_REPORT_TYPE_VALUES: &[(i64, &str)] = &[
    // Sources:
    //  - app/models/concerns/enums/vulnerability.rb::REPORT_TYPES
    //  - ee/app/models/concerns/ee/enums/vulnerability.rb::REPORT_TYPES
    (0, "sast"),
    (1, "dependency_scanning"),
    (2, "container_scanning"),
    (3, "dast"),
    (4, "secret_detection"),
    (5, "coverage_fuzzing"),
    (6, "api_fuzzing"),
    (7, "cluster_image_scanning"),
    (8, "container_scanning_for_registry"),
    (99, "generic"),
];

const VULNERABILITY_DETECTION_METHOD_VALUES: &[(i64, &str)] = &[
    // Source: app/models/concerns/enums/vulnerability.rb::DETECTION_METHODS
    (0, "gitlab_security_report"),
    (1, "external_security_report"),
    (2, "bug_bounty"),
    (3, "code_review"),
    (4, "security_audit"),
];

const VULNERABILITY_FEEDBACK_TYPE_VALUES: &[(i64, &str)] = &[
    // Source: ee/app/models/vulnerabilities/feedback.rb
    (0, "dismissal"),
    (1, "issue"),
    (2, "merge_request"),
];

const VULNERABILITY_DISMISSAL_REASON_VALUES: &[(i64, &str)] = &[
    // Source: ee/app/enums/vulnerabilities/dismissal_reason_enum.rb
    (0, "acceptable_risk"),
    (1, "false_positive"),
    (2, "mitigating_control"),
    (3, "used_in_tests"),
    (4, "not_applicable"),
];

const VULNERABILITY_ISSUE_LINK_TYPE_VALUES: &[(i64, &str)] = &[
    // Source: ee/app/models/vulnerabilities/issue_link.rb
    (1, "related"),
    (2, "created"),
];

const VULNERABILITY_NODE_ENUMS: &[EnumMapping] = &[
    EnumMapping::new("severity", VULNERABILITY_SEVERITY_VALUES, "unknown"),
    EnumMapping::new("state", VULNERABILITY_STATE_VALUES, "unknown"),
    EnumMapping::new("report_type", VULNERABILITY_REPORT_TYPE_VALUES, "unknown"),
];

const FINDING_NODE_ENUMS: &[EnumMapping] = &[
    EnumMapping::new("severity", VULNERABILITY_SEVERITY_VALUES, "unknown"),
    EnumMapping::new("report_type", VULNERABILITY_REPORT_TYPE_VALUES, "unknown"),
    EnumMapping::new(
        "detection_method",
        VULNERABILITY_DETECTION_METHOD_VALUES,
        "unknown",
    ),
];

const FEEDBACK_NODE_ENUMS: &[EnumMapping] = &[
    EnumMapping::new(
        "feedback_type",
        VULNERABILITY_FEEDBACK_TYPE_VALUES,
        "unknown",
    ),
    EnumMapping::new("category", VULNERABILITY_REPORT_TYPE_VALUES, "unknown"),
    EnumMapping::new(
        "dismissal_reason",
        VULNERABILITY_DISMISSAL_REASON_VALUES,
        "unknown",
    ),
];

const ISSUE_LINK_REL_ENUMS: &[EnumMapping] = &[EnumMapping::new(
    "link_type",
    VULNERABILITY_ISSUE_LINK_TYPE_VALUES,
    "unknown",
)];

#[allow(dead_code)]
pub struct VulnerabilityIndexData {
    pub vulnerabilities_path: PathBuf,
    pub vulnerability_project_path: PathBuf,
    pub vulnerability_author_path: PathBuf,
    pub vulnerability_resolver_path: PathBuf,
    pub vulnerability_confirmer_path: PathBuf,
    pub vulnerability_dismisser_path: PathBuf,
    pub vulnerability_findings_path: PathBuf,
    pub vulnerability_has_finding_path: PathBuf,
    pub findings_scanner_path: PathBuf,
    pub findings_identifier_path: PathBuf,
    pub findings_initial_pipeline_path: PathBuf,
    pub findings_latest_pipeline_path: PathBuf,
    pub scanners_path: PathBuf,
    pub identifiers_path: PathBuf,
    pub feedback_path: PathBuf,
    pub vulnerability_feedback_path: PathBuf,
    pub feedback_author_path: PathBuf,
    pub feedback_pipeline_path: PathBuf,
    pub feedback_issue_path: PathBuf,
    pub feedback_mr_path: PathBuf,
    pub vulnerability_mr_link_path: PathBuf,
    pub vulnerability_issue_link_path: PathBuf,
}

struct VulnerabilityExport {
    vulnerabilities_path: PathBuf,
    project_rel_path: PathBuf,
    author_rel_path: PathBuf,
    resolver_rel_path: PathBuf,
    confirmer_rel_path: PathBuf,
    dismisser_rel_path: PathBuf,
    finding_rel_path: PathBuf,
}

struct FindingExport {
    findings_path: PathBuf,
    scanner_rel_path: PathBuf,
    identifier_rel_path: PathBuf,
    initial_pipeline_path: PathBuf,
    latest_pipeline_path: PathBuf,
}

struct FeedbackExport {
    feedback_path: PathBuf,
    vulnerability_rel_path: PathBuf,
    author_rel_path: PathBuf,
    pipeline_rel_path: PathBuf,
    issue_rel_path: PathBuf,
    mr_rel_path: PathBuf,
}

pub async fn extract_vulnerability_data(
    ctx: Arc<SessionContext>,
    output_dir: &Path,
) -> Result<VulnerabilityIndexData> {
    let vulnerabilities = extract_vulnerabilities(Arc::clone(&ctx), output_dir).await?;
    let findings = extract_vulnerability_findings(Arc::clone(&ctx), output_dir).await?;
    let scanners_path = extract_vulnerability_scanners(Arc::clone(&ctx), output_dir).await?;
    let identifiers_path = extract_vulnerability_identifiers(Arc::clone(&ctx), output_dir).await?;
    let feedback = extract_vulnerability_feedback(Arc::clone(&ctx), output_dir).await?;
    let (vulnerability_mr_link_path, vulnerability_issue_link_path) =
        extract_vulnerability_links(Arc::clone(&ctx), output_dir).await?;

    Ok(VulnerabilityIndexData {
        vulnerabilities_path: vulnerabilities.vulnerabilities_path,
        vulnerability_project_path: vulnerabilities.project_rel_path,
        vulnerability_author_path: vulnerabilities.author_rel_path,
        vulnerability_resolver_path: vulnerabilities.resolver_rel_path,
        vulnerability_confirmer_path: vulnerabilities.confirmer_rel_path,
        vulnerability_dismisser_path: vulnerabilities.dismisser_rel_path,
        vulnerability_findings_path: findings.findings_path,
        vulnerability_has_finding_path: vulnerabilities.finding_rel_path,
        findings_scanner_path: findings.scanner_rel_path,
        findings_identifier_path: findings.identifier_rel_path,
        findings_initial_pipeline_path: findings.initial_pipeline_path,
        findings_latest_pipeline_path: findings.latest_pipeline_path,
        scanners_path,
        identifiers_path,
        feedback_path: feedback.feedback_path,
        vulnerability_feedback_path: feedback.vulnerability_rel_path,
        feedback_author_path: feedback.author_rel_path,
        feedback_pipeline_path: feedback.pipeline_rel_path,
        feedback_issue_path: feedback.issue_rel_path,
        feedback_mr_path: feedback.mr_rel_path,
        vulnerability_mr_link_path,
        vulnerability_issue_link_path,
    })
}

async fn extract_vulnerabilities(
    ctx: Arc<SessionContext>,
    output_dir: &Path,
) -> Result<VulnerabilityExport> {
    let vulnerabilities_path = output_dir.join(VULNERABILITY_NODE_TABLE.parquet_filename);
    let project_rel_path =
        output_dir.join(VULNERABILITY_NODE_TABLE.relationship_filename(&PROJECT_NODE_TABLE));
    let author_rel_path =
        output_dir.join(VULNERABILITY_NODE_TABLE.relationship_filename(&USER_NODE_TABLE));
    let resolver_rel_path = output_dir.join(format!(
        "{}_{}_to_{}.parquet",
        VULNERABILITY_RESOLVER_RELATIONSHIP_TABLE.name,
        VULNERABILITY_NODE_TABLE.name,
        USER_NODE_TABLE.name
    ));
    let confirmer_rel_path = output_dir.join(format!(
        "{}_{}_to_{}.parquet",
        VULNERABILITY_CONFIRMER_RELATIONSHIP_TABLE.name,
        VULNERABILITY_NODE_TABLE.name,
        USER_NODE_TABLE.name
    ));
    let dismisser_rel_path = output_dir.join(format!(
        "{}_{}_to_{}.parquet",
        VULNERABILITY_DISMISSER_RELATIONSHIP_TABLE.name,
        VULNERABILITY_NODE_TABLE.name,
        USER_NODE_TABLE.name
    ));
    let finding_rel_path = output_dir
        .join(VULNERABILITY_NODE_TABLE.relationship_filename(&VULNERABILITY_FINDING_NODE_TABLE));

    let schema = VULNERABILITY_NODE_TABLE.to_arrow_schema();
    let rel_project_schema = VULNERABILITY_PROJECT_RELATIONSHIP_TABLE.to_arrow_schema();
    let rel_author_schema = VULNERABILITY_AUTHOR_RELATIONSHIP_TABLE.to_arrow_schema();
    let rel_resolver_schema = VULNERABILITY_RESOLVER_RELATIONSHIP_TABLE.to_arrow_schema();
    let rel_confirmer_schema = VULNERABILITY_CONFIRMER_RELATIONSHIP_TABLE.to_arrow_schema();
    let rel_dismisser_schema = VULNERABILITY_DISMISSER_RELATIONSHIP_TABLE.to_arrow_schema();
    let rel_finding_schema = VULNERABILITY_FINDING_RELATIONSHIP_TABLE.to_arrow_schema();

    let vulnerabilities_df = match ctx.table("vulnerabilities").await {
        Ok(df) => df,
        Err(_) => {
            write_empty_parquet(&vulnerabilities_path, Arc::clone(&schema))?;
            write_empty_parquet(&project_rel_path, Arc::clone(&rel_project_schema))?;
            write_empty_parquet(&author_rel_path, Arc::clone(&rel_author_schema))?;
            write_empty_parquet(&resolver_rel_path, Arc::clone(&rel_resolver_schema))?;
            write_empty_parquet(&confirmer_rel_path, Arc::clone(&rel_confirmer_schema))?;
            write_empty_parquet(&dismisser_rel_path, Arc::clone(&rel_dismisser_schema))?;
            write_empty_parquet(&finding_rel_path, Arc::clone(&rel_finding_schema))?;
            return Ok(VulnerabilityExport {
                vulnerabilities_path,
                project_rel_path,
                author_rel_path,
                resolver_rel_path,
                confirmer_rel_path,
                dismisser_rel_path,
                finding_rel_path,
            });
        }
    };

    let vulnerability_nodes_df = vulnerabilities_df.select(vec![
        col("vulnerabilities.id").alias("id"),
        col("vulnerabilities.project_id").alias("project_id"),
        col("vulnerabilities.title").alias("title"),
        col("vulnerabilities.severity").alias("severity"),
        col("vulnerabilities.state").alias("state"),
        col("vulnerabilities.report_type").alias("report_type"),
        col("vulnerabilities.author_id").alias("author_id"),
        col("vulnerabilities.resolved_by_id").alias("resolved_by_id"),
        col("vulnerabilities.confirmed_by_id").alias("confirmed_by_id"),
        col("vulnerabilities.dismissed_by_id").alias("dismissed_by_id"),
        col("vulnerabilities.finding_id").alias("finding_id"),
        col("vulnerabilities.severity_overridden").alias("severity_overridden"),
        col("vulnerabilities.resolved_on_default_branch").alias("resolved_on_default_branch"),
        col("vulnerabilities.present_on_default_branch").alias("present_on_default_branch"),
        col("vulnerabilities.auto_resolved").alias("auto_resolved"),
        col("vulnerabilities.created_at").alias("created_at"),
        col("vulnerabilities.updated_at").alias("updated_at"),
        col("vulnerabilities.detected_at").alias("detected_at"),
        col("vulnerabilities.resolved_at").alias("resolved_at"),
        col("vulnerabilities.dismissed_at").alias("dismissed_at"),
    ])?;

    write_batches(
        vulnerability_nodes_df,
        Arc::clone(&schema),
        &vulnerabilities_path,
        &[
            "created_at",
            "updated_at",
            "detected_at",
            "resolved_at",
            "dismissed_at",
        ],
        VULNERABILITY_NODE_ENUMS,
    )
    .await?;

    let project_rel_df = ctx.table("vulnerabilities").await?.select(vec![
        col("id").alias("source_id"),
        col("project_id").alias("target_id"),
    ])?;
    write_batches(
        project_rel_df,
        Arc::clone(&rel_project_schema),
        &project_rel_path,
        &[],
        &[],
    )
    .await?;

    let author_rel_df = ctx
        .table("vulnerabilities")
        .await?
        .filter(col("author_id").is_not_null())?
        .select(vec![
            col("id").alias("source_id"),
            col("author_id").alias("target_id"),
        ])?;
    write_batches(
        author_rel_df,
        Arc::clone(&rel_author_schema),
        &author_rel_path,
        &[],
        &[],
    )
    .await?;

    let resolver_rel_df = ctx
        .table("vulnerabilities")
        .await?
        .filter(col("resolved_by_id").is_not_null())?
        .select(vec![
            col("id").alias("source_id"),
            col("resolved_by_id").alias("target_id"),
        ])?;
    write_batches(
        resolver_rel_df,
        Arc::clone(&rel_resolver_schema),
        &resolver_rel_path,
        &[],
        &[],
    )
    .await?;

    let confirmer_rel_df = ctx
        .table("vulnerabilities")
        .await?
        .filter(col("confirmed_by_id").is_not_null())?
        .select(vec![
            col("id").alias("source_id"),
            col("confirmed_by_id").alias("target_id"),
        ])?;
    write_batches(
        confirmer_rel_df,
        Arc::clone(&rel_confirmer_schema),
        &confirmer_rel_path,
        &[],
        &[],
    )
    .await?;

    let dismisser_rel_df = ctx
        .table("vulnerabilities")
        .await?
        .filter(col("dismissed_by_id").is_not_null())?
        .select(vec![
            col("id").alias("source_id"),
            col("dismissed_by_id").alias("target_id"),
        ])?;
    write_batches(
        dismisser_rel_df,
        Arc::clone(&rel_dismisser_schema),
        &dismisser_rel_path,
        &[],
        &[],
    )
    .await?;

    let finding_rel_df = ctx
        .table("vulnerabilities")
        .await?
        .filter(col("finding_id").is_not_null())?
        .select(vec![
            col("id").alias("source_id"),
            col("finding_id").alias("target_id"),
        ])?;
    write_batches(
        finding_rel_df,
        Arc::clone(&rel_finding_schema),
        &finding_rel_path,
        &[],
        &[],
    )
    .await?;

    Ok(VulnerabilityExport {
        vulnerabilities_path,
        project_rel_path,
        author_rel_path,
        resolver_rel_path,
        confirmer_rel_path,
        dismisser_rel_path,
        finding_rel_path,
    })
}

async fn extract_vulnerability_findings(
    ctx: Arc<SessionContext>,
    output_dir: &Path,
) -> Result<FindingExport> {
    let findings_path = output_dir.join(VULNERABILITY_FINDING_NODE_TABLE.parquet_filename);
    let scanner_rel_path = output_dir.join(
        VULNERABILITY_FINDING_NODE_TABLE.relationship_filename(&VULNERABILITY_SCANNER_NODE_TABLE),
    );
    let identifier_rel_path = output_dir.join(
        VULNERABILITY_FINDING_NODE_TABLE
            .relationship_filename(&VULNERABILITY_IDENTIFIER_NODE_TABLE),
    );
    let initial_pipeline_path = output_dir.join(format!(
        "{}_{}_to_{}.parquet",
        FINDING_INITIAL_PIPELINE_RELATIONSHIP_TABLE.name,
        VULNERABILITY_FINDING_NODE_TABLE.name,
        CI_PIPELINE_NODE_TABLE.name
    ));
    let latest_pipeline_path = output_dir.join(format!(
        "{}_{}_to_{}.parquet",
        FINDING_LATEST_PIPELINE_RELATIONSHIP_TABLE.name,
        VULNERABILITY_FINDING_NODE_TABLE.name,
        CI_PIPELINE_NODE_TABLE.name
    ));

    let schema = VULNERABILITY_FINDING_NODE_TABLE.to_arrow_schema();
    let scanner_schema = FINDING_SCANNER_RELATIONSHIP_TABLE.to_arrow_schema();
    let identifier_schema = FINDING_IDENTIFIER_RELATIONSHIP_TABLE.to_arrow_schema();
    let initial_schema = FINDING_INITIAL_PIPELINE_RELATIONSHIP_TABLE.to_arrow_schema();
    let latest_schema = FINDING_LATEST_PIPELINE_RELATIONSHIP_TABLE.to_arrow_schema();

    let findings_df = match ctx.table("vulnerability_occurrences").await {
        Ok(df) => df,
        Err(_) => {
            write_empty_parquet(&findings_path, Arc::clone(&schema))?;
            write_empty_parquet(&scanner_rel_path, Arc::clone(&scanner_schema))?;
            write_empty_parquet(&identifier_rel_path, Arc::clone(&identifier_schema))?;
            write_empty_parquet(&initial_pipeline_path, Arc::clone(&initial_schema))?;
            write_empty_parquet(&latest_pipeline_path, Arc::clone(&latest_schema))?;
            return Ok(FindingExport {
                findings_path,
                scanner_rel_path,
                identifier_rel_path,
                initial_pipeline_path,
                latest_pipeline_path,
            });
        }
    };

    let finding_nodes_df = findings_df.select(vec![
        col("vulnerability_occurrences.id").alias("id"),
        col("vulnerability_occurrences.project_id").alias("project_id"),
        col("vulnerability_occurrences.vulnerability_id").alias("vulnerability_id"),
        col("vulnerability_occurrences.scanner_id").alias("scanner_id"),
        col("vulnerability_occurrences.primary_identifier_id").alias("primary_identifier_id"),
        col("vulnerability_occurrences.severity").alias("severity"),
        col("vulnerability_occurrences.report_type").alias("report_type"),
        col("vulnerability_occurrences.detection_method").alias("detection_method"),
        col("vulnerability_occurrences.uuid").alias("uuid"),
        col("vulnerability_occurrences.name").alias("name"),
        col("vulnerability_occurrences.description").alias("description"),
        col("vulnerability_occurrences.solution").alias("solution"),
        col("vulnerability_occurrences.cve").alias("cve"),
        col("vulnerability_occurrences.initial_pipeline_id").alias("initial_pipeline_id"),
        col("vulnerability_occurrences.latest_pipeline_id").alias("latest_pipeline_id"),
        col("vulnerability_occurrences.created_at").alias("created_at"),
        col("vulnerability_occurrences.updated_at").alias("updated_at"),
        col("vulnerability_occurrences.detected_at").alias("detected_at"),
    ])?;

    write_batches(
        finding_nodes_df,
        Arc::clone(&schema),
        &findings_path,
        &["created_at", "updated_at", "detected_at"],
        FINDING_NODE_ENUMS,
    )
    .await?;

    let scanner_rel_df = ctx
        .table("vulnerability_occurrences")
        .await?
        .filter(col("scanner_id").is_not_null())?
        .select(vec![
            col("id").alias("source_id"),
            col("scanner_id").alias("target_id"),
        ])?;
    write_batches(
        scanner_rel_df,
        Arc::clone(&scanner_schema),
        &scanner_rel_path,
        &[],
        &[],
    )
    .await?;

    let identifier_rel_df = ctx
        .table("vulnerability_occurrences")
        .await?
        .filter(col("primary_identifier_id").is_not_null())?
        .select(vec![
            col("id").alias("source_id"),
            col("primary_identifier_id").alias("target_id"),
        ])?;
    write_batches(
        identifier_rel_df,
        Arc::clone(&identifier_schema),
        &identifier_rel_path,
        &[],
        &[],
    )
    .await?;

    // Only create relationships to pipelines that actually exist
    // Use LEFT JOIN to filter out orphaned pipeline references
    let pipelines_exist = match ctx.table("p_ci_pipelines").await {
        Ok(df) => df.select(vec![col("id").alias("pipeline_id")])?,
        Err(_) => {
            // No pipelines table exists, so no relationships possible
            write_empty_parquet(&initial_pipeline_path, Arc::clone(&initial_schema))?;
            write_empty_parquet(&latest_pipeline_path, Arc::clone(&latest_schema))?;
            return Ok(FindingExport {
                findings_path,
                scanner_rel_path,
                identifier_rel_path,
                initial_pipeline_path,
                latest_pipeline_path,
            });
        }
    };

    let initial_pipeline_rel_df = ctx
        .table("vulnerability_occurrences")
        .await?
        .filter(col("initial_pipeline_id").is_not_null())?
        .join(
            pipelines_exist.clone(),
            JoinType::Inner,
            &["initial_pipeline_id"],
            &["pipeline_id"],
            None,
        )?
        .select(vec![
            col("id").alias("source_id"),
            col("initial_pipeline_id").alias("target_id"),
        ])?;
    write_batches(
        initial_pipeline_rel_df,
        Arc::clone(&initial_schema),
        &initial_pipeline_path,
        &[],
        &[],
    )
    .await?;

    let latest_pipeline_rel_df = ctx
        .table("vulnerability_occurrences")
        .await?
        .filter(col("latest_pipeline_id").is_not_null())?
        .join(
            pipelines_exist,
            JoinType::Inner,
            &["latest_pipeline_id"],
            &["pipeline_id"],
            None,
        )?
        .select(vec![
            col("id").alias("source_id"),
            col("latest_pipeline_id").alias("target_id"),
        ])?;
    write_batches(
        latest_pipeline_rel_df,
        Arc::clone(&latest_schema),
        &latest_pipeline_path,
        &[],
        &[],
    )
    .await?;

    Ok(FindingExport {
        findings_path,
        scanner_rel_path,
        identifier_rel_path,
        initial_pipeline_path,
        latest_pipeline_path,
    })
}

async fn extract_vulnerability_scanners(
    ctx: Arc<SessionContext>,
    output_dir: &Path,
) -> Result<PathBuf> {
    let scanners_path = output_dir.join(VULNERABILITY_SCANNER_NODE_TABLE.parquet_filename);
    let schema = VULNERABILITY_SCANNER_NODE_TABLE.to_arrow_schema();

    let scanners_df = match ctx.table("vulnerability_scanners").await {
        Ok(df) => df,
        Err(_) => {
            write_empty_parquet(&scanners_path, Arc::clone(&schema))?;
            return Ok(scanners_path);
        }
    };

    let nodes_df = scanners_df.select(vec![
        col("vulnerability_scanners.id").alias("id"),
        col("vulnerability_scanners.project_id").alias("project_id"),
        col("vulnerability_scanners.external_id").alias("external_id"),
        col("vulnerability_scanners.name").alias("name"),
        col("vulnerability_scanners.vendor").alias("vendor"),
        col("vulnerability_scanners.created_at").alias("created_at"),
        col("vulnerability_scanners.updated_at").alias("updated_at"),
    ])?;

    write_batches(
        nodes_df,
        Arc::clone(&schema),
        &scanners_path,
        &["created_at", "updated_at"],
        &[],
    )
    .await?;

    Ok(scanners_path)
}

async fn extract_vulnerability_identifiers(
    ctx: Arc<SessionContext>,
    output_dir: &Path,
) -> Result<PathBuf> {
    let identifiers_path = output_dir.join(VULNERABILITY_IDENTIFIER_NODE_TABLE.parquet_filename);
    let schema = VULNERABILITY_IDENTIFIER_NODE_TABLE.to_arrow_schema();

    let identifiers_df = match ctx.table("vulnerability_identifiers").await {
        Ok(df) => df,
        Err(_) => {
            write_empty_parquet(&identifiers_path, Arc::clone(&schema))?;
            return Ok(identifiers_path);
        }
    };

    let nodes_df = identifiers_df.select(vec![
        col("vulnerability_identifiers.id").alias("id"),
        col("vulnerability_identifiers.project_id").alias("project_id"),
        col("vulnerability_identifiers.external_type").alias("external_type"),
        col("vulnerability_identifiers.external_id").alias("external_id"),
        col("vulnerability_identifiers.name").alias("name"),
        col("vulnerability_identifiers.url").alias("url"),
        col("vulnerability_identifiers.created_at").alias("created_at"),
        col("vulnerability_identifiers.updated_at").alias("updated_at"),
    ])?;

    write_batches(
        nodes_df,
        Arc::clone(&schema),
        &identifiers_path,
        &["created_at", "updated_at"],
        &[],
    )
    .await?;

    Ok(identifiers_path)
}

async fn extract_vulnerability_feedback(
    ctx: Arc<SessionContext>,
    output_dir: &Path,
) -> Result<FeedbackExport> {
    let feedback_path = output_dir.join(VULNERABILITY_FEEDBACK_NODE_TABLE.parquet_filename);
    let vulnerability_rel_path = output_dir.join(format!(
        "{}_{}_to_{}.parquet",
        VULNERABILITY_FEEDBACK_RELATIONSHIP_TABLE.name,
        VULNERABILITY_NODE_TABLE.name,
        VULNERABILITY_FEEDBACK_NODE_TABLE.name
    ));
    let author_rel_path =
        output_dir.join(VULNERABILITY_FEEDBACK_NODE_TABLE.relationship_filename(&USER_NODE_TABLE));
    let pipeline_rel_path = output_dir.join(format!(
        "{}_{}_to_{}.parquet",
        FEEDBACK_PIPELINE_RELATIONSHIP_TABLE.name,
        VULNERABILITY_FEEDBACK_NODE_TABLE.name,
        CI_PIPELINE_NODE_TABLE.name
    ));
    let issue_rel_path =
        output_dir.join(VULNERABILITY_FEEDBACK_NODE_TABLE.relationship_filename(&ISSUE_NODE_TABLE));
    let mr_rel_path = output_dir
        .join(VULNERABILITY_FEEDBACK_NODE_TABLE.relationship_filename(&MERGE_REQUEST_NODE_TABLE));

    let schema = VULNERABILITY_FEEDBACK_NODE_TABLE.to_arrow_schema();
    let vulnerability_rel_schema = VULNERABILITY_FEEDBACK_RELATIONSHIP_TABLE.to_arrow_schema();
    let author_rel_schema = FEEDBACK_AUTHOR_RELATIONSHIP_TABLE.to_arrow_schema();
    let pipeline_rel_schema = FEEDBACK_PIPELINE_RELATIONSHIP_TABLE.to_arrow_schema();
    let issue_rel_schema = FEEDBACK_ISSUE_RELATIONSHIP_TABLE.to_arrow_schema();
    let mr_rel_schema = FEEDBACK_MR_RELATIONSHIP_TABLE.to_arrow_schema();

    let feedback_df = match ctx.table("vulnerability_feedback").await {
        Ok(df) => df,
        Err(_) => {
            write_empty_parquet(&feedback_path, Arc::clone(&schema))?;
            write_empty_parquet(
                &vulnerability_rel_path,
                Arc::clone(&vulnerability_rel_schema),
            )?;
            write_empty_parquet(&author_rel_path, Arc::clone(&author_rel_schema))?;
            write_empty_parquet(&pipeline_rel_path, Arc::clone(&pipeline_rel_schema))?;
            write_empty_parquet(&issue_rel_path, Arc::clone(&issue_rel_schema))?;
            write_empty_parquet(&mr_rel_path, Arc::clone(&mr_rel_schema))?;
            return Ok(FeedbackExport {
                feedback_path,
                vulnerability_rel_path,
                author_rel_path,
                pipeline_rel_path,
                issue_rel_path,
                mr_rel_path,
            });
        }
    };

    let feedback_nodes_df = feedback_df.clone().select(vec![
        col("vulnerability_feedback.id").alias("id"),
        col("vulnerability_feedback.project_id").alias("project_id"),
        col("vulnerability_feedback.author_id").alias("author_id"),
        col("vulnerability_feedback.pipeline_id").alias("pipeline_id"),
        col("vulnerability_feedback.issue_id").alias("issue_id"),
        col("vulnerability_feedback.merge_request_id").alias("merge_request_id"),
        col("vulnerability_feedback.feedback_type").alias("feedback_type"),
        col("vulnerability_feedback.category").alias("category"),
        col("vulnerability_feedback.dismissal_reason").alias("dismissal_reason"),
        col("vulnerability_feedback.comment").alias("comment"),
        col("vulnerability_feedback.comment_timestamp").alias("comment_timestamp"),
        col("vulnerability_feedback.finding_uuid").alias("finding_uuid"),
        col("vulnerability_feedback.created_at").alias("created_at"),
        col("vulnerability_feedback.updated_at").alias("updated_at"),
    ])?;

    write_batches(
        feedback_nodes_df,
        Arc::clone(&schema),
        &feedback_path,
        &["comment_timestamp", "created_at", "updated_at"],
        FEEDBACK_NODE_ENUMS,
    )
    .await?;

    let occurrences = match ctx.table("vulnerability_occurrences").await {
        Ok(df) => df.select(vec![
            col("uuid").alias("occurrence_uuid"),
            col("vulnerability_id").alias("vulnerability_id"),
        ])?,
        Err(_) => ctx
            .sql(
                "SELECT CAST(NULL AS VARCHAR) AS occurrence_uuid, CAST(NULL AS BIGINT) AS vulnerability_id WHERE FALSE",
            )
            .await
            .context("failed to build empty vulnerability_occurrences frame")?,
    };

    let vulnerability_feedback_rel_df = feedback_df
        .join(
            occurrences,
            JoinType::Left,
            &["finding_uuid"],
            &["occurrence_uuid"],
            None,
        )?
        .filter(col("vulnerability_id").is_not_null())?
        .select(vec![
            col("vulnerability_id").alias("source_id"),
            col("id").alias("target_id"),
        ])?;
    write_batches(
        vulnerability_feedback_rel_df,
        Arc::clone(&vulnerability_rel_schema),
        &vulnerability_rel_path,
        &[],
        &[],
    )
    .await?;

    let author_rel_df = ctx
        .table("vulnerability_feedback")
        .await?
        .filter(col("author_id").is_not_null())?
        .select(vec![
            col("id").alias("source_id"),
            col("author_id").alias("target_id"),
        ])?;
    write_batches(
        author_rel_df,
        Arc::clone(&author_rel_schema),
        &author_rel_path,
        &[],
        &[],
    )
    .await?;

    // Only create relationships to pipelines that actually exist
    let pipelines_exist_for_feedback = match ctx.table("p_ci_pipelines").await {
        Ok(df) => df.select(vec![col("id").alias("pipeline_id")])?,
        Err(_) => {
            // No pipelines table exists, so no relationships possible
            write_empty_parquet(&pipeline_rel_path, Arc::clone(&pipeline_rel_schema))?;
            // Continue processing other relationships
            let issue_rel_df = ctx
                .table("vulnerability_feedback")
                .await?
                .filter(col("issue_id").is_not_null())?
                .select(vec![
                    col("id").alias("source_id"),
                    col("issue_id").alias("target_id"),
                ])?;
            write_batches(
                issue_rel_df,
                Arc::clone(&issue_rel_schema),
                &issue_rel_path,
                &[],
                &[],
            )
            .await?;

            let mr_rel_df = ctx
                .table("vulnerability_feedback")
                .await?
                .filter(col("merge_request_id").is_not_null())?
                .select(vec![
                    col("id").alias("source_id"),
                    col("merge_request_id").alias("target_id"),
                ])?;
            write_batches(
                mr_rel_df,
                Arc::clone(&mr_rel_schema),
                &mr_rel_path,
                &[],
                &[],
            )
            .await?;

            return Ok(FeedbackExport {
                feedback_path,
                vulnerability_rel_path,
                author_rel_path,
                pipeline_rel_path,
                issue_rel_path,
                mr_rel_path,
            });
        }
    };

    let pipeline_rel_df = ctx
        .table("vulnerability_feedback")
        .await?
        .filter(col("pipeline_id").is_not_null())?
        .join(
            pipelines_exist_for_feedback,
            JoinType::Inner,
            &["pipeline_id"],
            &["pipeline_id"],
            None,
        )?
        .select(vec![
            col("id").alias("source_id"),
            col("pipeline_id").alias("target_id"),
        ])?;
    write_batches(
        pipeline_rel_df,
        Arc::clone(&pipeline_rel_schema),
        &pipeline_rel_path,
        &[],
        &[],
    )
    .await?;

    let issue_rel_df = ctx
        .table("vulnerability_feedback")
        .await?
        .filter(col("issue_id").is_not_null())?
        .select(vec![
            col("id").alias("source_id"),
            col("issue_id").alias("target_id"),
        ])?;
    write_batches(
        issue_rel_df,
        Arc::clone(&issue_rel_schema),
        &issue_rel_path,
        &[],
        &[],
    )
    .await?;

    let mr_rel_df = ctx
        .table("vulnerability_feedback")
        .await?
        .filter(col("merge_request_id").is_not_null())?
        .select(vec![
            col("id").alias("source_id"),
            col("merge_request_id").alias("target_id"),
        ])?;
    write_batches(
        mr_rel_df,
        Arc::clone(&mr_rel_schema),
        &mr_rel_path,
        &[],
        &[],
    )
    .await?;

    Ok(FeedbackExport {
        feedback_path,
        vulnerability_rel_path,
        author_rel_path,
        pipeline_rel_path,
        issue_rel_path,
        mr_rel_path,
    })
}

async fn extract_vulnerability_links(
    ctx: Arc<SessionContext>,
    output_dir: &Path,
) -> Result<(PathBuf, PathBuf)> {
    let mr_links_path = output_dir.join(format!(
        "{}_{}_to_{}.parquet",
        VULNERABILITY_MR_LINK_RELATIONSHIP_TABLE.name,
        VULNERABILITY_NODE_TABLE.name,
        MERGE_REQUEST_NODE_TABLE.name
    ));
    let issue_links_path = output_dir.join(format!(
        "{}_{}_to_{}.parquet",
        VULNERABILITY_ISSUE_LINK_RELATIONSHIP_TABLE.name,
        VULNERABILITY_NODE_TABLE.name,
        ISSUE_NODE_TABLE.name
    ));

    let mr_schema = VULNERABILITY_MR_LINK_RELATIONSHIP_TABLE.to_arrow_schema();
    let issue_schema = VULNERABILITY_ISSUE_LINK_RELATIONSHIP_TABLE.to_arrow_schema();

    if let Ok(df) = ctx.table("vulnerability_merge_request_links").await {
        let rel_df = df.select(vec![
            col("vulnerability_id").alias("source_id"),
            col("merge_request_id").alias("target_id"),
            col("created_at").alias("created_at"),
            col("updated_at").alias("updated_at"),
        ])?;
        write_batches(
            rel_df,
            Arc::clone(&mr_schema),
            &mr_links_path,
            &["created_at", "updated_at"],
            &[],
        )
        .await?;
    } else {
        write_empty_parquet(&mr_links_path, Arc::clone(&mr_schema))?;
    }

    if let Ok(df) = ctx.table("vulnerability_issue_links").await {
        let rel_df = df.select(vec![
            col("vulnerability_id").alias("source_id"),
            col("issue_id").alias("target_id"),
            col("link_type").alias("link_type"),
            col("created_at").alias("created_at"),
            col("updated_at").alias("updated_at"),
        ])?;
        write_batches(
            rel_df,
            Arc::clone(&issue_schema),
            &issue_links_path,
            &["created_at", "updated_at"],
            ISSUE_LINK_REL_ENUMS,
        )
        .await?;
    } else {
        write_empty_parquet(&issue_links_path, Arc::clone(&issue_schema))?;
    }

    Ok((mr_links_path, issue_links_path))
}

fn build_transform_pipeline(
    timestamp_columns: &[&'static str],
    enum_mappings: &[EnumMapping],
) -> Option<TransformationPipeline> {
    if enum_mappings.is_empty() && timestamp_columns.is_empty() {
        return None;
    }

    let mut pipeline = TransformationPipeline::new();
    for mapping in enum_mappings {
        let variants = mapping.variants.iter().copied().collect::<Vec<_>>();
        pipeline = pipeline.add_int_to_string(mapping.column, variants, mapping.default);
    }
    for column in timestamp_columns {
        pipeline = pipeline.add_timestamp(column);
    }

    Some(pipeline)
}

async fn write_batches(
    dataframe: deltalake::datafusion::dataframe::DataFrame,
    schema: SchemaRef,
    path: &Path,
    timestamp_columns: &[&'static str],
    enum_mappings: &[EnumMapping],
) -> Result<()> {
    let mut writer = create_parquet_writer(path, Arc::clone(&schema))?;
    let mut stream = dataframe.execute_stream().await?;
    let pipeline = build_transform_pipeline(timestamp_columns, enum_mappings);

    while let Some(batch) = stream.try_next().await? {
        if batch.num_rows() == 0 {
            continue;
        }
        let mut batch = batch;
        if let Some(pipeline) = &pipeline {
            batch = pipeline
                .apply(batch)
                .context("Failed to apply vulnerability transformations")?;
        }
        writer
            .write(&batch)
            .context("Failed to write vulnerability export batch")?;
    }

    writer
        .close()
        .context("Failed to finalise vulnerability export")?;
    Ok(())
}

fn write_empty_parquet(path: &Path, schema: SchemaRef) -> Result<()> {
    let writer = create_parquet_writer(path, schema)?;
    writer.close().context("Failed to finalise empty parquet")?;
    Ok(())
}
