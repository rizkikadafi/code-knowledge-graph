package entity

import (
	"context"
	"database/sql"
	"fmt"
	"strings"
)

// Base handles entities that use traversal-based queries from config
type Base struct {
	lakeDB *sql.DB
	entity string
	config Config
}

func NewBase(lakeDB *sql.DB, entity string, config Config) *Base {
	return &Base{
		lakeDB: lakeDB,
		entity: entity,
		config: config,
	}
}

func (b *Base) Index(ctx context.Context, params IndexParams, writer Writer) (*IndexResult, error) {
	query, args := b.buildQuery(params)
	return streamAndWrite(ctx, b.lakeDB, query, args, writer)
}

func (b *Base) buildQuery(params IndexParams) (string, []any) {
	sourceTable := "siphon_" + b.entity
	var args []any

	if len(b.config.Traversal) == 0 {
		return b.buildSimpleQuery(sourceTable, params)
	}

	selectCols := []string{sourceTable + ".*"}
	joins, traversalAlias := b.buildTraversalJoins(sourceTable)

	if traversalAlias != "" {
		selectCols = append(selectCols, traversalAlias+".traversal_path")
	}

	query := fmt.Sprintf("SELECT %s FROM %s", strings.Join(selectCols, ", "), sourceTable)
	query += " " + strings.Join(joins, " ")

	var whereClauses []string
	if traversalAlias != "" {
		whereClauses = append(whereClauses, fmt.Sprintf("(%s.traversal_path LIKE ? OR %s.traversal_path = ?)", traversalAlias, traversalAlias))
		args = append(args, params.NamespaceScope+"/%", params.NamespaceScope)
	}

	timeBounds, timeArgs := b.buildTimeBounds(sourceTable, params)
	if timeBounds != "" {
		whereClauses = append(whereClauses, timeBounds)
	}
	args = append(args, timeArgs...)

	if len(whereClauses) > 0 {
		query += " WHERE " + strings.Join(whereClauses, " AND ")
	}

	return query, args
}

func (b *Base) buildSimpleQuery(sourceTable string, params IndexParams) (string, []any) {
	var args []any
	query := fmt.Sprintf("SELECT * FROM %s", sourceTable)

	timeBounds, timeArgs := b.buildTimeBounds(sourceTable, params)
	if timeBounds != "" {
		query += " WHERE " + timeBounds
	}
	args = append(args, timeArgs...)

	return query, args
}

func (b *Base) buildTraversalJoins(sourceTable string) ([]string, string) {
	if len(b.config.Traversal) == 0 {
		return nil, ""
	}

	traversalSource := b.config.Traversal[0]
	traversalPath, ok := b.config.Paths[traversalSource.Source]
	if !ok {
		return nil, ""
	}

	var joins []string
	prevTable := sourceTable
	prevKey := traversalSource.Key
	var lastAlias string

	for i, step := range traversalPath.Path {
		alias := fmt.Sprintf("t%d", i)
		lastAlias = alias

		joins = append(joins, fmt.Sprintf("JOIN %s %s ON %s.%s = %s.%s",
			step.Table, alias, prevTable, prevKey, alias, step.Key))

		prevTable = alias
		prevKey = step.Value
	}

	return joins, lastAlias
}

func (b *Base) buildTimeBounds(alias string, params IndexParams) (string, []any) {
	var clauses []string
	var args []any

	if params.JobType == JobTypeInitial {
		clauses = append(clauses, fmt.Sprintf("%s._siphon_replicated_at <= ?", alias))
		args = append(args, params.Date)
	} else {
		if params.LastIndexed != nil {
			clauses = append(clauses, fmt.Sprintf("%s._siphon_replicated_at > ?", alias))
			args = append(args, *params.LastIndexed)
		}
		clauses = append(clauses, fmt.Sprintf("%s._siphon_replicated_at <= ?", alias))
		args = append(args, params.Date)
	}

	return strings.Join(clauses, " AND "), args
}
