package nats

import (
	"context"
	"errors"
	"fmt"
	"log/slog"
	"time"

	"github.com/nats-io/nats.go"
	"github.com/nats-io/nats.go/jetstream"

	pb "gitlab.com/gitlab-org/analytics-section/siphon/pkg/pb"
)

const (
	TestStreamName = "test_stream"
	TestSubject    = "issues"
)

type MessageHandler func(*pb.LogicalReplicationEvents) error

func (c *Client) Listen(ctx context.Context, handler MessageHandler) error {
	fullSubject := fmt.Sprintf("%s.%s", TestStreamName, TestSubject)
	slog.Info("Subscribing", "stream", TestStreamName, "subject", fullSubject)

	consumer, err := c.WaitForConsumer(ctx, TestStreamName, fullSubject, ConsumerName)
	if err != nil {
		return err
	}

	slog.Info("Waiting for messages (Ctrl+C to quit)")

	for {
		select {
		case <-ctx.Done():
			slog.Info("Shutting down")
			return nil
		default:
		}

		msg, err := consumer.Next(jetstream.FetchMaxWait(5 * time.Second))
		if err != nil {
			if errors.Is(err, context.DeadlineExceeded) || errors.Is(err, jetstream.ErrNoMessages) || errors.Is(err, nats.ErrTimeout) {
				continue
			}
			return fmt.Errorf("fetching message: %w", err)
		}

		events, err := c.DecodeMessage(msg.Data())
		if err != nil {
			slog.Error("Processing message failed", "error", err)
			_ = msg.Nak()
			continue
		}

		if err := handler(events); err != nil {
			slog.Error("Handler failed", "error", err)
			_ = msg.Nak()
			continue
		}
		_ = msg.Ack()
	}
}
