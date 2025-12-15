package entity

import (
	"context"
	"database/sql"
	"strings"
)

// MergeRequests indexes merge requests with metrics from merge_request_metrics
type MergeRequests struct {
	lakeDB *sql.DB
}

func NewMergeRequests(lakeDB *sql.DB) *MergeRequests {
	return &MergeRequests{lakeDB: lakeDB}
}

func (m *MergeRequests) Index(ctx context.Context, params IndexParams, writer Writer) (*IndexResult, error) {
	query, args := m.buildQuery(params)
	return streamAndWrite(ctx, m.lakeDB, query, args, writer)
}

func (m *MergeRequests) buildQuery(params IndexParams) (string, []any) {
	var args []any

	query := `
		SELECT
			mr.id,
			mr.target_branch,
			mr.source_branch,
			mr.source_project_id,
			mr.author_id,
			mr.assignee_id,
			mr.title,
			mr.created_at,
			mr.updated_at,
			mr.milestone_id,
			mr.merge_status,
			mr.target_project_id,
			mr.iid,
			mr.description,
			mr.merge_user_id,
			mr.merge_commit_sha,
			mr.approvals_before_merge,
			mr.rebase_commit_sha,
			mr.in_progress_merge_commit_sha,
			mr.time_estimate,
			mr.squash,
			mr.state_id,
			mr.squash_commit_sha,
			mr.draft,
			mr.merged_commit_sha,
			mr.merge_when_pipeline_succeeds,
			mr._siphon_deleted AS deleted,
			ptp.traversal_path,
			mrm.latest_build_started_at,
			mrm.latest_build_finished_at,
			mrm.first_deployed_to_production_at,
			mrm.merged_at,
			mrm.latest_closed_by_id,
			mrm.latest_closed_at,
			mrm.first_comment_at,
			mrm.first_commit_at,
			mrm.last_commit_at,
			mrm.diff_size,
			mrm.modified_paths_size,
			mrm.commits_count,
			mrm.first_approved_at,
			mrm.first_reassigned_at,
			mrm.added_lines,
			mrm.removed_lines,
			mrm.reviewer_first_assigned_at
		FROM siphon_merge_requests mr
		JOIN project_traversal_paths_mv ptp ON mr.target_project_id = ptp.id
		LEFT JOIN siphon_merge_request_metrics mrm ON mr.id = mrm.merge_request_id
		WHERE (ptp.traversal_path LIKE ? OR ptp.traversal_path = ?)`

	args = append(args, params.NamespaceScope+"/%", params.NamespaceScope)

	timeBounds, timeArgs := m.buildTimeBounds(params)
	if timeBounds != "" {
		query += " AND " + timeBounds
	}
	args = append(args, timeArgs...)

	return query, args
}

func (m *MergeRequests) buildTimeBounds(params IndexParams) (string, []any) {
	var clauses []string
	var args []any

	if params.JobType == JobTypeInitial {
		clauses = append(clauses, "mr._siphon_replicated_at <= ?")
		args = append(args, params.Date)
	} else {
		if params.LastIndexed != nil {
			clauses = append(clauses, "mr._siphon_replicated_at > ?")
			args = append(args, *params.LastIndexed)
		}
		clauses = append(clauses, "mr._siphon_replicated_at <= ?")
		args = append(args, params.Date)
	}

	return strings.Join(clauses, " AND "), args
}
