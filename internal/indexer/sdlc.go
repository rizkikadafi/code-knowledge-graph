package indexer

import (
	"context"
	"log/slog"
)

type SDLCIndexer struct{}

func NewSDLCIndexer() *SDLCIndexer {
	return &SDLCIndexer{}
}

func (i *SDLCIndexer) Type() Type {
	return TypeSDLC
}

func (s *SDLCIndexer) Index(ctx context.Context, task Task) error {
	slog.Info("SDLC indexer received task", "task", task)
	// TODO: implement SDLC indexing logic
	return nil
}
