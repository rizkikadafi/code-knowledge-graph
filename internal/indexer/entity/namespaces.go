package entity

import (
	"context"
	"database/sql"
	"strings"
)

// Namespaces indexes namespaces with description from namespace_details
type Namespaces struct {
	lakeDB *sql.DB
}

func NewNamespaces(lakeDB *sql.DB) *Namespaces {
	return &Namespaces{lakeDB: lakeDB}
}

func (n *Namespaces) Index(ctx context.Context, params IndexParams, writer Writer) (*IndexResult, error) {
	query, args := n.buildQuery(params)
	return streamAndWrite(ctx, n.lakeDB, query, args, writer)
}

func (n *Namespaces) buildQuery(params IndexParams) (string, []any) {
	var args []any

	query := `
		SELECT
			ns.id,
			ns.name,
			ns.path,
			ns.created_at,
			ns.updated_at,
			ns.visibility_level,
			ns.parent_id,
			ns._siphon_deleted AS deleted,
			ntp.traversal_path,
			nd.description
		FROM siphon_namespaces ns
		JOIN namespace_traversal_paths_mv ntp ON ns.id = ntp.id
		LEFT JOIN siphon_namespace_details nd ON ns.id = nd.namespace_id
		WHERE (ntp.traversal_path LIKE ? OR ntp.traversal_path = ?)`

	args = append(args, params.NamespaceScope+"/%", params.NamespaceScope)

	timeBounds, timeArgs := n.buildTimeBounds(params)
	if timeBounds != "" {
		query += " AND " + timeBounds
	}
	args = append(args, timeArgs...)

	return query, args
}

func (n *Namespaces) buildTimeBounds(params IndexParams) (string, []any) {
	var clauses []string
	var args []any

	if params.JobType == JobTypeInitial {
		clauses = append(clauses, "ns._siphon_replicated_at <= ?")
		args = append(args, params.Date)
	} else {
		if params.LastIndexed != nil {
			clauses = append(clauses, "ns._siphon_replicated_at > ?")
			args = append(args, *params.LastIndexed)
		}
		clauses = append(clauses, "ns._siphon_replicated_at <= ?")
		args = append(args, params.Date)
	}

	return strings.Join(clauses, " AND "), args
}
