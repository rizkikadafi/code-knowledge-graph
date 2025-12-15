package entity

import (
	"context"
	"database/sql"
	"fmt"
	"strconv"
	"strings"
	"time"
)

const DefaultBatchSize = 50000

type Writer interface {
	Write(ctx context.Context, rows []map[string]any) error
}

type IndexResult struct {
	RowsIndexed int64
	Errors      []error
}

func (r *IndexResult) AddError(err error) {
	r.Errors = append(r.Errors, err)
}

type Indexer interface {
	Index(ctx context.Context, params IndexParams, writer Writer) (*IndexResult, error)
}

type IndexParams struct {
	NamespaceScope string
	JobType        string
	Date           time.Time
	LastIndexed    *time.Time
}

type Config struct {
	Transformer string
	Traversal   []TraversalSource
	Paths       map[string]TraversalPath
}

type TraversalSource struct {
	Source string
	Key    string
}

type TraversalPath struct {
	Path []TraversalStep
}

type TraversalStep struct {
	Table string
	Key   string
	Value string
}

func Get(name string, lakeDB *sql.DB, config Config) (Indexer, error) {
	switch config.Transformer {
	case "SimpleTransformer":
		return NewBase(lakeDB, name, config), nil
	case "NamespaceTransformer":
		return NewNamespaces(lakeDB), nil
	case "MergeRequestTransformer":
		return NewMergeRequests(lakeDB), nil
	default:
		return nil, fmt.Errorf("unknown transformer: %s", config.Transformer)
	}
}

func extractOrganizationID(traversalPath string) int64 {
	if traversalPath == "" {
		return 0
	}
	parts := strings.Split(traversalPath, "/")
	orgID, _ := strconv.ParseInt(parts[0], 10, 64)
	return orgID
}

// streamAndWrite executes a query and streams results to the writer in batches
func streamAndWrite(ctx context.Context, db *sql.DB, query string, args []any, writer Writer) (*IndexResult, error) {
	result := &IndexResult{}

	rows, err := db.QueryContext(ctx, query, args...)
	if err != nil {
		return nil, fmt.Errorf("execute query: %w", err)
	}
	defer rows.Close()

	columns, err := rows.Columns()
	if err != nil {
		return nil, fmt.Errorf("get columns: %w", err)
	}

	batch := make([]map[string]any, 0, DefaultBatchSize)

	for rows.Next() {
		row, err := scanRow(rows, columns)
		if err != nil {
			result.AddError(fmt.Errorf("scan row: %w", err))
			continue
		}

		if traversalPath, ok := row["traversal_path"].(string); ok {
			row["organization_id"] = extractOrganizationID(traversalPath)
		}

		batch = append(batch, row)

		if len(batch) >= DefaultBatchSize {
			if err := writer.Write(ctx, batch); err != nil {
				result.AddError(fmt.Errorf("write batch: %w", err))
			} else {
				result.RowsIndexed += int64(len(batch))
			}
			batch = make([]map[string]any, 0, DefaultBatchSize)
		}
	}

	if err := rows.Err(); err != nil {
		result.AddError(fmt.Errorf("iterate rows: %w", err))
	}

	// Write remaining rows
	if len(batch) > 0 {
		if err := writer.Write(ctx, batch); err != nil {
			result.AddError(fmt.Errorf("write final batch: %w", err))
		} else {
			result.RowsIndexed += int64(len(batch))
		}
	}

	return result, nil
}

func scanRow(rows *sql.Rows, columns []string) (map[string]any, error) {
	values := make([]any, len(columns))
	valuePtrs := make([]any, len(columns))
	for i := range values {
		valuePtrs[i] = &values[i]
	}

	if err := rows.Scan(valuePtrs...); err != nil {
		return nil, err
	}

	row := make(map[string]any, len(columns))
	for i, col := range columns {
		row[col] = values[i]
	}
	return row, nil
}

const (
	JobTypeInitial     = "initial"
	JobTypeIncremental = "incremental"
)
