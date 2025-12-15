package db

import (
	"context"
	"database/sql"
	"fmt"
	"os"
	"slices"

	_ "github.com/ClickHouse/clickhouse-go/v2"
	"github.com/pressly/goose/v3"
	log "gitlab.com/gitlab-org/labkit/log"

	"gitlab.com/gitlab-org/rust/knowledge-graph/internal/db/clickhouse"
	"gitlab.com/gitlab-org/rust/knowledge-graph/internal/ontology"
	"gitlab.com/gitlab-org/rust/knowledge-graph/migrations"
)

func RunMigrate(args []string) {
	if len(args) == 0 {
		_, _ = fmt.Fprintln(os.Stderr, "migrate requires a subcommand: up, down, status, or generate")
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
	case "generate":
		dryRun := slices.Contains(args[1:], "-n")
		if err := generateMigrations(ctx, conn, clickhouse.Database(), dryRun); err != nil {
			log.WithError(err).Fatal("Migration generation failed")
		}
	default:
		log.WithField("subcommand", subcommand).Error("Unknown migrate subcommand")
		os.Exit(1)
	}
}

func generateMigrations(ctx context.Context, conn *sql.DB, database string, dryRun bool) error {
	provider, err := goose.NewProvider(goose.DialectClickHouse, conn, migrations.SQLFiles)
	if err != nil {
		return fmt.Errorf("create goose provider: %w", err)
	}

	hasPending, err := provider.HasPending(ctx)
	if err != nil {
		return fmt.Errorf("check pending migrations: %w", err)
	}

	if hasPending {
		return fmt.Errorf("pending migrations exist - run 'migrate up' first before generating new migrations")
	}

	log.Info("All migrations are up to date, proceeding with generation")

	ont, err := ontology.Parse()
	if err != nil {
		return fmt.Errorf("parse ontology: %w", err)
	}

	dbSchema, err := GetSchemaSnapshot(ctx, conn, database)
	if err != nil {
		return fmt.Errorf("get db schema: %w", err)
	}

	diff := Diff(ont, dbSchema)

	if !diff.HasChanges() {
		log.Info("No schema changes detected - ontology and database are in sync")
		return nil
	}

	log.WithFields(log.Fields{
		"added_tables":    len(diff.AddedTables),
		"added_columns":   len(diff.AddedColumns),
		"dropped_tables":  len(diff.DroppedTables),
		"dropped_columns": len(diff.DroppedColumns),
	}).Info("Schema differences detected")

	result, err := GenerateMigrations(diff, dryRun)
	if err != nil {
		return fmt.Errorf("generate migrations: %w", err)
	}

	if dryRun {
		_, _ = fmt.Fprintln(os.Stdout, "\n=== DRY RUN - No files written ===")

		if result.SafeSQL != "" {
			_, _ = fmt.Fprintln(os.Stdout, "--- Safe Migration (additions) ---")
			_, _ = fmt.Fprintln(os.Stdout, result.SafeSQL)
		}

		if result.DeferredSQL != "" {
			_, _ = fmt.Fprintln(os.Stdout, "--- Deferred Migration (breaking changes) ---")
			_, _ = fmt.Fprintln(os.Stdout, result.DeferredSQL)
		}
	} else {
		if result.SafeMigrationPath != "" {
			log.WithField("path", result.SafeMigrationPath).Info("Created safe migration")
		}
		if result.DeferredMigrationPath != "" {
			log.WithField("path", result.DeferredMigrationPath).Info("Created deferred migration (requires manual review)")
		}
	}

	return nil
}
