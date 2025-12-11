package nats

import (
	"fmt"
	"time"

	"github.com/klauspost/compress/zstd"
	"github.com/nats-io/nats.go"
	"github.com/nats-io/nats.go/jetstream"
	"google.golang.org/protobuf/proto"

	pb "gitlab.com/gitlab-org/analytics-section/siphon/pkg/pb"
)

type Client struct {
	conn    *nats.Conn
	js      jetstream.JetStream
	decoder *zstd.Decoder
}

func NewClient(url string) (*Client, error) {
	nc, err := nats.Connect(url,
		nats.RetryOnFailedConnect(true),
		nats.MaxReconnects(-1),
		nats.ReconnectWait(2*time.Second),
		nats.ReconnectJitter(500*time.Millisecond, 2*time.Second),
	)
	if err != nil {
		return nil, fmt.Errorf("connecting to NATS: %w", err)
	}

	js, err := jetstream.New(nc)
	if err != nil {
		nc.Close()
		return nil, fmt.Errorf("creating JetStream context: %w", err)
	}

	decoder, err := zstd.NewReader(nil)
	if err != nil {
		nc.Close()
		return nil, fmt.Errorf("creating zstd decoder: %w", err)
	}

	return &Client{
		conn:    nc,
		js:      js,
		decoder: decoder,
	}, nil
}

func (c *Client) Close() {
	if c.conn != nil {
		defer c.conn.Close()
	}
	if c.decoder != nil {
		c.decoder.Close()
	}
}

func (c *Client) DecodeMessage(data []byte) (*pb.LogicalReplicationEvents, error) {
	decompressed, err := c.decoder.DecodeAll(data, nil)
	if err != nil {
		return nil, fmt.Errorf("decompressing: %w", err)
	}

	events := &pb.LogicalReplicationEvents{}
	if err := proto.Unmarshal(decompressed, events); err != nil {
		return nil, fmt.Errorf("unmarshaling protobuf: %w", err)
	}

	return events, nil
}
