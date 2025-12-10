package main

import (
	"fmt"
	"log/slog"
	"os"
	"strings"

	"gitlab.com/gitlab-org/rust/knowledge-graph/internal/indexer"
	"gitlab.com/gitlab-org/rust/knowledge-graph/internal/query"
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
  indexer       Run the indexer (consumes NATS events)
  query         Run the query engine
  version       Print version information

For command specific help:
  %s <command> -help

`
	_, _ = fmt.Fprintf(os.Stderr, usage, os.Args[0], os.Args[0])
}

func main() {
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
	case "indexer":
		indexer.Run()
	case "query":
		query.Run()
	default:
		slog.Error("Unknown command", "command", command)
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
