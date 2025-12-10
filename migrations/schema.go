package migrations

import (
	"context"
	"database/sql"
	"fmt"
	"time"

	log "gitlab.com/gitlab-org/labkit/log"
)

type ColumnInfo struct {
	Table  string
	Column string
	Type   string
}

type SchemaSnapshot map[string]ColumnInfo

func getSchemaSnapshot(ctx context.Context, db *sql.DB, database string) (SchemaSnapshot, error) {
	rows, err := db.QueryContext(ctx, `
		SELECT table, name, type
		FROM system.columns
		WHERE database = ?
	`, database)
	if err != nil {
		return nil, fmt.Errorf("query schema: %w", err)
	}
	defer func() { _ = rows.Close() }()

	snapshot := make(SchemaSnapshot)
	for rows.Next() {
		var c ColumnInfo
		if err := rows.Scan(&c.Table, &c.Column, &c.Type); err != nil {
			return nil, fmt.Errorf("scan column: %w", err)
		}
		snapshot[c.Table+"."+c.Column] = c
	}

	if err := rows.Err(); err != nil {
		return nil, fmt.Errorf("iterate rows: %w", err)
	}

	return snapshot, nil
}

func (s SchemaSnapshot) Diff(after SchemaSnapshot) []ColumnInfo {
	var added []ColumnInfo
	for key, col := range after {
		if _, exists := s[key]; !exists {
			added = append(added, col)
		}
	}
	return added
}

func uniqueTables(columns []ColumnInfo) []string {
	seen := make(map[string]bool)
	var tables []string
	for _, c := range columns {
		if !seen[c.Table] {
			seen[c.Table] = true
			tables = append(tables, c.Table)
		}
	}
	return tables
}

func registerTableMigrations(ctx context.Context, db *sql.DB, version int64, columns []ColumnInfo) error {
	tables := uniqueTables(columns)

	for _, table := range tables {
		_, err := db.ExecContext(ctx, `
			INSERT INTO table_migrations (version, table_name, created_at)
			VALUES (?, ?, ?)
		`, version, table, time.Now())
		if err != nil {
			return fmt.Errorf("register table migration for %s: %w", table, err)
		}
		log.WithFields(log.Fields{
			"version": version,
			"table":   table,
		}).Info("Registered table migration")
	}

	return nil
}
