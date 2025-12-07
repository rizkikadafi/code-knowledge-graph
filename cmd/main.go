package main

import (
	"fmt"
	"os"
	"strings"
)

func printHelp() {
	fmt.Fprintf(os.Stderr, `Usage: %s <command> [options]

Commands:
  indexer       Run the indexer

For command specific help:
  %s <command> -help

`, os.Args[0], os.Args[0])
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
		fmt.Println("Indexer not yet implemented")
	default:
		fmt.Fprintf(os.Stderr, "Unknown command: %s\n\n", command)
		printHelp()
		os.Exit(1)
	}
}
