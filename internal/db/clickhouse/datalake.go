package clickhouse

import (
	"fmt"
	"os"
)

func BuildDataLakeDSN() string {
	if dsn := os.Getenv("CLICKHOUSE_LAKE_DSN"); dsn != "" {
		return dsn
	}

	host := getEnvOrDefault("CLICKHOUSE_LAKE_HOST", "localhost")
	port := getEnvOrDefault("CLICKHOUSE_LAKE_PORT", "9000")
	database := getEnvOrDefault("CLICKHOUSE_LAKE_DATABASE", "default")
	user := getEnvOrDefault("CLICKHOUSE_LAKE_USER", "default")
	password := os.Getenv("CLICKHOUSE_LAKE_PASSWORD")

	if password != "" {
		return fmt.Sprintf("clickhouse://%s:%s@%s:%s/%s", user, password, host, port, database)
	}

	return fmt.Sprintf("clickhouse://%s@%s:%s/%s", user, host, port, database)
}
