package engine

import (
	"gitlab.com/gitlab-org/rust/knowledge-graph/internal/engine/parser"
)

// ParseAndBuildAST validates JSON against the schema and builds an AST
func ParseAndBuildAST(schema string, data string) (*QueryAST, error) {
	// First validate the JSON against the schema
	_, err := parser.Parse(schema, data)
	if err != nil {
		return nil, err
	}

	// Build the AST from the validated JSON
	return BuildAST(data)
}
