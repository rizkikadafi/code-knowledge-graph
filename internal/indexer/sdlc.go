package indexer

import (
	"context"
	"database/sql"
	"fmt"
	"sync"

	"gitlab.com/gitlab-org/labkit/log"
	"gitlab.com/gitlab-org/rust/knowledge-graph/internal/indexer/entity"
	"gitlab.com/gitlab-org/rust/knowledge-graph/internal/task"
)

const TypeSDLC task.Type = "sdlc"

type SDLCIndexer struct {
	lakeDB  *sql.DB
	graphDB *sql.DB
	config  *SDLCConfig
}

func NewSDLCIndexer(lakeDB, graphDB *sql.DB) (*SDLCIndexer, error) {
	config, err := LoadSDLCConfig()
	if err != nil {
		return nil, fmt.Errorf("load config: %w", err)
	}

	lakeDB.SetMaxOpenConns(5)
	lakeDB.SetMaxIdleConns(2)
	graphDB.SetMaxOpenConns(5)
	graphDB.SetMaxIdleConns(2)

	return &SDLCIndexer{
		lakeDB:  lakeDB,
		graphDB: graphDB,
		config:  config,
	}, nil
}

func (indexer *SDLCIndexer) Type() task.Type {
	return TypeSDLC
}

func (indexer *SDLCIndexer) Handle(ctx context.Context, t task.Task) error {
	payload, err := ParseSDLCPayload(t.Payload)
	if err != nil {
		return fmt.Errorf("parse payload: %w", err)
	}

	log.WithFields(log.Fields{
		"task_id":      t.ID,
		"namespace_id": payload.NamespaceID,
		"job_type":     payload.JobType,
		"date":         payload.Date,
	}).Info("Starting SDLC indexing")

	namespaceScope, err := indexer.getNamespaceScope(ctx, payload.NamespaceID)
	if err != nil {
		return fmt.Errorf("get namespace scope: %w", err)
	}

	results := indexer.indexAllEntities(ctx, payload, namespaceScope)

	return indexer.summarizeResults(t.ID, results)
}

func (indexer *SDLCIndexer) getNamespaceScope(ctx context.Context, namespaceID int64) (string, error) {
	var traversalPath string
	err := indexer.lakeDB.QueryRowContext(ctx,
		"SELECT traversal_path FROM namespace_traversal_paths_mv WHERE id = ? LIMIT 1",
		namespaceID,
	).Scan(&traversalPath)

	if err == sql.ErrNoRows {
		return fmt.Sprintf("%d", namespaceID), nil
	}
	if err != nil {
		return "", err
	}
	return traversalPath, nil
}

func (indexer *SDLCIndexer) indexAllEntities(ctx context.Context, payload SDLCPayload, namespaceScope string) []IndexingResult {
	entities := indexer.config.EntityNames()
	results := make([]IndexingResult, len(entities))

	var wg sync.WaitGroup
	wg.Add(len(entities))

	for i, entityName := range entities {
		go func(idx int, name string) {
			defer wg.Done()
			results[idx] = indexer.indexEntity(ctx, name, payload, namespaceScope)
		}(i, entityName)
	}

	wg.Wait()
	return results
}

func (indexer *SDLCIndexer) indexEntity(ctx context.Context, entityName string, payload SDLCPayload, namespaceScope string) IndexingResult {
	result := IndexingResult{Entity: entityName}

	entityConfig, ok := indexer.config.Entities[entityName]
	if !ok {
		result.AddError(fmt.Errorf("entity not found in config: %s", entityName))
		return result
	}

	entityIndexer, err := entity.Get(entityName, indexer.lakeDB, indexer.buildEntityConfig(entityConfig))
	if err != nil {
		result.AddError(err)
		return result
	}

	log.WithField("entity", entityName).Debug("Indexing entity")

	writer := NewBatchWriter(indexer.graphDB, entityName)
	indexResult, err := entityIndexer.Index(ctx, entity.IndexParams{
		NamespaceScope: namespaceScope,
		JobType:        string(payload.JobType),
		Date:           payload.Date,
	}, writer)

	if err != nil {
		result.AddError(fmt.Errorf("index entity: %w", err))
		return result
	}

	result.RowsIndexed = indexResult.RowsIndexed
	for _, e := range indexResult.Errors {
		result.AddError(e)
	}

	log.WithFields(log.Fields{
		"entity":       entityName,
		"rows_indexed": result.RowsIndexed,
		"rows_failed":  result.RowsFailed,
	}).Info("Entity indexing completed")

	return result
}

func (indexer *SDLCIndexer) buildEntityConfig(ec EntityConfig) entity.Config {
	config := entity.Config{
		Transformer: ec.Transformer,
		Paths:       make(map[string]entity.TraversalPath),
	}

	for _, ts := range ec.Traversal {
		config.Traversal = append(config.Traversal, entity.TraversalSource{
			Source: ts.Source,
			Key:    ts.Key,
		})

		if tp, ok := indexer.config.GetTraversalPath(ts.Source); ok {
			var steps []entity.TraversalStep
			for _, s := range tp.Path {
				steps = append(steps, entity.TraversalStep{
					Table: s.Table,
					Key:   s.Key,
					Value: s.Value,
				})
			}
			config.Paths[ts.Source] = entity.TraversalPath{Path: steps}
		}
	}

	return config
}

func (indexer *SDLCIndexer) summarizeResults(taskID string, results []IndexingResult) error {
	var totalIndexed, totalFailed int64
	var allErrors []error

	for _, r := range results {
		totalIndexed += r.RowsIndexed
		totalFailed += r.RowsFailed
		allErrors = append(allErrors, r.Errors...)
	}

	log.WithFields(log.Fields{
		"task_id":       taskID,
		"total_indexed": totalIndexed,
		"total_failed":  totalFailed,
		"error_count":   len(allErrors),
	}).Info("SDLC indexing completed")

	if len(allErrors) > 0 {
		return fmt.Errorf("indexing completed with %d errors", len(allErrors))
	}
	return nil
}
