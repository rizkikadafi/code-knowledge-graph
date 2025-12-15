package ontology

import (
	"fmt"

	"gopkg.in/yaml.v3"
)

// Ontology represents the full schema definition from ontology.yaml
type Ontology struct {
	Tables map[string]Table `yaml:"tables"`
}

type Table struct {
	OrderBy       []string               `yaml:"order_by"`
	PrimaryKey    []string               `yaml:"primary_key,omitempty"`
	Columns       map[string]Column      `yaml:"columns"`
	Relationships map[string]interface{} `yaml:"relationships,omitempty"`
}

func (t Table) GetPrimaryKey() []string {
	if len(t.PrimaryKey) > 0 {
		return t.PrimaryKey
	}
	return t.OrderBy
}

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

func Parse() (*Ontology, error) {
	var ont Ontology
	if err := yaml.Unmarshal([]byte(OntologyYaml), &ont); err != nil {
		return nil, fmt.Errorf("parse ontology yaml: %w", err)
	}
	return &ont, nil
}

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
