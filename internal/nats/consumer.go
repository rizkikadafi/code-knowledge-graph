package nats

import (
	"context"
	"encoding/json"
	"errors"
	"fmt"
	"log/slog"
	"time"

	"github.com/nats-io/nats.go"
	"github.com/nats-io/nats.go/jetstream"

	"gitlab.com/gitlab-org/rust/knowledge-graph/internal/indexer"
	"gitlab.com/gitlab-org/rust/knowledge-graph/internal/worker"
)

const (
	consumerName = "gkg-indexer-consumer"
)

type Consumer struct {
	client       *Client
	pool         *worker.Pool
	consumerName string
}

func NewConsumer(client *Client, pool *worker.Pool) *Consumer {
	return &Consumer{
		client:       client,
		pool:         pool,
		consumerName: consumerName,
	}
}

func (consumer *Consumer) Subscribe(ctx context.Context, streamName, subject string) error {
	slog.Info("Subscribing to tasks", "stream", streamName, "subject", subject)

	jetStreamConsumer, err := consumer.client.WaitForConsumer(ctx, streamName, subject, consumer.consumerName)
	if err != nil {
		return err
	}

	slog.Info("Waiting for tasks")

	for {
		select {
		case <-ctx.Done():
			slog.Info("Shutting down consumer...", "consumer", consumer.consumerName)
			return nil
		default:
		}

		message, err := jetStreamConsumer.Next(jetstream.FetchMaxWait(5 * time.Second))
		if err != nil {
			if errors.Is(err, context.DeadlineExceeded) || errors.Is(err, jetstream.ErrNoMessages) || errors.Is(err, nats.ErrTimeout) {
				continue
			}
			return fmt.Errorf("fetching task: %w", err)
		}

		var task indexer.Task
		if err := json.Unmarshal(message.Data(), &task); err != nil {
			slog.Error("Failed to decode task", "error", err)
			_ = message.Nak()
			continue
		}

		slog.Info("Received task", "id", task.ID, "type", task.Type)
		consumer.pool.Submit(worker.Work{
			Task:      task,
			OnSuccess: func() { _ = message.Ack() },
			OnFailure: func() { _ = message.Nak() },
		})
	}
}
