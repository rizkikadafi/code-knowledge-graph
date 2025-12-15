package indexer

import (
	"context"
	"database/sql"
	"fmt"
	"sort"
	"strings"

	"gitlab.com/gitlab-org/labkit/log"
	"gitlab.com/gitlab-org/rust/knowledge-graph/internal/indexer/entity"
)

type BatchWriter struct {
	graphDB *sql.DB
	table   string
	columns []string
}

func NewBatchWriter(graphDB *sql.DB, table string) *BatchWriter {
	return &BatchWriter{
		graphDB: graphDB,
		table:   table,
	}
}

// Write implements entity.Writer interface
func (w *BatchWriter) Write(ctx context.Context, rows []map[string]any) error {
	if len(rows) == 0 {
		return nil
	}

	if w.columns == nil {
		w.columns = w.extractColumns(rows[0])
	}

	if len(w.columns) == 0 {
		return fmt.Errorf("no columns to insert")
	}

	if err := w.insertBatch(ctx, rows); err != nil {
		return fmt.Errorf("insert batch: %w", err)
	}

	log.WithFields(log.Fields{
		"table": w.table,
		"rows":  len(rows),
	}).Debug("Batch inserted")

	return nil
}

func (w *BatchWriter) extractColumns(row map[string]any) []string {
	columns := make([]string, 0, len(row))
	for col := range row {
		if strings.HasPrefix(col, "_siphon_") {
			continue
		}
		columns = append(columns, col)
	}
	sort.Strings(columns)
	return columns
}

func (w *BatchWriter) insertBatch(ctx context.Context, rows []map[string]any) error {
	placeholders := make([]string, len(w.columns))
	for i := range placeholders {
		placeholders[i] = "?"
	}
	rowPlaceholder := "(" + strings.Join(placeholders, ", ") + ")"

	rowPlaceholders := make([]string, len(rows))
	args := make([]any, 0, len(rows)*len(w.columns))

	for i, row := range rows {
		rowPlaceholders[i] = rowPlaceholder
		for _, col := range w.columns {
			args = append(args, row[col])
		}
	}

	query := fmt.Sprintf(
		"INSERT INTO %s (%s) VALUES %s",
		w.table,
		strings.Join(w.columns, ", "),
		strings.Join(rowPlaceholders, ", "),
	)

	_, err := w.graphDB.ExecContext(ctx, query, args...)
	return err
}

// Ensure BatchWriter implements entity.Writer
var _ entity.Writer = (*BatchWriter)(nil)

type IndexingResult struct {
	Entity      string
	RowsIndexed int64
	RowsFailed  int64
	Errors      []error
}

func (r *IndexingResult) AddError(err error) {
	r.Errors = append(r.Errors, err)
}

func (r *IndexingResult) Success() bool {
	return len(r.Errors) == 0
}
