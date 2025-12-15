package app

import (
	"context"
	"database/sql"
	"errors"
	"os"
	"os/signal"
	"syscall"

	_ "github.com/ClickHouse/clickhouse-go/v2"
	"gitlab.com/gitlab-org/labkit/log"
	"gitlab.com/gitlab-org/rust/knowledge-graph/internal/db/clickhouse"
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

	lakeDB, err := sql.Open("clickhouse", clickhouse.BuildDataLakeDSN())
	if err != nil {
		log.WithError(err).Fatal("Failed to connect to Data Lake")
	}
	defer lakeDB.Close()

	graphDB, err := sql.Open("clickhouse", clickhouse.BuildDSN())
	if err != nil {
		log.WithError(err).Fatal("Failed to connect to Graph DB")
	}
	defer graphDB.Close()

	if err := lakeDB.PingContext(ctx); err != nil {
		log.WithError(err).Fatal("Failed to ping Data Lake")
	}
	if err := graphDB.PingContext(ctx); err != nil {
		log.WithError(err).Fatal("Failed to ping Graph DB")
	}

	sdlcIndexer, err := indexer.NewSDLCIndexer(lakeDB, graphDB)
	if err != nil {
		log.WithError(err).Fatal("Failed to create SDLC indexer")
	}

	registry := task.NewRegistry()
	registry.Register(sdlcIndexer)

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
