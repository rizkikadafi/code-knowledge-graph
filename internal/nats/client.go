package nats

import (
	"context"
	"errors"
	"fmt"
	"os"
	"time"

	"github.com/nats-io/nats.go"
	"github.com/nats-io/nats.go/jetstream"
	"gitlab.com/gitlab-org/labkit/log"
)

type Client struct {
	connection *nats.Conn
	jetStream  jetstream.JetStream
}

func NewClient(url string) (*Client, error) {
	connection, err := nats.Connect(url,
		nats.RetryOnFailedConnect(true),
		nats.MaxReconnects(-1),
		nats.ReconnectWait(2*time.Second),
		nats.ReconnectJitter(500*time.Millisecond, 2*time.Second),
	)
	if err != nil {
		return nil, fmt.Errorf("connecting to NATS: %w", err)
	}

	jetStream, err := jetstream.New(connection)
	if err != nil {
		connection.Close()
		return nil, fmt.Errorf("creating JetStream context: %w", err)
	}

	return &Client{connection: connection, jetStream: jetStream}, nil
}

func (client *Client) Close() {
	if client.connection != nil {
		client.connection.Close()
	}
}

func (client *Client) Publish(ctx context.Context, subject string, data []byte) error {
	_, err := client.jetStream.Publish(ctx, subject, data)
	return err
}

func (client *Client) WaitForConsumer(ctx context.Context, streamName, subject, consumerName string) (jetstream.Consumer, error) {
	config := jetstream.ConsumerConfig{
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

		consumer, err := client.jetStream.CreateOrUpdateConsumer(ctx, streamName, config)
		if err == nil {
			return consumer, nil
		}

		if errors.Is(err, jetstream.ErrStreamNotFound) {
			log.WithField("stream", streamName).Info("Stream not found, waiting...")
			time.Sleep(5 * time.Second)
			continue
		}
		return nil, fmt.Errorf("creating consumer: %w", err)
	}
}

func BuildURL() string {
	if url := os.Getenv("NATS_URL"); url != "" {
		return url
	}
	host := getEnvOrDefault("NATS_HOST", "localhost")
	port := getEnvOrDefault("NATS_PORT", "4222")
	return fmt.Sprintf("nats://%s:%s", host, port)
}

func getEnvOrDefault(key, defaultValue string) string {
	if value := os.Getenv(key); value != "" {
		return value
	}
	return defaultValue
}
