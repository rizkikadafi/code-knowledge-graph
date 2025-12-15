package db

import (
	"fmt"
	"os"
	"path/filepath"
	"sort"
	"strings"
)

// MigrationResult contains the generated migration information
type MigrationResult struct {
	SafeMigrationPath     string
	DeferredMigrationPath string
	SafeSQL               string
	DeferredSQL           string
}

// GenerateMigrations generates migration files from a schema diff
func GenerateMigrations(diff *SchemaDiff, dryRun bool) (*MigrationResult, error) {
	result := &MigrationResult{}

	// Get next version number
	nextVersion, err := getNextMigrationVersion()
	if err != nil {
		return nil, fmt.Errorf("get next version: %w", err)
	}

	// Generate safe migrations (additions)
	if diff.HasSafeChanges() {
		sql := generateSafeSQL(diff)
		result.SafeSQL = sql

		if !dryRun {
			filename := fmt.Sprintf("%05d_ontology_sync.sql", nextVersion)
			path := filepath.Join("migrations", filename)
			if err := writeMigrationFile(path, sql); err != nil {
				return nil, fmt.Errorf("write safe migration: %w", err)
			}
			result.SafeMigrationPath = path
			nextVersion++
		}
	}

	// Generate deferred migrations (breaking changes)
	if diff.HasBreakingChanges() {
		sql := generateDeferredSQL(diff)
		result.DeferredSQL = sql

		if !dryRun {
			filename := fmt.Sprintf("%05d_ontology_drop.sql.pending", nextVersion)
			path := filepath.Join("migrations", "deferred", filename)
			if err := writeMigrationFile(path, sql); err != nil {
				return nil, fmt.Errorf("write deferred migration: %w", err)
			}
			result.DeferredMigrationPath = path
		}
	}

	return result, nil
}

func getNextMigrationVersion() (int64, error) {
	entries, err := os.ReadDir("migrations")
	if err != nil {
		return 1, nil // No migrations dir means start at 1
	}

	var maxVersion int64
	for _, entry := range entries {
		if entry.IsDir() {
			continue
		}
		name := entry.Name()
		if !strings.HasSuffix(name, ".sql") {
			continue
		}
		var version int64
		if _, err := fmt.Sscanf(name, "%d_", &version); err == nil {
			if version > maxVersion {
				maxVersion = version
			}
		}
	}

	return maxVersion + 1, nil
}

func generateSafeSQL(diff *SchemaDiff) string {
	var sb strings.Builder

	sb.WriteString("-- +goose Up\n")
	sb.WriteString("-- Auto-generated from ontology.yaml\n\n")

	// Create new tables
	for _, table := range diff.AddedTables {
		sb.WriteString(generateCreateTable(table))
		sb.WriteString("\n")
	}

	// Add new columns to existing tables
	columnsByTable := groupColumnsByTable(diff.AddedColumns)
	for tableName, columns := range columnsByTable {
		for _, col := range columns {
			sb.WriteString(generateAddColumn(tableName, col))
		}
	}

	sb.WriteString("\n-- +goose Down\n")

	// Drop added columns (reverse order)
	for tableName, columns := range columnsByTable {
		for _, col := range columns {
			sb.WriteString(fmt.Sprintf("ALTER TABLE %s DROP COLUMN IF EXISTS %s;\n", tableName, col.Column))
		}
	}

	// Drop added tables (reverse order)
	for i := len(diff.AddedTables) - 1; i >= 0; i-- {
		sb.WriteString(fmt.Sprintf("DROP TABLE IF EXISTS %s;\n", diff.AddedTables[i].Name))
	}

	return sb.String()
}

func generateDeferredSQL(diff *SchemaDiff) string {
	var sb strings.Builder

	sb.WriteString("-- +goose Up\n")
	sb.WriteString("-- BREAKING CHANGES - Review carefully before applying!\n")
	sb.WriteString("-- Rename this file from .sql.pending to .sql when ready to apply\n\n")

	// Drop columns
	for _, col := range diff.DroppedColumns {
		sb.WriteString(fmt.Sprintf("ALTER TABLE %s DROP COLUMN IF EXISTS %s;\n", col.Table, col.Column))
	}

	// Drop tables
	for _, table := range diff.DroppedTables {
		sb.WriteString(fmt.Sprintf("DROP TABLE IF EXISTS %s;\n", table))
	}

	sb.WriteString("\n-- +goose Down\n")
	sb.WriteString("-- WARNING: Data cannot be automatically recovered\n")
	sb.WriteString("-- You may need to restore from backup\n")

	return sb.String()
}

func generateCreateTable(table TableDiff) string {
	var sb strings.Builder

	sb.WriteString(fmt.Sprintf("CREATE TABLE IF NOT EXISTS %s (\n", table.Name))

	// Sort columns for consistent output
	columns := make([]ColumnDiff, len(table.Columns))
	copy(columns, table.Columns)
	sort.Slice(columns, func(i, j int) bool {
		// Put 'id' first, then alphabetical
		if columns[i].Column == "id" {
			return true
		}
		if columns[j].Column == "id" {
			return false
		}
		return columns[i].Column < columns[j].Column
	})

	for i, col := range columns {
		colDef := fmt.Sprintf("    %s %s", col.Column, col.Type)
		if col.Default != "" {
			colDef += fmt.Sprintf(" DEFAULT %s", formatDefault(col.Default, col.Type))
		}
		if i < len(columns)-1 {
			colDef += ","
		}
		sb.WriteString(colDef + "\n")
	}

	sb.WriteString(") ENGINE = ReplacingMergeTree()\n")

	orderBy := formatKeyColumns(table.OrderBy)
	sb.WriteString(fmt.Sprintf("ORDER BY %s\n", orderBy))

	primaryKey := formatKeyColumns(table.PrimaryKey)
	sb.WriteString(fmt.Sprintf("PRIMARY KEY %s;\n", primaryKey))

	return sb.String()
}

func formatKeyColumns(cols []string) string {
	if len(cols) == 0 {
		return "tuple()"
	}
	if len(cols) == 1 {
		return cols[0]
	}
	return "(" + strings.Join(cols, ", ") + ")"
}

func generateAddColumn(tableName string, col ColumnDiff) string {
	colDef := fmt.Sprintf("ALTER TABLE %s ADD COLUMN IF NOT EXISTS %s %s", tableName, col.Column, col.Type)
	if col.Default != "" {
		colDef += fmt.Sprintf(" DEFAULT %s", formatDefault(col.Default, col.Type))
	}
	return colDef + ";\n"
}

func formatDefault(defaultVal, colType string) string {
	if defaultVal == "now()" {
		return "now64(6)"
	}
	// Check if it's a string type that needs quoting
	if strings.HasPrefix(colType, "String") || strings.HasPrefix(colType, "Nullable(String") {
		if !strings.HasPrefix(defaultVal, "'") {
			return fmt.Sprintf("'%s'", defaultVal)
		}
	}
	return defaultVal
}

func groupColumnsByTable(columns []ColumnDiff) map[string][]ColumnDiff {
	result := make(map[string][]ColumnDiff)
	for _, col := range columns {
		result[col.Table] = append(result[col.Table], col)
	}
	return result
}

func writeMigrationFile(path, content string) error {
	dir := filepath.Dir(path)
	if err := os.MkdirAll(dir, 0755); err != nil {
		return fmt.Errorf("create directory: %w", err)
	}
	return os.WriteFile(path, []byte(content), 0644)
}
