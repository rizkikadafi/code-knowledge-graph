package indexer

import (
	"context"

	"gitlab.com/gitlab-org/labkit/log"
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
	log.WithField("task", t).Info("SDLC indexer received task")
	// TODO: implement SDLC indexing logic
	return nil
}
