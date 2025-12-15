package clickhouse

import (
	"fmt"
	"os"
)

func Database() string {
	return getEnvOrDefault("CLICKHOUSE_GRAPH_DATABASE", "default")
}

func BuildDSN() string {
	if dsn := os.Getenv("CLICKHOUSE_GRAPH_DSN"); dsn != "" {
		return dsn
	}

	host := getEnvOrDefault("CLICKHOUSE_GRAPH_HOST", "localhost")
	port := getEnvOrDefault("CLICKHOUSE_GRAPH_PORT", "9000")
	database := getEnvOrDefault("CLICKHOUSE_GRAPH_DATABASE", "default")
	user := getEnvOrDefault("CLICKHOUSE_GRAPH_USER", "default")
	password := os.Getenv("CLICKHOUSE_GRAPH_PASSWORD")

	if password != "" {
		return fmt.Sprintf("clickhouse://%s:%s@%s:%s/%s", user, password, host, port, database)
	}
	return fmt.Sprintf("clickhouse://%s@%s:%s/%s", user, host, port, database)
}

func getEnvOrDefault(key, defaultValue string) string {
	if v := os.Getenv(key); v != "" {
		return v
	}
	return defaultValue
}
