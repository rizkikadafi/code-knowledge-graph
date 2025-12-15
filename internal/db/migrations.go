package db

import (
	"context"
	"database/sql"
	"errors"
	"fmt"
	"os"

	"github.com/pressly/goose/v3"
	log "gitlab.com/gitlab-org/labkit/log"

	"gitlab.com/gitlab-org/rust/knowledge-graph/migrations"
)

func MigrateUp(ctx context.Context, db *sql.DB, database string) error {
	log.WithField("database", database).Info("Starting migrations")

	provider, err := goose.NewProvider(goose.DialectClickHouse, db, migrations.SQLFiles)
	if err != nil {
		return fmt.Errorf("create provider: %w", err)
	}

	hasPending, err := provider.HasPending(ctx)
	if err != nil {
		return fmt.Errorf("check pending migrations: %w", err)
	}

	if !hasPending {
		log.Info("No pending migrations")
		return nil
	}

	for {
		before, err := GetSchemaSnapshot(ctx, db, database)
		if err != nil {
			return fmt.Errorf("snapshot before migration: %w", err)
		}

		result, err := provider.UpByOne(ctx)
		if errors.Is(err, goose.ErrNoNextVersion) {
			log.Info("All migrations applied")
			break
		}

		if err != nil {
			return fmt.Errorf("migration failed: %w", err)
		}
		if result == nil {
			break
		}

		log.WithFields(log.Fields{
			"version":  result.Source.Version,
			"duration": result.Duration,
		}).Info("Applied migration")

		after, err := GetSchemaSnapshot(ctx, db, database)
		if err != nil {
			return fmt.Errorf("snapshot after migration %d: %w", result.Source.Version, err)
		}

		added := before.Diff(after)
		if len(added) == 0 {
			continue
		}

		log.WithFields(log.Fields{
			"version":     result.Source.Version,
			"new_columns": len(added),
		}).Info("Detected schema changes")

		if err := registerTableMigrations(ctx, db, result.Source.Version, added); err != nil {
			return err
		}
	}

	return nil
}

func MigrateDown(ctx context.Context, db *sql.DB) error {
	provider, err := goose.NewProvider(goose.DialectClickHouse, db, migrations.SQLFiles)
	if err != nil {
		return fmt.Errorf("create provider: %w", err)
	}

	result, err := provider.Down(ctx)
	if err != nil {
		return fmt.Errorf("rollback failed: %w", err)
	}

	if result == nil {
		log.Info("No migrations to rollback")
		return nil
	}

	log.WithFields(log.Fields{
		"version":  result.Source.Version,
		"duration": result.Duration,
	}).Info("Rolled back migration")
	return nil
}

func PrintMigrationStatus(ctx context.Context, db *sql.DB) error {
	provider, err := goose.NewProvider(goose.DialectClickHouse, db, migrations.SQLFiles)
	if err != nil {
		return fmt.Errorf("create provider: %w", err)
	}

	status, err := provider.Status(ctx)
	if err != nil {
		return fmt.Errorf("get status: %w", err)
	}

	_, _ = fmt.Fprintln(os.Stdout, "Migration status:")
	for _, s := range status {
		state := "pending"
		if s.State == goose.StateApplied {
			state = "applied"
		}
		_, _ = fmt.Fprintf(os.Stdout, "  %d: %s (%s)\n", s.Source.Version, s.Source.Path, state)
	}
	return nil
}
