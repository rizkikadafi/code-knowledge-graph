package task

import (
	"context"
	"encoding/json"
	"errors"
	"fmt"
	"time"

	"github.com/nats-io/nats.go"
	"github.com/nats-io/nats.go/jetstream"
	"gitlab.com/gitlab-org/labkit/log"

	inats "gitlab.com/gitlab-org/rust/knowledge-graph/internal/nats"
	"gitlab.com/gitlab-org/rust/knowledge-graph/internal/worker"
)

type Consumer struct {
	client       *inats.Client
	pool         *worker.Pool
	consumerName string
}

func NewConsumer(client *inats.Client, pool *worker.Pool, consumerName string) *Consumer {
	return &Consumer{
		client:       client,
		pool:         pool,
		consumerName: consumerName,
	}
}

func (consumer *Consumer) Subscribe(ctx context.Context, streamName, subject string) error {
	log.WithFields(log.Fields{"stream": streamName, "subject": subject}).Info("Subscribing to tasks")

	jetStreamConsumer, err := consumer.client.WaitForConsumer(ctx, streamName, subject, consumer.consumerName)
	if err != nil {
		return err
	}

	log.Info("Waiting for tasks")

	for {
		select {
		case <-ctx.Done():
			log.WithField("consumer", consumer.consumerName).Info("Shutting down consumer...")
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

		var task Task
		if err := json.Unmarshal(message.Data(), &task); err != nil {
			log.WithError(err).Error("Failed to decode task")
			_ = message.Nak()
			continue
		}

		log.WithFields(log.Fields{"id": task.ID, "type": task.Type}).Info("Received task")
		consumer.pool.Submit(worker.Work{
			Task:      task,
			OnSuccess: func() { _ = message.Ack() },
			OnFailure: func() { _ = message.Nak() },
		})
	}
}
