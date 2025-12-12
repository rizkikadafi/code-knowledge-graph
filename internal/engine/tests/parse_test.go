package engine_test

import (
	"testing"

	"gitlab.com/gitlab-org/rust/knowledge-graph/internal/engine"
)

func TestParse(t *testing.T) {
	schema := `{"type": "object"}`
	data := `{}`

	result, err := engine.Parse(schema, data)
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

	result, err := engine.Parse(schema, data)
	if err == nil {
		t.Fatal("expected error")
	}
	if result.Valid() {
		t.Error("expected invalid result")
	}
}
