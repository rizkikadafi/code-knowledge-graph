package main

import (
	"fmt"
	"os"
	"strings"

	_ "github.com/ClickHouse/clickhouse-go/v2"
	log "gitlab.com/gitlab-org/labkit/log"

	"gitlab.com/gitlab-org/rust/knowledge-graph/internal/app"
	"gitlab.com/gitlab-org/rust/knowledge-graph/internal/db"
	"gitlab.com/gitlab-org/rust/knowledge-graph/internal/webserver"
)

var (
	// Overridden at build time via -ldflags
	Version   = "dev"
	BuildTime = ""
	GitTag    = ""
)

func printHelp() {
	usage := `Usage: %s <command> [options]

Commands:
  migrate <up|down|status|generate>  Run database migrations
                                     generate [-n]: generate migrations from ontology.yaml diff
                                                    -n for dry-run
  indexer                   Run the indexer (consumes NATS events)
  webserver                 Run the web server
  version                   Print version information

Environment variables for Knowledge Graph ClickHouse (for migrate/webserver):
  CLICKHOUSE_GRAPH_DSN       Full connection string (takes precedence)
  CLICKHOUSE_GRAPH_HOST      Host (default: localhost)
  CLICKHOUSE_GRAPH_PORT      Port (default: 9000)
  CLICKHOUSE_GRAPH_DATABASE  Database (default: default)
  CLICKHOUSE_GRAPH_USER      User (default: default)
  CLICKHOUSE_GRAPH_PASSWORD  Password (optional)

Environment variables for Data Lake ClickHouse (for webserver):
  CLICKHOUSE_LAKE_DSN       Full connection string (takes precedence)
  CLICKHOUSE_LAKE_HOST      Host (default: localhost)
  CLICKHOUSE_LAKE_PORT      Port (default: 9000)
  CLICKHOUSE_LAKE_DATABASE  Database (default: default)
  CLICKHOUSE_LAKE_USER      User (default: default)
  CLICKHOUSE_LAKE_PASSWORD  Password (optional)

Environment variables for NATS (for webserver):
  NATS_URL             Full NATS URL (takes precedence)
  NATS_HOST            Host (default: localhost)
  NATS_PORT            Port (default: 4222)

Environment variables (for webserver):
  HTTP_PORT            HTTP server port (default: 8080)

`
	_, _ = fmt.Fprintf(os.Stderr, usage, os.Args[0])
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

	if command == "version" {
		printVersion()
		os.Exit(0)
	}

	switch strings.ToLower(command) {
	case "migrate":
		db.RunMigrate(os.Args[2:])
	case "indexer":
		app.RunIndexer()
	case "webserver":
		webserver.Run()
	default:
		log.WithField("command", command).Error("Unknown command")
		printHelp()
		os.Exit(1)
	}
}

func printVersion() {
	version := Version
	if GitTag != "" && GitTag != Version {
		version = fmt.Sprintf("%s (%s)", Version, GitTag)
	}

	if BuildTime != "" {
		_, _ = fmt.Fprintf(os.Stdout, "%s %s (built at: %s)\n", os.Args[0], version, BuildTime)
	} else {
		_, _ = fmt.Fprintf(os.Stdout, "%s %s\n", os.Args[0], version)
	}
}
