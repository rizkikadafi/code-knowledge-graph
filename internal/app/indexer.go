package app

import (
	"context"
	"errors"
	"os"
	"os/signal"
	"syscall"

	"gitlab.com/gitlab-org/labkit/log"
	"gitlab.com/gitlab-org/rust/knowledge-graph/internal/indexer"
	"gitlab.com/gitlab-org/rust/knowledge-graph/internal/nats"
	"gitlab.com/gitlab-org/rust/knowledge-graph/internal/task"
	"gitlab.com/gitlab-org/rust/knowledge-graph/internal/worker"
)

const (
	streamName   = "gkg-indexing-tasks"
	subject      = "gkg.indexing.tasks.>"
	consumerName = "gkg-indexer-consumer"

	numWorkers = 10
)

func RunIndexer() {
	ctx, cancel := signal.NotifyContext(context.Background(), syscall.SIGINT, syscall.SIGTERM)
	defer cancel()

	registry := task.NewRegistry()
	registry.Register(indexer.NewSDLCIndexer())

	pool := worker.NewPool(numWorkers, func(ctx context.Context, t any) error {
		task, ok := t.(task.Task)
		if !ok {
			return errors.New("expected task.Task, got %T")
		}

		return registry.Dispatch(ctx, task)
	})
	pool.Start(ctx)
	defer pool.Stop()

	client, err := nats.NewClient(nats.BuildURL())
	if err != nil {
		log.WithError(err).Error("Failed to create NATS client")
		os.Exit(1)
	}
	defer client.Close()

	consumer := task.NewConsumer(client, pool, consumerName)
	if err := consumer.Subscribe(ctx, streamName, subject); err != nil {
		log.WithError(err).Error("Consumer failed")
		os.Exit(1)
	}
}
