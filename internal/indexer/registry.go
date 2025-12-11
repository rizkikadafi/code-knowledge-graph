package indexer

import (
	"context"
	"fmt"
	"log/slog"
)

type Registry struct {
	indexers map[Type]Indexer
}

func NewRegistry() *Registry {
	return &Registry{
		indexers: make(map[Type]Indexer),
	}
}

func (r *Registry) Register(indexer Indexer) {
	r.indexers[indexer.Type()] = indexer
	slog.Info("Registered indexer", "type", indexer.Type())
}

func (r *Registry) Dispatch(ctx context.Context, task Task) error {
	indexer, ok := r.indexers[task.Type]
	if !ok {
		return fmt.Errorf("no indexer registered for task type: %s", task.Type)
	}
	return indexer.Index(ctx, task)
}
