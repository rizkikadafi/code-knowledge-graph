package nats

import (
	"context"
	"errors"
	"fmt"
	"log/slog"
	"time"

	"github.com/nats-io/nats.go/jetstream"
)

func (c *Client) WaitForConsumer(ctx context.Context, streamName, subject, consumerName string) (jetstream.Consumer, error) {
	cfg := jetstream.ConsumerConfig{
		Durable:        consumerName,
		Name:           consumerName,
		FilterSubjects: []string{subject},
		DeliverPolicy:  jetstream.DeliverAllPolicy,
		AckPolicy:      jetstream.AckExplicitPolicy,
		MaxAckPending:  1,
	}

	for {
		select {
		case <-ctx.Done():
			return nil, ctx.Err()
		default:
		}

		consumer, err := c.js.CreateOrUpdateConsumer(ctx, streamName, cfg)
		if err == nil {
			return consumer, nil
		}

		if errors.Is(err, jetstream.ErrStreamNotFound) {
			slog.Info("Stream not found, waiting...", "stream", streamName)
			time.Sleep(5 * time.Second)
			continue
		}
		return nil, fmt.Errorf("creating consumer: %w", err)
	}
}
