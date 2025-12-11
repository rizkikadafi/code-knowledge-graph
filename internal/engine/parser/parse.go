package parser

import (
	"fmt"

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

// TODO: we need to decide how to actually generate the AST from the JSON schema
// should probably just recurse on the schema and emit the tree...
// TODO: need to define what the nodes in the tree should be based on the JSON schema
