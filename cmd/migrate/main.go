package main

import (
	"context"
	"database/sql"
	"fmt"
	"os"

	_ "github.com/ClickHouse/clickhouse-go/v2"
	log "gitlab.com/gitlab-org/labkit/log"

	"gitlab.com/gitlab-org/rust/knowledge-graph/internal/db"
	"gitlab.com/gitlab-org/rust/knowledge-graph/internal/db/clickhouse"
)

func printHelp() {
	usage := `Usage: %s <command>

Commands:
  up        Run all pending migrations
  down      Rollback the last migration
  status    Show migration status

Environment variables:
  CLICKHOUSE_DSN       Full connection string (takes precedence)
  CLICKHOUSE_HOST      Host (default: localhost)
  CLICKHOUSE_PORT      Port (default: 9000)
  CLICKHOUSE_DATABASE  Database (default: default)
  CLICKHOUSE_USER      User (default: default)
  CLICKHOUSE_PASSWORD  Password (optional)

`
	fmt.Fprintf(os.Stderr, usage, os.Args[0])
}

func main() {
	closer, err := log.Initialize(
		log.WithFormatter("json"),
		log.WithLogLevel("info"),
		log.WithOutputName("stderr"),
	)
	if err != nil {
		fmt.Fprintf(os.Stderr, "Failed to initialize logger: %v\n", err)
		os.Exit(1)
	}
	defer func() { _ = closer.Close() }()

	if len(os.Args) < 2 {
		printHelp()
		os.Exit(1)
	}

	command := os.Args[1]

	if command == "help" || command == "-help" || command == "--help" || command == "-h" {
		printHelp()
		os.Exit(0)
	}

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

	switch command {
	case "up":
		if err := db.MigrateUp(ctx, conn, clickhouse.Database()); err != nil {
			log.WithError(err).Fatal("Migration up failed")
		}

	case "down":
		if err := db.MigrateDown(ctx, conn); err != nil {
			log.WithError(err).Fatal("Migration down failed")
		}

	case "status":
		if err := db.PrintMigrationStatus(ctx, conn); err != nil {
			log.WithError(err).Fatal("Failed to get migration status")
		}

	default:
		log.WithField("command", command).Error("Unknown command")
		printHelp()
		os.Exit(1)
	}
}
