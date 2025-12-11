package task

import (
	"context"
	"encoding/json"
)

type Type string

type Task struct {
	ID      string          `json:"id"`
	Type    Type            `json:"type"`
	Payload json.RawMessage `json:"payload"`
}

type Handler interface {
	Type() Type
	Handle(ctx context.Context, task Task) error
}
