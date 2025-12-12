package task

import (
	"context"
	"fmt"

	"gitlab.com/gitlab-org/labkit/log"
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
	log.WithField("type", handler.Type()).Info("Registered handler")
}

func (registry *Registry) Dispatch(ctx context.Context, task Task) error {
	handler, ok := registry.handlers[task.Type]
	if !ok {
		return fmt.Errorf("no handler registered for task type: %s", task.Type)
	}
	return handler.Handle(ctx, task)
}
