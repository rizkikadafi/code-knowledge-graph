package indexer

import (
	"context"
	"log/slog"

	"gitlab.com/gitlab-org/rust/knowledge-graph/internal/task"
)

const TypeSDLC task.Type = "sdlc"

type SDLCIndexer struct{}

func NewSDLCIndexer() *SDLCIndexer {
	return &SDLCIndexer{}
}

func (handler *SDLCIndexer) Type() task.Type {
	return TypeSDLC
}

func (handler *SDLCIndexer) Handle(ctx context.Context, t task.Task) error {
	slog.Info("SDLC indexer received task", "task", t)
	// TODO: implement SDLC indexing logic
	return nil
}
