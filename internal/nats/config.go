package nats

import (
	"fmt"
	"os"
)

const (
	ConsumerName = "knowledge-graph-indexer"
)

func BuildURL() string {
	if url := os.Getenv("NATS_URL"); url != "" {
		return url
	}
	host := getEnvOrDefault("NATS_HOST", "localhost")
	port := getEnvOrDefault("NATS_PORT", "4222")
	return fmt.Sprintf("nats://%s:%s", host, port)
}

func getEnvOrDefault(key, defaultValue string) string {
	if v := os.Getenv(key); v != "" {
		return v
	}
	return defaultValue
}
