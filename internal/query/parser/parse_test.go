package frontend

import (
	"testing"

	"gitlab.com/gitlab-org/rust/knowledge-graph/internal/engine/parser"
)

func TestParse(t *testing.T) {
	schema := `{"type": "object"}`
	data := `{}`

	result, err := parser.Parse(schema, data)
	if err != nil {
		t.Fatal(err)
	}
	if !result.Valid() {
		t.Error("expected valid result")
	}
}

func TestParseInvalid(t *testing.T) {
	schema := `{"type": "object"}`
	data := `"not an object"`

	result, err := parser.Parse(schema, data)
	if err == nil {
		t.Fatal("expected error")
	}
	if result.Valid() {
		t.Fatal("expected valid result")
	}
}
