package engine

import (
	"github.com/xeipuuv/gojsonschema"
	"gitlab.com/gitlab-org/rust/knowledge-graph/internal/engine/parser"
)

func Run(schema string, data string) (*gojsonschema.Result, error) {
	result, err := parser.Parse(schema, data)
	if err != nil {
		return nil, err
	}
	return &result, nil
}
