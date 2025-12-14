package engine_test

import (
	"testing"

	"gitlab.com/gitlab-org/rust/knowledge-graph/internal/engine"
)

func TestParse(t *testing.T) {
	schema := `{"type": "object"}`
	data := `{}`

	err := engine.ValidateSchema(schema, data)
	if err == nil {
		t.Fatal(err)
	}
}

func TestParseInvalid(t *testing.T) {
	schema := `{"type": "object"}`
	data := `"not an object"`

	err := engine.ValidateSchema(schema, data)
	if err == nil {
		t.Fatal("expected error")
	}
}
