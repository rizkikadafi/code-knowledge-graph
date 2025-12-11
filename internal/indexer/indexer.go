package indexer

import (
	"context"
	"encoding/json"
)

type Type string

const (
	TypeSDLC Type = "sdlc"
)

type Task struct {
	ID      string          `json:"id"`
	Type    Type            `json:"type"`
	Payload json.RawMessage `json:"payload"`
}

type Indexer interface {
	Type() Type
	Index(ctx context.Context, task Task) error
}
