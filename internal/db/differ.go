package db

import (
	"slices"
	"strings"

	"gitlab.com/gitlab-org/rust/knowledge-graph/internal/ontology"
)

// SchemaDiff contains the differences between ontology and database schema
type SchemaDiff struct {
	AddedTables    []TableDiff
	AddedColumns   []ColumnDiff
	DroppedTables  []string
	DroppedColumns []ColumnDiff
}

// TableDiff represents a new table to be created
type TableDiff struct {
	Name       string
	Columns    []ColumnDiff
	OrderBy    []string
	PrimaryKey []string
}

// ColumnDiff represents a column change
type ColumnDiff struct {
	Table      string
	Column     string
	Type       string
	Nullable   bool
	Default    string
	IsAddition bool
}

// HasChanges returns true if there are any schema differences
func (d *SchemaDiff) HasChanges() bool {
	return len(d.AddedTables) > 0 ||
		len(d.AddedColumns) > 0 ||
		len(d.DroppedTables) > 0 ||
		len(d.DroppedColumns) > 0
}

// HasSafeChanges returns true if there are additions (non-breaking changes)
func (d *SchemaDiff) HasSafeChanges() bool {
	return len(d.AddedTables) > 0 || len(d.AddedColumns) > 0
}

// HasBreakingChanges returns true if there are deletions (breaking changes)
func (d *SchemaDiff) HasBreakingChanges() bool {
	return len(d.DroppedTables) > 0 || len(d.DroppedColumns) > 0
}

// Diff compares the ontology against the current database schema
func Diff(ont *ontology.Ontology, dbSchema SchemaSnapshot) *SchemaDiff {
	diff := &SchemaDiff{}
	ontTables := ont.Tables

	// Build a table->columns map from the flat snapshot
	dbTables := make(map[string]map[string]ColumnInfo)
	for _, col := range dbSchema {
		if dbTables[col.Table] == nil {
			dbTables[col.Table] = make(map[string]ColumnInfo)
		}
		dbTables[col.Table][col.Column] = col
	}

	// Check for tables/columns in ontology but not in DB (additions)
	for tableName, table := range ontTables {
		dbTable, tableExists := dbTables[tableName]

		if !tableExists {
			// New table
			tableDiff := TableDiff{
				Name:       tableName,
				OrderBy:    table.OrderBy,
				PrimaryKey: table.GetPrimaryKey(),
			}
			for colName, col := range table.Columns {
				tableDiff.Columns = append(tableDiff.Columns, ColumnDiff{
					Table:      tableName,
					Column:     colName,
					Type:       ontology.ToClickHouseType(col),
					Nullable:   col.Nullable,
					Default:    col.Default,
					IsAddition: true,
				})
			}
			diff.AddedTables = append(diff.AddedTables, tableDiff)
		} else {
			// Table exists, check for new columns
			for colName, col := range table.Columns {
				if _, colExists := dbTable[colName]; !colExists {
					diff.AddedColumns = append(diff.AddedColumns, ColumnDiff{
						Table:      tableName,
						Column:     colName,
						Type:       ontology.ToClickHouseType(col),
						Nullable:   col.Nullable,
						Default:    col.Default,
						IsAddition: true,
					})
				}
			}
		}
	}

	// Check for tables/columns in DB but not in ontology (deletions)
	for tableName, dbTable := range dbTables {
		// Skip internal tables
		if isInternalTable(tableName) {
			continue
		}

		ontTable, tableExists := ontTables[tableName]

		if !tableExists {
			// Table in DB but not in ontology
			diff.DroppedTables = append(diff.DroppedTables, tableName)
		} else {
			// Table exists, check for dropped columns
			for colName := range dbTable {
				if _, colExists := ontTable.Columns[colName]; !colExists {
					diff.DroppedColumns = append(diff.DroppedColumns, ColumnDiff{
						Table:      tableName,
						Column:     colName,
						IsAddition: false,
					})
				}
			}
		}
	}

	return diff
}

// isInternalTable returns true for ClickHouse system tables we should ignore
func isInternalTable(name string) bool {
	internalTables := []string{
		"goose_db_version",
		"table_migrations",
	}
	return slices.Contains(internalTables, name) || strings.HasPrefix(name, ".inner")
}
