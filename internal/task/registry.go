package task

import (
	"context"
	"fmt"
	"log/slog"
)

type Registry struct {
	handlers map[Type]Handler
}

func NewRegistry() *Registry {
	return &Registry{
		handlers: make(map[Type]Handler),
	}
}

func (registry *Registry) Register(handler Handler) {
	registry.handlers[handler.Type()] = handler
	slog.Info("Registered handler", "type", handler.Type())
}

func (registry *Registry) Dispatch(ctx context.Context, task Task) error {
	handler, ok := registry.handlers[task.Type]
	if !ok {
		return fmt.Errorf("no handler registered for task type: %s", task.Type)
	}
	return handler.Handle(ctx, task)
}
