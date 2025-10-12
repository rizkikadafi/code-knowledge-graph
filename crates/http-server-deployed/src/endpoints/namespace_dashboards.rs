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
}

fn default_limit() -> u32 {
    100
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
        "MATCH (epic:gl_epic) \
         OPTIONAL MATCH (epic)-[:EPIC_HAS_ISSUE]->(issue:gl_issue) \
         OPTIONAL MATCH (issue_author:gl_user)-[:AUTHORED_ISSUE]->(issue) \
         OPTIONAL MATCH (mr:gl_mr)-[:CLOSES]->(issue) \
         OPTIONAL MATCH (mr_author:gl_user)-[:AUTHORED_MR]->(mr) \
         OPTIONAL MATCH (pipeline:gl_ci_pipeline)-[:PIPELINE_FOR_MR]->(mr) \
         WITH epic.group_full_path as group_path, epic.iid as iid, epic.title as title, \
              COUNT(DISTINCT issue.id) as issues, \
              COALESCE(SUM(CASE WHEN issue.state_id = 'closed' THEN 1 ELSE 0 END), 0) as closed, \
              COUNT(DISTINCT issue_author.id) as issue_authors, \
              COUNT(DISTINCT mr.id) as mrs, \
              COUNT(DISTINCT mr_author.id) as mr_authors, \
              COUNT(DISTINCT pipeline.id) as ci_runs \
         WHERE issues > 0 \
         RETURN group_path, iid, title, issues, closed, \
                CAST(COALESCE(closed * 100.0 / NULLIF(issues, 0), 0) AS INT64) as completion_pct, \
                issue_authors, mrs, mr_authors, ci_runs \
         ORDER BY issues DESC LIMIT {}",
        limit.min(100)
    );

    execute_query_to_dashboard(conn, &cypher_query, "epic_delivery_health")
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
