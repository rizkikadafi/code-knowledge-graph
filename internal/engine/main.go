package engine

import (
	"gitlab.com/gitlab-org/rust/knowledge-graph/internal/engine/parser"
)

// Compile validates JSON input against the schema and compiles it to an AST
func Compile(schema, jsonInput string) (Node, error) {
	// Validate against schema
	if _, err := parser.Parse(schema, jsonInput); err != nil {
		return nil, err
	}

	// Parse into Input struct
	input, err := ParseInput(jsonInput)
	if err != nil {
		return nil, err
	}

	// Lower to AST
	return Lower(input)
}
