use axum::{
    extract::{Query, State},
    http::StatusCode,
    response::Json,
};
use kuzu::Connection;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use tracing::{error, info};

use crate::endpoints::namespace_graph::kuzu_value_to_json;
use crate::AppState;

#[derive(Debug, Serialize)]
pub struct DashboardResponse {
    pub dashboard_type: String,
    pub rows: Vec<HashMap<String, serde_json::Value>>,
    pub data_types: HashMap<String, String>,
}

#[derive(Debug, Deserialize)]
pub struct DashboardQuery {
    pub dashboard_type: String,
    #[serde(default = "default_limit")]
    pub limit: u32,
    #[serde(default)]
    pub project: Option<String>,
    #[serde(default)]
    pub entity: Option<String>,
}

fn default_limit() -> u32 {
    100
}

fn escape_single_quotes(value: &str) -> String {
    value.replace('\'', "''")
}

pub async fn namespace_dashboards_handler(
    State(state): State<AppState>,
    Query(query): Query<DashboardQuery>,
) -> Result<Json<DashboardResponse>, (StatusCode, String)> {
    info!(
        dashboard_type = %query.dashboard_type,
        limit = query.limit,
        "Fetching dashboard data"
    );

    let namespace_graph_path = state
        .namespace_graph_path
        .read()
        .map_err(|e| {
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                format!("Failed to read namespace graph path: {}", e),
            )
        })?
        .clone();

    if !namespace_graph_path.exists() {
        return Err((
            StatusCode::NOT_FOUND,
            format!(
                "Namespace graph database not found at {}",
                namespace_graph_path.display()
            ),
        ));
    }

    let db = state
        .database
        .get_or_create_database(namespace_graph_path.to_str().unwrap(), None)
        .ok_or((
            StatusCode::INTERNAL_SERVER_ERROR,
            "Failed to open database".to_string(),
        ))?;

    let conn = Connection::new(&db).map_err(|e| {
        (
            StatusCode::INTERNAL_SERVER_ERROR,
            format!("Failed to create connection: {}", e),
        )
    })?;

    let dashboard_config = match query.dashboard_type.as_str() {
        "ci_pipeline_analytics" => generate_ci_pipeline_analytics(&conn, query.limit)?,
        "developer_collaboration" => generate_developer_collaboration(&conn, query.limit)?,
        "issue_resolution_flow" => generate_issue_resolution_flow(&conn, query.limit)?,
        "vulnerability_impact" => generate_vulnerability_impact(&conn, query.limit)?,
        "cross_project_influence" => generate_cross_project_influence(&conn, query.limit)?,
        "epic_delivery_health" => generate_epic_delivery_health(&conn, query.limit)?,
        "vulnerability_blast_radius" => generate_vulnerability_blast_radius(&conn, query.limit)?,
        "orphaned_issues" => generate_orphaned_entities(
            &conn,
            query.limit,
            query.project.as_deref(),
            query.entity.as_deref(),
        )?,
        _ => {
            return Err((
                StatusCode::BAD_REQUEST,
                format!("Unknown dashboard type: {}", query.dashboard_type),
            ))
        }
    };

    Ok(Json(dashboard_config))
}

fn generate_ci_pipeline_analytics(
    conn: &Connection,
    limit: u32,
) -> Result<DashboardResponse, (StatusCode, String)> {
    let cypher_query = format!(
        "MATCH (user:gl_user)-[:AUTHORED_MR]->(mr:gl_mr)-[:MR_TO_PROJECT]->(project:gl_project) \
         OPTIONAL MATCH (pipeline:gl_ci_pipeline)-[:PIPELINE_FOR_MR]->(mr) \
         OPTIONAL MATCH (pipeline)-[:PIPELINE_HAS_STAGE]->(stage:gl_ci_stage)-[:STAGE_HAS_JOB]->(job:gl_ci_job) \
         WITH project.full_path as project, user.username as developer, \
              COUNT(DISTINCT mr.id) as mrs_authored, \
              COUNT(DISTINCT pipeline.id) as pipelines_triggered, \
              COALESCE(AVG(pipeline.duration) / 60.0, 0) as avg_duration_mins, \
              COUNT(DISTINCT CASE WHEN pipeline.status = 'success' THEN pipeline.id END) as pipeline_successes, \
              COUNT(DISTINCT job.id) as total_jobs_ran \
         WHERE mrs_authored > 0 \
         RETURN project, developer, mrs_authored, pipelines_triggered, \
                CAST(avg_duration_mins AS INT64) as avg_mins, \
                pipeline_successes, \
                CAST(COALESCE(pipeline_successes * 100.0 / NULLIF(pipelines_triggered, 0), 0) AS INT64) as success_rate, \
                total_jobs_ran \
         ORDER BY mrs_authored DESC LIMIT {}",
        limit.min(100)
    );

    execute_query_to_dashboard(conn, &cypher_query, "ci_pipeline_analytics")
}

fn generate_developer_collaboration(
    conn: &Connection,
    limit: u32,
) -> Result<DashboardResponse, (StatusCode, String)> {
    let cypher_query = format!(
        "MATCH (author:gl_user)-[:AUTHORED_MR]->(mr:gl_mr)-[:MR_TO_PROJECT]->(project:gl_project) \
         OPTIONAL MATCH (reviewer:gl_user)-[:REVIEWED_MR]->(mr) \
         WITH author.username as author, reviewer.username as reviewer, \
              project.full_path as project_path, \
              COUNT(DISTINCT mr.id) as mrs_reviewed \
         WHERE reviewer IS NOT NULL AND author <> reviewer \
         RETURN author, reviewer, project_path, mrs_reviewed \
         ORDER BY mrs_reviewed DESC LIMIT {}",
        limit.min(100)
    );

    execute_query_to_dashboard(conn, &cypher_query, "developer_collaboration")
}

fn generate_issue_resolution_flow(
    conn: &Connection,
    limit: u32,
) -> Result<DashboardResponse, (StatusCode, String)> {
    let cypher_query = format!(
        "MATCH (author:gl_user)-[:AUTHORED_ISSUE]->(issue:gl_issue)-[:ISSUE_IN_PROJECT]->(project:gl_project) \
         OPTIONAL MATCH (mr:gl_mr)-[:CLOSES]->(issue) \
         OPTIONAL MATCH (mr_author:gl_user)-[:AUTHORED_MR]->(mr) \
         OPTIONAL MATCH (reviewer:gl_user)-[:REVIEWED_MR]->(mr) \
         OPTIONAL MATCH (pipeline:gl_ci_pipeline)-[:PIPELINE_FOR_MR]->(mr) \
         WITH project.full_path as project, issue.iid as iid, issue.title as title, \
              author.username as issue_author, issue.state_id as state, \
              mr.iid as closing_mr, mr_author.username as mr_author, \
              reviewer.username as reviewer, \
              COUNT(DISTINCT pipeline.id) as ci_validations \
         WHERE issue_author IS NOT NULL \
         RETURN project, iid, title, issue_author, state, closing_mr, \
                mr_author, reviewer, ci_validations \
         ORDER BY iid DESC LIMIT {}",
        limit.min(100)
    );

    execute_query_to_dashboard(conn, &cypher_query, "issue_resolution_flow")
}

fn generate_vulnerability_impact(
    conn: &Connection,
    limit: u32,
) -> Result<DashboardResponse, (StatusCode, String)> {
    let cypher_query = format!(
        "MATCH (vuln:gl_vulnerability)-[:VULNERABILITY_IN_PROJECT]->(project:gl_project) \
         OPTIONAL MATCH (vuln)-[:VULNERABILITY_HAS_FINDING]->(finding:gl_vulnerability_finding) \
         OPTIONAL MATCH (finding)-[:FINDING_DETECTED_BY]->(scanner:gl_vulnerability_scanner) \
         OPTIONAL MATCH (vuln)-[:VULNERABILITY_LINKED_MR]->(mr:gl_mr) \
         OPTIONAL MATCH (mr_author:gl_user)-[:AUTHORED_MR]->(mr) \
         OPTIONAL MATCH (pipeline:gl_ci_pipeline)-[:PIPELINE_FOR_MR]->(mr) \
         WITH vuln.id as vuln_id, project.full_path as project, vuln.severity as severity, vuln.state as state, \
              COUNT(DISTINCT finding.id) as findings, scanner.name as detected_by, \
              COUNT(DISTINCT mr.id) as fix_mrs, mr_author.username as fixed_by, \
              COUNT(DISTINCT pipeline.id) as validation_pipelines \
         RETURN vuln_id, project, severity, state, findings, detected_by, \
                fix_mrs, fixed_by, validation_pipelines \
         ORDER BY severity, findings DESC LIMIT {}",
        limit.min(100)
    );

    execute_query_to_dashboard(conn, &cypher_query, "vulnerability_impact")
}

fn generate_vulnerability_blast_radius(
    conn: &Connection,
    limit: u32,
) -> Result<DashboardResponse, (StatusCode, String)> {
    let cypher_query = format!(
        "MATCH (v:gl_vulnerability)-[:VULNERABILITY_IN_PROJECT]->(project:gl_project) \
         WITH v, project \
         OPTIONAL MATCH path=(v)-[rel*1..2]->(neighbor) \
         WHERE label(neighbor) IN ['gl_project','gl_user','gl_vulnerability_finding','gl_ci_pipeline','gl_ci_stage','gl_ci_job','gl_ci_runner','gl_branch'] \
         WITH v, project, neighbor, MIN(length(path)) AS depth \
         WHERE neighbor IS NOT NULL \
         WITH v, project, \
              COUNT(DISTINCT CASE WHEN depth = 1 THEN neighbor END) AS depth1_neighbors, \
              COUNT(DISTINCT CASE WHEN depth = 2 THEN neighbor END) AS depth2_neighbors, \
              COUNT(DISTINCT neighbor) AS total_neighbors, \
              COLLECT(DISTINCT label(neighbor)) AS neighbor_labels, \
              CASE v.severity \
                   WHEN 'critical' THEN 10 \
                   WHEN 'high' THEN 6 \
                   WHEN 'medium' THEN 3 \
                   WHEN 'low' THEN 1 \
                   ELSE 2 \
              END AS severity_weight \
         RETURN \
           v.id AS vuln_id, \
           v.title AS title, \
           project.full_path AS project, \
           depth1_neighbors, \
           depth2_neighbors, \
           total_neighbors, \
           neighbor_labels, \
           severity_weight * (depth1_neighbors + depth2_neighbors * 0.6 + 1) AS blast_radius_score \
         ORDER BY blast_radius_score DESC, vuln_id \
         LIMIT {}",
        limit.min(100)
    );

    execute_query_to_dashboard(conn, &cypher_query, "vulnerability_blast_radius")
}

fn generate_cross_project_influence(
    conn: &Connection,
    limit: u32,
) -> Result<DashboardResponse, (StatusCode, String)> {
    let cypher_query = format!(
        "MATCH (dev:gl_user)-[:AUTHORED_MR]->(mr:gl_mr)-[:MR_TO_PROJECT]->(project:gl_project) \
         WITH dev.username as developer, dev.name as name, \
              COUNT(DISTINCT project.id) as authored_projects, \
              COUNT(DISTINCT mr.id) as total_mrs \
         WHERE authored_projects > 1 \
         OPTIONAL MATCH (dev_match:gl_user)-[:REVIEWED_MR]->(reviewed_mr:gl_mr)-[:MR_TO_PROJECT]->(reviewed_project:gl_project) \
         WHERE dev_match.username = developer \
         WITH developer, name, authored_projects, total_mrs, \
              COUNT(DISTINCT reviewed_project.id) as reviewed_projects, \
              COUNT(DISTINCT reviewed_mr.id) as reviews_given \
         RETURN developer, name, authored_projects, reviewed_projects, total_mrs, reviews_given, \
                (authored_projects + reviewed_projects) as project_reach \
         ORDER BY project_reach DESC LIMIT {}",
        limit.min(100)
    );

    execute_query_to_dashboard(conn, &cypher_query, "cross_project_influence")
}

fn generate_epic_delivery_health(
    conn: &Connection,
    limit: u32,
) -> Result<DashboardResponse, (StatusCode, String)> {
    let cypher_query = format!(
        "MATCH (root:gl_epic)
WITH root
OPTIONAL MATCH (child:gl_epic)-[:PARENT_EPIC*0..10]->(root)
OPTIONAL MATCH (child)-[:EPIC_HAS_ISSUE]->(issue:gl_issue)
WHERE issue IS NOT NULL
WITH root,
     COUNT(DISTINCT issue.id) AS total_issues,
     COUNT(DISTINCT CASE WHEN issue.state_id = 'closed' THEN issue.id ELSE NULL END) AS closed_issues
OPTIONAL MATCH (author_epic:gl_epic)-[:PARENT_EPIC*0..10]->(root)
OPTIONAL MATCH (author_epic)-[:EPIC_HAS_ISSUE]->(author_issue:gl_issue)
OPTIONAL MATCH (issue_author:gl_user)-[:AUTHORED_ISSUE]->(author_issue)
WHERE author_issue IS NOT NULL
WITH root, total_issues, closed_issues,
     COUNT(DISTINCT issue_author.id) AS issue_author_count
OPTIONAL MATCH (mr_epic:gl_epic)-[:PARENT_EPIC*0..10]->(root)
OPTIONAL MATCH (mr_epic)-[:EPIC_HAS_ISSUE]->(mr_issue:gl_issue)
OPTIONAL MATCH (mr:gl_mr)-[:CLOSES]->(mr_issue)
WHERE mr_issue IS NOT NULL
WITH root, total_issues, closed_issues, issue_author_count,
     COUNT(DISTINCT mr.id) AS mr_count,
     COUNT(
         DISTINCT
         CASE
             WHEN mr.state_id IN ['merged', 'closed']
             THEN mr.id
             ELSE NULL
         END
     ) AS merged_mr_count
OPTIONAL MATCH (mr_author_epic:gl_epic)-[:PARENT_EPIC*0..10]->(root)
OPTIONAL MATCH (mr_author_epic)-[:EPIC_HAS_ISSUE]->(mr_author_issue:gl_issue)
OPTIONAL MATCH (mr_author_mr:gl_mr)-[:CLOSES]->(mr_author_issue)
OPTIONAL MATCH (mr_author:gl_user)-[:AUTHORED_MR]->(mr_author_mr)
WHERE mr_author_issue IS NOT NULL AND mr_author_mr IS NOT NULL
WITH root, total_issues, closed_issues, issue_author_count, mr_count, merged_mr_count,
     COUNT(DISTINCT mr_author.id) AS mr_author_count
OPTIONAL MATCH (pipe_epic:gl_epic)-[:PARENT_EPIC*0..10]->(root)
OPTIONAL MATCH (pipe_epic)-[:EPIC_HAS_ISSUE]->(pipe_issue:gl_issue)
OPTIONAL MATCH (pipe_mr:gl_mr)-[:CLOSES]->(pipe_issue)
OPTIONAL MATCH (pipeline:gl_ci_pipeline)-[:PIPELINE_FOR_MR]->(pipe_mr)
WHERE pipe_issue IS NOT NULL AND pipe_mr IS NOT NULL
WITH root, total_issues, closed_issues, issue_author_count, mr_count, merged_mr_count, mr_author_count,
     COUNT(DISTINCT pipeline.id) AS ci_run_count
WITH root, total_issues, closed_issues, issue_author_count, mr_count, merged_mr_count, mr_author_count, ci_run_count
WHERE total_issues > 0
WITH root, total_issues, closed_issues, issue_author_count, mr_count, merged_mr_count, mr_author_count, ci_run_count
OPTIONAL MATCH (descendant:gl_epic)-[:PARENT_EPIC*0..10]->(root)
WITH root,
     total_issues,
     closed_issues,
     issue_author_count,
     mr_count,
     merged_mr_count,
     mr_author_count,
     ci_run_count,
     COUNT(DISTINCT descendant) AS epic_depth
WITH root,
     total_issues,
     closed_issues,
     issue_author_count,
     mr_count,
     merged_mr_count,
     mr_author_count,
     ci_run_count,
     epic_depth,
     CASE
         WHEN total_issues = 0 THEN 0
         ELSE CAST(((closed_issues * 100.0) / total_issues) AS INT64)
     END AS completion_pct
RETURN
  root.group_full_path AS group_path,
  root.iid AS iid,
  root.title AS epic_title,
  CAST(total_issues AS INT64) AS issues,
  CAST(closed_issues AS INT64) AS closed,
  completion_pct,
  CAST(issue_author_count AS INT64) AS issue_authors,
  CAST(mr_count AS INT64) AS mrs,
  CAST(merged_mr_count AS INT64) AS closed_mrs,
  CAST(mr_author_count AS INT64) AS mr_authors,
  CAST(ci_run_count AS INT64) AS ci_runs,
  CAST(epic_depth AS INT64) AS epic_depth,
  CAST(epic_depth AS INT64) AS total_sub_epics
ORDER BY issues DESC
LIMIT {}",
        limit.min(100)
    );

    execute_query_to_dashboard(conn, &cypher_query, "epic_delivery_health")
}

fn generate_orphaned_entities(
    conn: &Connection,
    limit: u32,
    project_filter: Option<&str>,
    entity: Option<&str>,
) -> Result<DashboardResponse, (StatusCode, String)> {
    let project_clause = project_filter
        .map(|project| {
            format!(
                "WHERE project.full_path = '{}'",
                escape_single_quotes(project)
            )
        })
        .unwrap_or_default();

    let limit = limit.min(100);
    let entity_kind = entity.unwrap_or("issue");

    let cypher_query = if entity_kind.eq_ignore_ascii_case("merge_request") {
        format!(
            "MATCH (mr:gl_mr)-[:MR_TO_PROJECT]->(project:gl_project)
WITH mr, project
{project_clause}
WHERE NOT EXISTS {{
  MATCH (mr)-[r]-()
  WHERE label(r) <> 'MR_TO_PROJECT'
    AND label(r) <> 'HAS_DESCRIPTION'
    AND label(r) <> 'AUTHORED_MR'
    AND label(r) <> 'ASSIGNED_TO_MR'
    AND label(r) <> 'REVIEWED_MR'
    AND label(r) <> 'SOURCE_BRANCH'
    AND label(r) <> 'TARGET_BRANCH'
    AND label(r) <> 'PIPELINE_FOR_MR'
}}
RETURN
  project.full_path AS project,
  mr.iid            AS iid,
  mr.title          AS title,
  mr.state_id       AS state,
  mr.created_at     AS created_at,
  mr.merged_at      AS merged_at,
  CASE
    WHEN mr.created_at IS NULL THEN NULL
    ELSE (to_epoch_ms(current_timestamp()) - to_epoch_ms(mr.created_at)) / 86400000.0
  END               AS days_open
ORDER BY created_at DESC
LIMIT {limit}"
        )
    } else {
        format!(
            "MATCH (issue:gl_issue)-[:ISSUE_IN_PROJECT]->(project:gl_project)
WITH issue, project
{project_clause}
WHERE NOT EXISTS {{
  MATCH (issue)-[r]-()
  WHERE label(r) <> 'ISSUE_IN_PROJECT'
    AND label(r) <> 'HAS_DESCRIPTION'
    AND label(r) <> 'AUTHORED_ISSUE'
    AND label(r) <> 'ASSIGNED_TO_ISSUE'
    AND label(r) <> 'NOTE_ON'
}}
RETURN
  project.full_path AS project,
  issue.iid         AS iid,
  issue.title       AS title,
  issue.state_id    AS state,
  issue.created_at  AS created_at,
  CASE
    WHEN issue.created_at IS NULL THEN NULL
    ELSE (to_epoch_ms(current_timestamp()) - to_epoch_ms(issue.created_at)) / 86400000.0
  END               AS days_open
ORDER BY created_at DESC
LIMIT {limit}"
        )
    };

    execute_query_to_dashboard(conn, &cypher_query, "orphaned_issues")
}

fn execute_query_to_dashboard(
    conn: &Connection,
    cypher_query: &str,
    dashboard_type: &str,
) -> Result<DashboardResponse, (StatusCode, String)> {
    let query_result = conn.query(cypher_query).map_err(|e| {
        error!("Dashboard query failed: {}", e);
        (
            StatusCode::INTERNAL_SERVER_ERROR,
            format!("Query failed: {}", e),
        )
    })?;

    let column_names = query_result.get_column_names().to_vec();

    let mut data_types = HashMap::new();
    for name in &column_names {
        data_types.insert(name.clone(), "VALUE".to_string());
    }

    let mut rows = Vec::new();
    for row_values in query_result {
        let mut row = HashMap::new();
        for (i, col_name) in column_names.iter().enumerate() {
            let value = kuzu_value_to_json(&row_values[i]);
            row.insert(col_name.clone(), value);
        }
        rows.push(row);
    }

    Ok(DashboardResponse {
        dashboard_type: dashboard_type.to_string(),
        rows,
        data_types,
    })
}
