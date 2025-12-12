package engine

import (
	"fmt"
	"testing"

	"github.com/xeipuuv/gojsonschema"
)

func Parse(schema string, data string) (gojsonschema.Result, error) {
	schemaLoader := gojsonschema.NewStringLoader(schema)
	dataLoader := gojsonschema.NewStringLoader(data)
	result, err := gojsonschema.Validate(schemaLoader, dataLoader)
	if err != nil {
		return gojsonschema.Result{}, err
	}
	if !result.Valid() {
		return *result, fmt.Errorf("invalid JSON schema: %s", result.Errors())
	}
	return *result, nil
}

func TestParse(t *testing.T) {
	schema := `{"type": "object"}`
	data := `{}`

	result, err := Parse(schema, data)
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

	result, err := Parse(schema, data)
	if err == nil {
		t.Fatal("expected error")
	}
	if result.Valid() {
		t.Fatal("expected valid result")
	}
}
