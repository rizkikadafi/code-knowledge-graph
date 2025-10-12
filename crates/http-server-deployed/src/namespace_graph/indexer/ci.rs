use std::path::{Path, PathBuf};
use std::sync::Arc;

use anyhow::{Context, Result};
use deltalake::arrow::datatypes::{DataType, SchemaRef};
use deltalake::datafusion::logical_expr::cast;
use deltalake::datafusion::prelude::{col, JoinType, SessionContext};
use futures::TryStreamExt;

use crate::namespace_graph::data_model::{
    CI_JOB_NODE_TABLE, CI_JOB_RUNNING_ON_RELATIONSHIP_TABLE, CI_JOB_TO_PIPELINE_RELATIONSHIP_TABLE,
    CI_JOB_TO_RUNNER_MACHINE_RELATIONSHIP_TABLE, CI_JOB_TO_RUNNER_RELATIONSHIP_TABLE,
    CI_PIPELINE_HAS_STAGE_RELATIONSHIP_TABLE, CI_PIPELINE_HAS_VARIABLE_RELATIONSHIP_TABLE,
    CI_PIPELINE_NODE_TABLE, CI_PIPELINE_TO_MR_RELATIONSHIP_TABLE,
    CI_PIPELINE_TO_PROJECT_RELATIONSHIP_TABLE, CI_PIPELINE_TRIGGERED_BY_RELATIONSHIP_TABLE,
    CI_PIPELINE_VARIABLE_NODE_TABLE, CI_RUNNER_MACHINE_NODE_TABLE,
    CI_RUNNER_MACHINE_TO_RUNNER_RELATIONSHIP_TABLE, CI_RUNNER_NODE_TABLE,
    CI_RUNNER_TO_GROUP_RELATIONSHIP_TABLE, CI_RUNNER_TO_PROJECT_RELATIONSHIP_TABLE,
    CI_STAGE_HAS_JOB_RELATIONSHIP_TABLE, CI_STAGE_NODE_TABLE,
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

const CI_STATUS_VALUES: &[(i64, &str)] = &[
    // Source: app/models/concerns/ci/has_status.rb::STATUSES_ENUM
    (0, "created"),
    (1, "pending"),
    (2, "running"),
    (3, "success"),
    (4, "failed"),
    (5, "canceled"),
    (6, "skipped"),
    (7, "manual"),
    (8, "scheduled"),
    (9, "preparing"),
    (10, "waiting_for_resource"),
    (11, "waiting_for_callback"),
    (12, "canceling"),
];

const CI_PIPELINE_SOURCE_VALUES: &[(i64, &str)] = &[
    // Source: app/models/concerns/enums/ci/pipeline.rb::sources
    (1, "push"),
    (2, "web"),
    (3, "trigger"),
    (4, "schedule"),
    (5, "api"),
    (6, "external"),
    (7, "pipeline"),
    (8, "chat"),
    (9, "webide"),
    (10, "merge_request_event"),
    (11, "external_pull_request_event"),
    (12, "parent_pipeline"),
    (13, "ondemand_dast_scan"),
    (14, "ondemand_dast_validation"),
    (15, "security_orchestration_policy"),
    (16, "container_registry_push"),
    (17, "duo_workflow"),
    (18, "pipeline_execution_policy_schedule"),
];

const CI_PIPELINE_CONFIG_SOURCE_VALUES: &[(i64, &str)] = &[
    // Source: app/models/concerns/enums/ci/pipeline.rb::config_sources
    (1, "repository_source"),
    (2, "auto_devops_source"),
    (3, "webide_source"),
    (4, "remote_source"),
    (5, "external_project_source"),
    (6, "bridge_source"),
    (7, "parameter_source"),
    (8, "compliance_source"),
    (9, "security_policies_default_source"),
    (10, "pipeline_execution_policy_forced"),
];

const CI_PIPELINE_FAILURE_REASON_VALUES: &[(i64, &str)] = &[
    // Source: app/models/concerns/enums/ci/pipeline.rb::failure_reasons
    (0, "unknown_failure"),
    (1, "config_error"),
    (2, "external_validation_failure"),
    (3, "user_not_verified"),
    (21, "size_limit_exceeded"),
    (22, "job_activity_limit_exceeded"),
    (23, "deployments_limit_exceeded"),
    (25, "project_deleted"),
    (26, "filtered_by_rules"),
    (27, "filtered_by_workflow_rules"),
    (28, "composite_identity_forbidden"),
    (29, "pipeline_ref_creation_failure"),
];

const CI_PIPELINE_AUTO_CANCEL_VALUES: &[(i64, &str)] = &[
    // Source: app/models/ci/pipeline_metadata.rb
    (0, "conservative"),
    (1, "interruptible"),
    (2, "none"),
];

const CI_PIPELINE_AUTO_CANCEL_ON_JOB_FAILURE_VALUES: &[(i64, &str)] = &[
    // Source: app/models/ci/pipeline_metadata.rb
    (0, "none"),
    (1, "all"),
];

const CI_COMMIT_STATUS_FAILURE_REASON_VALUES: &[(i64, &str)] = &[
    // Source: app/models/concerns/enums/ci/commit_status.rb::failure_reasons
    (1, "script_failure"),
    (2, "api_failure"),
    (3, "stuck_or_timeout_failure"),
    (4, "runner_system_failure"),
    (5, "missing_dependency_failure"),
    (6, "runner_unsupported"),
    (7, "stale_schedule"),
    (8, "job_execution_timeout"),
    (9, "archived_failure"),
    (10, "unmet_prerequisites"),
    (11, "scheduler_failure"),
    (12, "data_integrity_failure"),
    (13, "forward_deployment_failure"),
    (14, "user_blocked"),
    (15, "project_deleted"),
    (16, "ci_quota_exceeded"),
    (17, "pipeline_loop_detected"),
    (18, "no_matching_runner"),
    (19, "trace_size_exceeded"),
    (20, "builds_disabled"),
    (21, "environment_creation_failure"),
    (22, "deployment_rejected"),
    (23, "failed_outdated_deployment_job"),
    (24, "runner_provisioning_timeout"),
    (1000, "protected_environment_failure"),
    (1001, "insufficient_bridge_permissions"),
    (1002, "downstream_bridge_project_not_found"),
    (1003, "invalid_bridge_trigger"),
    (1004, "upstream_bridge_project_not_found"),
    (1005, "insufficient_upstream_permissions"),
    (1006, "bridge_pipeline_is_child_pipeline"),
    (1007, "downstream_pipeline_creation_failed"),
    (1008, "secrets_provider_not_found"),
    (1009, "reached_max_descendant_pipelines_depth"),
    (1010, "ip_restriction_failure"),
    (1011, "reached_max_pipeline_hierarchy_size"),
    (1012, "reached_downstream_pipeline_trigger_rate_limit"),
];

const CI_RUNNER_TYPE_VALUES: &[(i64, &str)] = &[
    // Source: app/models/ci/runner.rb::runner_type
    (1, "instance_type"),
    (2, "group_type"),
    (3, "project_type"),
];

const CI_RUNNER_ACCESS_LEVEL_VALUES: &[(i64, &str)] = &[
    // Source: app/models/ci/runner.rb::access_level
    (0, "not_protected"),
    (1, "ref_protected"),
];

const CI_RUNNER_CREATION_STATE_VALUES: &[(i64, &str)] = &[
    // Source: app/models/ci/runner.rb::creation_state & app/models/ci/runner_manager.rb
    (0, "started"),
    (100, "finished"),
];

const CI_RUNNER_REGISTRATION_TYPE_VALUES: &[(i64, &str)] = &[
    // Source: app/models/ci/runner.rb::registration_type
    (0, "registration_token"),
    (1, "authenticated_user"),
];

const CI_RUNNER_EXECUTOR_TYPE_VALUES: &[(i64, &str)] = &[
    // Source: app/models/concerns/ci/has_runner_executor.rb
    (0, "unknown"),
    (1, "custom"),
    (2, "shell"),
    (3, "docker"),
    (4, "docker_windows"),
    (5, "docker_ssh"),
    (6, "ssh"),
    (7, "parallels"),
    (8, "virtualbox"),
    (9, "docker_machine"),
    (10, "docker_ssh_machine"),
    (11, "kubernetes"),
    (12, "docker_autoscaler"),
    (13, "instance"),
];

const PIPELINE_NODE_ENUMS: &[EnumMapping] = &[
    // Note: status is already STRING in Delta Lake (transformed by GitLab Lake processor)
    EnumMapping::new("source", CI_PIPELINE_SOURCE_VALUES, "unknown"),
    EnumMapping::new("config_source", CI_PIPELINE_CONFIG_SOURCE_VALUES, "unknown"),
    EnumMapping::new(
        "failure_reason",
        CI_PIPELINE_FAILURE_REASON_VALUES,
        "unknown",
    ),
    EnumMapping::new(
        "auto_cancel_on_new_commit",
        CI_PIPELINE_AUTO_CANCEL_VALUES,
        "unknown",
    ),
    EnumMapping::new(
        "auto_cancel_on_job_failure",
        CI_PIPELINE_AUTO_CANCEL_ON_JOB_FAILURE_VALUES,
        "unknown",
    ),
];

const STAGE_NODE_ENUMS: &[EnumMapping] = &[EnumMapping::new("status", CI_STATUS_VALUES, "unknown")];

const JOB_NODE_ENUMS: &[EnumMapping] = &[
    // Note: status is already STRING in Delta Lake (transformed by GitLab Lake processor)
    EnumMapping::new(
        "failure_reason",
        CI_COMMIT_STATUS_FAILURE_REASON_VALUES,
        "unknown",
    ),
];

const JOB_RUNNING_ENUMS: &[EnumMapping] = &[EnumMapping::new(
    "runner_type",
    CI_RUNNER_TYPE_VALUES,
    "unknown",
)];

const RUNNER_NODE_ENUMS: &[EnumMapping] = &[
    EnumMapping::new("runner_type", CI_RUNNER_TYPE_VALUES, "unknown"),
    EnumMapping::new("access_level", CI_RUNNER_ACCESS_LEVEL_VALUES, "unknown"),
    EnumMapping::new("creation_state", CI_RUNNER_CREATION_STATE_VALUES, "unknown"),
    EnumMapping::new(
        "registration_type",
        CI_RUNNER_REGISTRATION_TYPE_VALUES,
        "unknown",
    ),
];

const RUNNER_MACHINE_NODE_ENUMS: &[EnumMapping] = &[
    EnumMapping::new("runner_type", CI_RUNNER_TYPE_VALUES, "unknown"),
    EnumMapping::new("executor_type", CI_RUNNER_EXECUTOR_TYPE_VALUES, "unknown"),
    EnumMapping::new("creation_state", CI_RUNNER_CREATION_STATE_VALUES, "unknown"),
];

#[allow(dead_code)]
pub struct CiIndexData {
    pub pipelines_path: PathBuf,
    pub pipeline_to_project_path: PathBuf,
    pub pipeline_triggered_by_path: PathBuf,
    pub pipeline_to_mr_path: PathBuf,
    pub pipeline_has_stage_path: PathBuf,
    pub stages_path: PathBuf,
    pub stage_has_job_path: PathBuf,
    pub jobs_path: PathBuf,
    pub job_to_pipeline_path: PathBuf,
    pub job_to_runner_path: PathBuf,
    pub job_to_runner_machine_path: PathBuf,
    pub job_running_on_path: PathBuf,
    pub runners_path: PathBuf,
    pub runner_to_project_path: PathBuf,
    pub runner_to_group_path: PathBuf,
    pub runner_machines_path: PathBuf,
    pub runner_machine_to_runner_path: PathBuf,
    pub pipeline_variables_path: PathBuf,
    pub pipeline_has_variable_path: PathBuf,
}

struct CiPipelineExport {
    pipelines_path: PathBuf,
    pipeline_project_path: PathBuf,
    pipeline_user_path: PathBuf,
    pipeline_mr_path: PathBuf,
}

struct CiStageExport {
    stages_path: PathBuf,
    pipeline_stage_path: PathBuf,
    stage_job_path: PathBuf,
}

struct CiJobExport {
    jobs_path: PathBuf,
    job_pipeline_path: PathBuf,
    job_runner_path: PathBuf,
    job_runner_machine_path: PathBuf,
    job_running_on_path: PathBuf,
}

struct CiRunnerExport {
    runners_path: PathBuf,
    runner_project_path: PathBuf,
    runner_group_path: PathBuf,
    runner_machines_path: PathBuf,
    runner_machine_runner_path: PathBuf,
}

struct CiVariableExport {
    variables_path: PathBuf,
    pipeline_variable_rel_path: PathBuf,
}

pub async fn extract_ci_data(ctx: Arc<SessionContext>, output_dir: &Path) -> Result<CiIndexData> {
    let pipelines = extract_ci_pipelines(Arc::clone(&ctx), output_dir).await?;
    let stages = extract_ci_stages(Arc::clone(&ctx), output_dir).await?;
    let jobs = extract_ci_jobs(Arc::clone(&ctx), output_dir).await?;
    let runners = extract_ci_runners(Arc::clone(&ctx), output_dir).await?;
    let variables = extract_ci_pipeline_variables(Arc::clone(&ctx), output_dir).await?;

    Ok(CiIndexData {
        pipelines_path: pipelines.pipelines_path,
        pipeline_to_project_path: pipelines.pipeline_project_path,
        pipeline_triggered_by_path: pipelines.pipeline_user_path,
        pipeline_to_mr_path: pipelines.pipeline_mr_path,
        pipeline_has_stage_path: stages.pipeline_stage_path,
        stages_path: stages.stages_path,
        stage_has_job_path: stages.stage_job_path,
        jobs_path: jobs.jobs_path,
        job_to_pipeline_path: jobs.job_pipeline_path,
        job_to_runner_path: jobs.job_runner_path,
        job_to_runner_machine_path: jobs.job_runner_machine_path,
        job_running_on_path: jobs.job_running_on_path,
        runners_path: runners.runners_path,
        runner_to_project_path: runners.runner_project_path,
        runner_to_group_path: runners.runner_group_path,
        runner_machines_path: runners.runner_machines_path,
        runner_machine_to_runner_path: runners.runner_machine_runner_path,
        pipeline_variables_path: variables.variables_path,
        pipeline_has_variable_path: variables.pipeline_variable_rel_path,
    })
}

async fn extract_ci_pipelines(
    ctx: Arc<SessionContext>,
    output_dir: &Path,
) -> Result<CiPipelineExport> {
    let pipelines_path = output_dir.join(CI_PIPELINE_NODE_TABLE.parquet_filename);
    let pipeline_project_path = output_dir.join(
        CI_PIPELINE_NODE_TABLE
            .relationship_filename(&crate::namespace_graph::data_model::PROJECT_NODE_TABLE),
    );
    let pipeline_user_path = output_dir.join(
        CI_PIPELINE_NODE_TABLE
            .relationship_filename(&crate::namespace_graph::data_model::USER_NODE_TABLE),
    );
    let pipeline_mr_path = output_dir.join(
        CI_PIPELINE_NODE_TABLE
            .relationship_filename(&crate::namespace_graph::data_model::MERGE_REQUEST_NODE_TABLE),
    );

    let pipelines_schema = CI_PIPELINE_NODE_TABLE.to_arrow_schema();
    let rel_project_schema = CI_PIPELINE_TO_PROJECT_RELATIONSHIP_TABLE.to_arrow_schema();
    let rel_user_schema = CI_PIPELINE_TRIGGERED_BY_RELATIONSHIP_TABLE.to_arrow_schema();
    let rel_mr_schema = CI_PIPELINE_TO_MR_RELATIONSHIP_TABLE.to_arrow_schema();

    let pipelines_df = match ctx.table("p_ci_pipelines").await {
        Ok(df) => df,
        Err(_) => {
            write_empty_parquet(&pipelines_path, Arc::clone(&pipelines_schema))?;
            write_empty_parquet(&pipeline_project_path, Arc::clone(&rel_project_schema))?;
            write_empty_parquet(&pipeline_user_path, Arc::clone(&rel_user_schema))?;
            write_empty_parquet(&pipeline_mr_path, Arc::clone(&rel_mr_schema))?;
            return Ok(CiPipelineExport {
                pipelines_path,
                pipeline_project_path,
                pipeline_user_path,
                pipeline_mr_path,
            });
        }
    };

    let metadata_df = match ctx.table("ci_pipeline_metadata").await {
        Ok(df) => df.select(vec![
            col("pipeline_id"),
            col("partition_id").alias("metadata_partition_id"),
            col("project_id").alias("metadata_project_id"),
            col("name"),
            col("auto_cancel_on_new_commit"),
            col("auto_cancel_on_job_failure"),
        ])?,
        Err(_) => ctx
            .sql(
                "SELECT \
                 CAST(NULL AS BIGINT) AS pipeline_id, \
                 CAST(NULL AS BIGINT) AS metadata_partition_id, \
                 CAST(NULL AS BIGINT) AS metadata_project_id, \
                 CAST(NULL AS VARCHAR) AS name, \
                 CAST(NULL AS BIGINT) AS auto_cancel_on_new_commit, \
                 CAST(NULL AS BIGINT) AS auto_cancel_on_job_failure \
                 WHERE FALSE",
            )
            .await
            .context("failed to build empty pipeline metadata frame")?,
    };

    let joined = pipelines_df
        .join(
            metadata_df,
            JoinType::Left,
            &["id", "partition_id"],
            &["pipeline_id", "metadata_partition_id"],
            None,
        )?
        .join(
            ctx.table("project_full_path_lookup").await?,
            JoinType::Left,
            &["project_id"],
            &["project_id"],
            None,
        )?
        .select(vec![
            col("p_ci_pipelines.id").alias("id"),
            col("p_ci_pipelines.partition_id").alias("partition_id"),
            col("p_ci_pipelines.project_id").alias("project_id"),
            col("project_full_path_lookup.project_full_path").alias("project_full_path"),
            col("p_ci_pipelines.status").alias("status"),
            col("p_ci_pipelines.source").alias("source"),
            col("p_ci_pipelines.config_source").alias("config_source"),
            col("p_ci_pipelines.user_id").alias("user_id"),
            col("p_ci_pipelines.ref").alias("ref"),
            col("p_ci_pipelines.sha").alias("sha"),
            col("p_ci_pipelines.before_sha").alias("before_sha"),
            col("p_ci_pipelines.duration").alias("duration"),
            col("p_ci_pipelines.tag").alias("tag"),
            col("p_ci_pipelines.yaml_errors").alias("yaml_errors"),
            col("p_ci_pipelines.started_at").alias("started_at"),
            col("p_ci_pipelines.finished_at").alias("finished_at"),
            col("p_ci_pipelines.created_at").alias("created_at"),
            col("p_ci_pipelines.updated_at").alias("updated_at"),
            col("p_ci_pipelines.iid").alias("iid"),
            col("p_ci_pipelines.merge_request_id").alias("merge_request_id"),
            col("p_ci_pipelines.pipeline_schedule_id").alias("pipeline_schedule_id"),
            cast(col("name"), DataType::Utf8).alias("metadata_name"),
            col("auto_cancel_on_new_commit").alias("auto_cancel_on_new_commit"),
            col("auto_cancel_on_job_failure").alias("auto_cancel_on_job_failure"),
        ])?;

    write_batches(
        joined,
        Arc::clone(&pipelines_schema),
        &pipelines_path,
        &["started_at", "finished_at", "created_at", "updated_at"],
        PIPELINE_NODE_ENUMS,
    )
    .await?;

    let pipeline_project_df = ctx.table("p_ci_pipelines").await?.select(vec![
        col("id").alias("source_id"),
        col("project_id").alias("target_id"),
    ])?;
    write_batches(
        pipeline_project_df,
        Arc::clone(&rel_project_schema),
        &pipeline_project_path,
        &[],
        &[],
    )
    .await?;

    let pipeline_user_df = ctx
        .table("p_ci_pipelines")
        .await?
        .filter(col("user_id").is_not_null())?
        .select(vec![
            col("id").alias("source_id"),
            col("user_id").alias("target_id"),
        ])?;
    write_batches(
        pipeline_user_df,
        Arc::clone(&rel_user_schema),
        &pipeline_user_path,
        &[],
        &[],
    )
    .await?;

    let pipeline_mr_from_pipelines = ctx
        .table("p_ci_pipelines")
        .await?
        .filter(col("merge_request_id").is_not_null())?
        .select(vec![
            col("id").alias("source_id"),
            col("merge_request_id").alias("target_id"),
        ])?;

    let pipeline_mr_from_mrs = match ctx.table("merge_requests").await {
        Ok(mr_df) => mr_df
            .filter(col("head_pipeline_id").is_not_null())?
            .select(vec![
                col("head_pipeline_id").alias("source_id"),
                col("id").alias("target_id"),
            ])?,
        Err(_) => {
            ctx.sql("SELECT CAST(NULL AS BIGINT) AS source_id, CAST(NULL AS BIGINT) AS target_id WHERE FALSE")
                .await?
        }
    };

    let pipeline_mr_df = pipeline_mr_from_pipelines
        .union(pipeline_mr_from_mrs)?
        .distinct()?;

    write_batches(
        pipeline_mr_df,
        Arc::clone(&rel_mr_schema),
        &pipeline_mr_path,
        &[],
        &[],
    )
    .await?;

    Ok(CiPipelineExport {
        pipelines_path,
        pipeline_project_path,
        pipeline_user_path,
        pipeline_mr_path,
    })
}

async fn extract_ci_stages(ctx: Arc<SessionContext>, output_dir: &Path) -> Result<CiStageExport> {
    let stages_path = output_dir.join(CI_STAGE_NODE_TABLE.parquet_filename);
    let pipeline_stage_path =
        output_dir.join(CI_PIPELINE_NODE_TABLE.relationship_filename(&CI_STAGE_NODE_TABLE));
    let stage_job_path =
        output_dir.join(CI_STAGE_NODE_TABLE.relationship_filename(&CI_JOB_NODE_TABLE));

    let stages_schema = CI_STAGE_NODE_TABLE.to_arrow_schema();
    let rel_pipeline_stage_schema = CI_PIPELINE_HAS_STAGE_RELATIONSHIP_TABLE.to_arrow_schema();
    let rel_stage_job_schema = CI_STAGE_HAS_JOB_RELATIONSHIP_TABLE.to_arrow_schema();

    let stages_df = match ctx.table("p_ci_stages").await {
        Ok(df) => df,
        Err(_) => {
            write_empty_parquet(&stages_path, Arc::clone(&stages_schema))?;
            write_empty_parquet(&pipeline_stage_path, Arc::clone(&rel_pipeline_stage_schema))?;
            write_empty_parquet(&stage_job_path, Arc::clone(&rel_stage_job_schema))?;
            return Ok(CiStageExport {
                stages_path,
                pipeline_stage_path,
                stage_job_path,
            });
        }
    };

    let stages_nodes_df = stages_df.select(vec![
        col("p_ci_stages.id").alias("id"),
        col("p_ci_stages.partition_id").alias("partition_id"),
        col("p_ci_stages.pipeline_id").alias("pipeline_id"),
        col("p_ci_stages.partition_id").alias("pipeline_partition_id"),
        col("p_ci_stages.project_id").alias("project_id"),
        col("p_ci_stages.name").alias("name"),
        col("p_ci_stages.status").alias("status"),
        col("p_ci_stages.position").alias("position"),
        col("p_ci_stages.created_at").alias("created_at"),
        col("p_ci_stages.updated_at").alias("updated_at"),
    ])?;

    write_batches(
        stages_nodes_df,
        Arc::clone(&stages_schema),
        &stages_path,
        &["created_at", "updated_at"],
        STAGE_NODE_ENUMS,
    )
    .await?;

    let pipeline_stage_df = ctx.table("p_ci_stages").await?.select(vec![
        col("pipeline_id").alias("source_id"),
        col("id").alias("target_id"),
    ])?;
    write_batches(
        pipeline_stage_df,
        Arc::clone(&rel_pipeline_stage_schema),
        &pipeline_stage_path,
        &[],
        &[],
    )
    .await?;

    let stage_job_df = ctx
        .table("p_ci_builds")
        .await?
        .filter(col("stage_id").is_not_null())?
        .select(vec![
            col("stage_id").alias("source_id"),
            col("id").alias("target_id"),
        ])?;
    write_batches(
        stage_job_df,
        Arc::clone(&rel_stage_job_schema),
        &stage_job_path,
        &[],
        &[],
    )
    .await?;

    Ok(CiStageExport {
        stages_path,
        pipeline_stage_path,
        stage_job_path,
    })
}

async fn extract_ci_jobs(ctx: Arc<SessionContext>, output_dir: &Path) -> Result<CiJobExport> {
    let jobs_path = output_dir.join(CI_JOB_NODE_TABLE.parquet_filename);
    let job_pipeline_path =
        output_dir.join(CI_JOB_NODE_TABLE.relationship_filename(&CI_PIPELINE_NODE_TABLE));
    let job_runner_path =
        output_dir.join(CI_JOB_NODE_TABLE.relationship_filename(&CI_RUNNER_NODE_TABLE));
    let job_runner_machine_path =
        output_dir.join(CI_JOB_NODE_TABLE.relationship_filename(&CI_RUNNER_MACHINE_NODE_TABLE));
    let job_running_on_path = output_dir.join(format!(
        "{}_{}_to_{}.parquet",
        CI_JOB_RUNNING_ON_RELATIONSHIP_TABLE.name,
        CI_JOB_NODE_TABLE.name,
        CI_RUNNER_NODE_TABLE.name
    ));

    let jobs_schema = CI_JOB_NODE_TABLE.to_arrow_schema();
    let rel_job_pipeline_schema = CI_JOB_TO_PIPELINE_RELATIONSHIP_TABLE.to_arrow_schema();
    let rel_job_runner_schema = CI_JOB_TO_RUNNER_RELATIONSHIP_TABLE.to_arrow_schema();
    let rel_job_runner_machine_schema =
        CI_JOB_TO_RUNNER_MACHINE_RELATIONSHIP_TABLE.to_arrow_schema();
    let rel_job_running_on_schema = CI_JOB_RUNNING_ON_RELATIONSHIP_TABLE.to_arrow_schema();

    let jobs_df = match ctx.table("p_ci_builds").await {
        Ok(df) => df,
        Err(_) => {
            write_empty_parquet(&jobs_path, Arc::clone(&jobs_schema))?;
            write_empty_parquet(&job_pipeline_path, Arc::clone(&rel_job_pipeline_schema))?;
            write_empty_parquet(&job_runner_path, Arc::clone(&rel_job_runner_schema))?;
            write_empty_parquet(
                &job_runner_machine_path,
                Arc::clone(&rel_job_runner_machine_schema),
            )?;
            write_empty_parquet(&job_running_on_path, Arc::clone(&rel_job_running_on_schema))?;
            return Ok(CiJobExport {
                jobs_path,
                job_pipeline_path,
                job_runner_path,
                job_runner_machine_path,
                job_running_on_path,
            });
        }
    };

    let job_nodes_df = jobs_df
        .join(
            ctx.table("project_full_path_lookup").await?,
            JoinType::Left,
            &["project_id"],
            &["project_id"],
            None,
        )?
        .select(vec![
            col("p_ci_builds.id").alias("id"),
            col("p_ci_builds.partition_id").alias("partition_id"),
            col("p_ci_builds.commit_id").alias("pipeline_id"),
            col("p_ci_builds.upstream_pipeline_partition_id").alias("pipeline_partition_id"),
            col("p_ci_builds.stage_id").alias("stage_id"),
            col("p_ci_builds.partition_id").alias("stage_partition_id"),
            col("p_ci_builds.project_id").alias("project_id"),
            col("project_full_path_lookup.project_full_path").alias("project_full_path"),
            col("p_ci_builds.name").alias("name"),
            col("p_ci_builds.status").alias("status"),
            col("p_ci_builds.allow_failure").alias("allow_failure"),
            col("p_ci_builds.when").alias("execution_condition"),
            col("p_ci_builds.queued_at").alias("queued_at"),
            col("p_ci_builds.started_at").alias("started_at"),
            col("p_ci_builds.finished_at").alias("finished_at"),
            col("p_ci_builds.erased_at").alias("erased_at"),
            col("p_ci_builds.retried").alias("retried"),
            col("p_ci_builds.failure_reason").alias("failure_reason"),
            col("p_ci_builds.scheduled_at").alias("scheduled_at"),
            col("p_ci_builds.user_id").alias("user_id"),
            col("p_ci_builds.runner_id").alias("runner_id"),
            col("p_ci_builds.auto_canceled_by_id").alias("auto_canceled_by_id"),
        ])?;

    write_batches(
        job_nodes_df,
        Arc::clone(&jobs_schema),
        &jobs_path,
        &[
            "queued_at",
            "started_at",
            "finished_at",
            "erased_at",
            "scheduled_at",
        ],
        JOB_NODE_ENUMS,
    )
    .await?;

    let job_pipeline_df = ctx
        .table("p_ci_builds")
        .await?
        .filter(col("commit_id").is_not_null())?
        .select(vec![
            col("id").alias("source_id"),
            col("commit_id").alias("target_id"),
        ])?;
    write_batches(
        job_pipeline_df,
        Arc::clone(&rel_job_pipeline_schema),
        &job_pipeline_path,
        &[],
        &[],
    )
    .await?;

    let job_runner_df = ctx
        .table("p_ci_builds")
        .await?
        .filter(col("runner_id").is_not_null())?
        .select(vec![
            col("id").alias("source_id"),
            col("runner_id").alias("target_id"),
        ])?;
    write_batches(
        job_runner_df,
        Arc::clone(&rel_job_runner_schema),
        &job_runner_path,
        &[],
        &[],
    )
    .await?;

    if let Ok(df) = ctx.table("p_ci_runner_machine_builds").await {
        let job_runner_machine_df = df.select(vec![
            col("build_id").alias("source_id"),
            col("runner_machine_id").alias("target_id"),
        ])?;
        write_batches(
            job_runner_machine_df,
            Arc::clone(&rel_job_runner_machine_schema),
            &job_runner_machine_path,
            &[],
            &[],
        )
        .await?;
    } else {
        write_empty_parquet(
            &job_runner_machine_path,
            Arc::clone(&rel_job_runner_machine_schema),
        )?;
    }

    if let Ok(df) = ctx.table("ci_running_builds").await {
        let job_running_df = df.select(vec![
            col("build_id").alias("source_id"),
            col("runner_id").alias("target_id"),
            col("runner_type").alias("runner_type"),
            col("created_at").alias("started_at"),
        ])?;
        write_batches(
            job_running_df,
            Arc::clone(&rel_job_running_on_schema),
            &job_running_on_path,
            &["started_at"],
            JOB_RUNNING_ENUMS,
        )
        .await?;
    } else {
        write_empty_parquet(&job_running_on_path, Arc::clone(&rel_job_running_on_schema))?;
    }

    Ok(CiJobExport {
        jobs_path,
        job_pipeline_path,
        job_runner_path,
        job_runner_machine_path,
        job_running_on_path,
    })
}

async fn extract_ci_runners(ctx: Arc<SessionContext>, output_dir: &Path) -> Result<CiRunnerExport> {
    let runners_path = output_dir.join(CI_RUNNER_NODE_TABLE.parquet_filename);
    let runner_project_path = output_dir.join(
        CI_RUNNER_NODE_TABLE
            .relationship_filename(&crate::namespace_graph::data_model::PROJECT_NODE_TABLE),
    );
    let runner_group_path = output_dir.join(
        CI_RUNNER_NODE_TABLE
            .relationship_filename(&crate::namespace_graph::data_model::GROUP_NODE_TABLE),
    );
    let runner_machines_path = output_dir.join(CI_RUNNER_MACHINE_NODE_TABLE.parquet_filename);
    let runner_machine_runner_path =
        output_dir.join(CI_RUNNER_MACHINE_NODE_TABLE.relationship_filename(&CI_RUNNER_NODE_TABLE));

    let runner_schema = CI_RUNNER_NODE_TABLE.to_arrow_schema();
    let runner_project_schema = CI_RUNNER_TO_PROJECT_RELATIONSHIP_TABLE.to_arrow_schema();
    let runner_group_schema = CI_RUNNER_TO_GROUP_RELATIONSHIP_TABLE.to_arrow_schema();
    let runner_machine_schema = CI_RUNNER_MACHINE_NODE_TABLE.to_arrow_schema();
    let runner_machine_runner_schema =
        CI_RUNNER_MACHINE_TO_RUNNER_RELATIONSHIP_TABLE.to_arrow_schema();

    let runners_df = match ctx.table("ci_runners").await {
        Ok(df) => df,
        Err(_) => {
            write_empty_parquet(&runners_path, Arc::clone(&runner_schema))?;
            write_empty_parquet(&runner_project_path, Arc::clone(&runner_project_schema))?;
            write_empty_parquet(&runner_group_path, Arc::clone(&runner_group_schema))?;
            write_empty_parquet(&runner_machines_path, Arc::clone(&runner_machine_schema))?;
            write_empty_parquet(
                &runner_machine_runner_path,
                Arc::clone(&runner_machine_runner_schema),
            )?;
            return Ok(CiRunnerExport {
                runners_path,
                runner_project_path,
                runner_group_path,
                runner_machines_path,
                runner_machine_runner_path,
            });
        }
    };

    let runner_nodes_df = runners_df.select(vec![
        col("id").alias("id"),
        col("runner_type").alias("runner_type"),
        col("access_level").alias("access_level"),
        col("creation_state").alias("creation_state"),
        col("registration_type").alias("registration_type"),
        col("active").alias("active"),
        col("run_untagged").alias("run_untagged"),
        col("locked").alias("locked"),
        col("name").alias("name"),
        col("description").alias("description"),
        col("maintainer_note").alias("maintainer_note"),
        col("maximum_timeout").alias("maximum_timeout"),
        col("creator_id").alias("creator_id"),
        col("organization_id").alias("organization_id"),
        col("created_at").alias("created_at"),
        col("updated_at").alias("updated_at"),
        col("contacted_at").alias("contacted_at"),
        col("token_expires_at").alias("token_expires_at"),
    ])?;
    write_batches(
        runner_nodes_df,
        Arc::clone(&runner_schema),
        &runners_path,
        &[
            "created_at",
            "updated_at",
            "contacted_at",
            "token_expires_at",
        ],
        RUNNER_NODE_ENUMS,
    )
    .await?;

    if let Ok(df) = ctx.table("ci_runner_projects").await {
        let runner_project_df = df.select(vec![
            col("runner_id").alias("source_id"),
            col("project_id").alias("target_id"),
        ])?;
        write_batches(
            runner_project_df,
            Arc::clone(&runner_project_schema),
            &runner_project_path,
            &[],
            &[],
        )
        .await?;
    } else {
        write_empty_parquet(&runner_project_path, Arc::clone(&runner_project_schema))?;
    }

    if let Ok(df) = ctx.table("ci_runner_namespaces").await {
        let runner_group_df = df.select(vec![
            col("runner_id").alias("source_id"),
            col("namespace_id").alias("target_id"),
        ])?;
        write_batches(
            runner_group_df,
            Arc::clone(&runner_group_schema),
            &runner_group_path,
            &[],
            &[],
        )
        .await?;
    } else {
        write_empty_parquet(&runner_group_path, Arc::clone(&runner_group_schema))?;
    }

    let runner_machine_df = match ctx.table("ci_runner_machines").await {
        Ok(df) => df.select(vec![
            col("id").alias("id"),
            col("runner_id").alias("runner_id"),
            col("runner_type").alias("runner_type"),
            col("executor_type").alias("executor_type"),
            col("creation_state").alias("creation_state"),
            col("system_xid").alias("system_xid"),
            col("platform").alias("platform"),
            col("architecture").alias("architecture"),
            col("revision").alias("revision"),
            col("ip_address").alias("ip_address"),
            col("version").alias("version"),
            col("created_at").alias("created_at"),
            col("updated_at").alias("updated_at"),
            col("contacted_at").alias("contacted_at"),
            col("organization_id").alias("organization_id"),
        ])?,
        Err(_) => {
            write_empty_parquet(&runner_machines_path, Arc::clone(&runner_machine_schema))?;
            write_empty_parquet(
                &runner_machine_runner_path,
                Arc::clone(&runner_machine_runner_schema),
            )?;
            return Ok(CiRunnerExport {
                runners_path,
                runner_project_path,
                runner_group_path,
                runner_machines_path,
                runner_machine_runner_path,
            });
        }
    };

    write_batches(
        runner_machine_df,
        Arc::clone(&runner_machine_schema),
        &runner_machines_path,
        &["created_at", "updated_at", "contacted_at"],
        RUNNER_MACHINE_NODE_ENUMS,
    )
    .await?;

    let runner_machine_runner_df = ctx.table("ci_runner_machines").await?.select(vec![
        col("id").alias("source_id"),
        col("runner_id").alias("target_id"),
    ])?;
    write_batches(
        runner_machine_runner_df,
        Arc::clone(&runner_machine_runner_schema),
        &runner_machine_runner_path,
        &[],
        &[],
    )
    .await?;

    Ok(CiRunnerExport {
        runners_path,
        runner_project_path,
        runner_group_path,
        runner_machines_path,
        runner_machine_runner_path,
    })
}

async fn extract_ci_pipeline_variables(
    ctx: Arc<SessionContext>,
    output_dir: &Path,
) -> Result<CiVariableExport> {
    let variables_path = output_dir.join(CI_PIPELINE_VARIABLE_NODE_TABLE.parquet_filename);
    let pipeline_variable_rel_path = output_dir
        .join(CI_PIPELINE_NODE_TABLE.relationship_filename(&CI_PIPELINE_VARIABLE_NODE_TABLE));

    let variables_schema = CI_PIPELINE_VARIABLE_NODE_TABLE.to_arrow_schema();
    let rel_schema = CI_PIPELINE_HAS_VARIABLE_RELATIONSHIP_TABLE.to_arrow_schema();

    let variables_df = match ctx.table("p_ci_pipeline_variables").await {
        Ok(df) => df.select(vec![
            col("id").alias("id"),
            col("pipeline_id").alias("pipeline_id"),
            col("partition_id").alias("pipeline_partition_id"),
            col("project_id").alias("project_id"),
            col("key").alias("key"),
            col("value").alias("value"),
            col("raw").alias("raw"),
            col("variable_type").alias("variable_type"),
        ])?,
        Err(_) => {
            write_empty_parquet(&variables_path, Arc::clone(&variables_schema))?;
            write_empty_parquet(&pipeline_variable_rel_path, Arc::clone(&rel_schema))?;
            return Ok(CiVariableExport {
                variables_path,
                pipeline_variable_rel_path,
            });
        }
    };

    write_batches(
        variables_df,
        Arc::clone(&variables_schema),
        &variables_path,
        &[],
        &[],
    )
    .await?;

    let pipeline_variable_df = ctx.table("p_ci_pipeline_variables").await?.select(vec![
        col("pipeline_id").alias("source_id"),
        col("id").alias("target_id"),
    ])?;
    write_batches(
        pipeline_variable_df,
        Arc::clone(&rel_schema),
        &pipeline_variable_rel_path,
        &[],
        &[],
    )
    .await?;

    Ok(CiVariableExport {
        variables_path,
        pipeline_variable_rel_path,
    })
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
            batch = pipeline.apply(batch)?;
        }
        writer
            .write(&batch)
            .context("Failed to write CI export batch")?;
    }

    writer.close().context("Failed to finalise CI export")?;
    Ok(())
}

fn write_empty_parquet(path: &Path, schema: SchemaRef) -> Result<()> {
    let writer = create_parquet_writer(path, schema)?;
    writer.close().context("Failed to finalise empty parquet")?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use arrow::array::Int64Array;
    use deltalake::datafusion::prelude::SessionContext;
    use tempfile::TempDir;

    #[tokio::test]
    async fn test_pipeline_mr_bidirectional_extraction() -> Result<()> {
        use deltalake::datafusion::prelude::col;

        let _output_dir = TempDir::new()?;
        let ctx = Arc::new(SessionContext::new());

        let pipelines_df = ctx
            .sql(
                "SELECT 
                    CAST(100 AS BIGINT) AS id,
                    CAST(1 AS BIGINT) AS partition_id,
                    CAST(10 AS BIGINT) AS project_id,
                    CAST(77 AS BIGINT) AS merge_request_id
                UNION ALL
                SELECT 101, 1, 10, NULL
                UNION ALL  
                SELECT 102, 1, 10, 78",
            )
            .await?;
        ctx.register_table("p_ci_pipelines", pipelines_df.into_view())?;

        let mrs_df = ctx
            .sql(
                "SELECT
                    CAST(77 AS BIGINT) AS id,
                    CAST(101 AS BIGINT) AS head_pipeline_id
                UNION ALL
                SELECT 78, NULL
                UNION ALL
                SELECT 79, 102",
            )
            .await?;
        ctx.register_table("merge_requests", mrs_df.into_view())?;

        let pipeline_mr_from_pipelines = ctx
            .table("p_ci_pipelines")
            .await?
            .filter(col("merge_request_id").is_not_null())?
            .select(vec![
                col("id").alias("source_id"),
                col("merge_request_id").alias("target_id"),
            ])?;

        let pipeline_mr_from_mrs = ctx
            .table("merge_requests")
            .await?
            .filter(col("head_pipeline_id").is_not_null())?
            .select(vec![
                col("head_pipeline_id").alias("source_id"),
                col("id").alias("target_id"),
            ])?;

        let combined = pipeline_mr_from_pipelines
            .union(pipeline_mr_from_mrs)?
            .distinct()?;

        let batches: Vec<_> = combined.collect().await?;

        let mut all_source_ids = Vec::new();
        let mut all_target_ids = Vec::new();

        for batch in batches {
            let source_col = batch.column_by_name("source_id").unwrap();
            let target_col = batch.column_by_name("target_id").unwrap();

            let source_array = source_col.as_any().downcast_ref::<Int64Array>().unwrap();
            let target_array = target_col.as_any().downcast_ref::<Int64Array>().unwrap();

            for i in 0..batch.num_rows() {
                all_source_ids.push(source_array.value(i));
                all_target_ids.push(target_array.value(i));
            }
        }

        assert_eq!(
            all_source_ids.len(),
            4,
            "Should extract 4 total relationships: {:?}",
            all_source_ids
                .iter()
                .zip(all_target_ids.iter())
                .collect::<Vec<_>>()
        );

        let relationships: Vec<(i64, i64)> = all_source_ids
            .iter()
            .zip(all_target_ids.iter())
            .map(|(&s, &t)| (s, t))
            .collect();

        assert!(
            relationships.contains(&(100, 77)),
            "Should have 100->77 from pipelines.merge_request_id"
        );
        assert!(
            relationships.contains(&(101, 77)),
            "Should have 101->77 from mrs.head_pipeline_id"
        );
        assert!(
            relationships.contains(&(102, 78)),
            "Should have 102->78 from pipelines.merge_request_id"
        );
        assert!(
            relationships.contains(&(102, 79)),
            "Should have 102->79 from mrs.head_pipeline_id"
        );

        Ok(())
    }
}
