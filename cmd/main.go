package main

import (
	"log/slog"
	"os"
	"strings"
)

func printHelp() {
	usage := `Usage: %s <command> [options]

Commands:
  indexer       Run the indexer

For command specific help:
  %s <command> -help

`
	slog.Error("usage", "message", usage)
}

func main() {
	if len(os.Args) < 2 {
		printHelp()
		os.Exit(1)
	}

	command := os.Args[1]

	// Handle help flags at the top level
	if command == "help" || command == "-help" || command == "--help" || command == "-h" {
		printHelp()
		os.Exit(0)
	}

	// Run the appropriate command
	switch strings.ToLower(command) {
	case "indexer":
		slog.Info("Indexer not yet implemented")
	default:
		slog.Error("Unknown command", "command", command)
		printHelp()
		os.Exit(1)
	}
}
