package ontology

import (
	"fmt"

	"gopkg.in/yaml.v3"
)

// Ontology represents the full schema definition from ontology.yaml
type Ontology struct {
	Tables map[string]Table `yaml:"tables"`
}

// Table represents a table definition in the ontology
type Table struct {
	Columns       map[string]Column      `yaml:"columns"`
	Relationships map[string]interface{} `yaml:"relationships,omitempty"`
}

// Column represents a column definition
type Column struct {
	Type     string `yaml:"type"`
	Nullable bool   `yaml:"nullable,omitempty"`
	Default  string `yaml:"default,omitempty"`
}

// ClickHouseTypes maps ontology types to ClickHouse types
var ClickHouseTypes = map[string]string{
	"Int64":     "Int64",
	"Int8":      "Int8",
	"String":    "String",
	"Bool":      "Bool",
	"Timestamp": "DateTime64(6)",
	"Date":      "Date",
	"Enum":      "String", // Enums stored as strings for flexibility
}

// Parse parses the embedded ontology.yaml and returns the Ontology struct
func Parse() (*Ontology, error) {
	var ont Ontology
	if err := yaml.Unmarshal([]byte(OntologyYaml), &ont); err != nil {
		return nil, fmt.Errorf("parse ontology yaml: %w", err)
	}
	return &ont, nil
}

// AllTables returns all tables from the ontology
func (o *Ontology) AllTables() map[string]Table {
	return o.Tables
}

// ToClickHouseType converts an ontology column to its ClickHouse type
func ToClickHouseType(col Column) string {
	baseType := ClickHouseTypes[col.Type]
	if baseType == "" {
		baseType = col.Type
	}
	if col.Nullable {
		return "Nullable(" + baseType + ")"
	}
	return baseType
}
