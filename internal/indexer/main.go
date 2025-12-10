package indexer

import (
	"context"
	"log/slog"
	"os"
	"os/signal"
	"syscall"

	_ "github.com/ClickHouse/clickhouse-go/v2"

	"gitlab.com/gitlab-org/rust/knowledge-graph/internal/nats"
)

func Run() {
	ctx, cancel := signal.NotifyContext(context.Background(), syscall.SIGINT, syscall.SIGTERM)
	defer cancel()

	client, err := nats.NewClient(nats.BuildURL())
	if err != nil {
		slog.Error("Failed to create NATS client", "error", err)
		os.Exit(1)
	}
	defer client.Close()

	if err := client.Listen(ctx, nats.LogEvents); err != nil {
		slog.Error("Listener failed", "error", err)
		os.Exit(1)
	}
}
