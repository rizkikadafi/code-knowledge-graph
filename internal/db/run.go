package db

import (
	"context"
	"database/sql"
	"fmt"
	"os"

	_ "github.com/ClickHouse/clickhouse-go/v2"
	log "gitlab.com/gitlab-org/labkit/log"

	"gitlab.com/gitlab-org/rust/knowledge-graph/internal/db/clickhouse"
)

func RunMigrate(args []string) {
	if len(args) == 0 {
		_, _ = fmt.Fprintln(os.Stderr, "migrate requires a subcommand: up, down, or status")
		os.Exit(1)
	}

	subcommand := args[0]

	dsn := clickhouse.BuildDSN()
	conn, err := sql.Open("clickhouse", dsn)
	if err != nil {
		log.WithError(err).Fatal("Failed to connect to ClickHouse")
	}
	defer func() { _ = conn.Close() }()

	ctx := context.Background()

	if err := conn.PingContext(ctx); err != nil {
		log.WithError(err).Fatal("Failed to ping ClickHouse")
	}

	switch subcommand {
	case "up":
		if err := MigrateUp(ctx, conn, clickhouse.Database()); err != nil {
			log.WithError(err).Fatal("Migration up failed")
		}
	case "down":
		if err := MigrateDown(ctx, conn); err != nil {
			log.WithError(err).Fatal("Migration down failed")
		}
	case "status":
		if err := PrintMigrationStatus(ctx, conn); err != nil {
			log.WithError(err).Fatal("Failed to get migration status")
		}
	default:
		log.WithField("subcommand", subcommand).Error("Unknown migrate subcommand")
		os.Exit(1)
	}
}

