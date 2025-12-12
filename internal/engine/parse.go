package engine

import (
	"fmt"

	"github.com/xeipuuv/gojsonschema"
)

// Parse validates JSON data against a JSON schema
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
