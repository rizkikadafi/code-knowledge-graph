-- +goose Up
CREATE TABLE IF NOT EXISTS indexed_namespaces (
    id Int64,
    last_indexed_at DateTime
) ENGINE = ReplacingMergeTree(last_indexed_at)
ORDER BY (id);

CREATE TABLE IF NOT EXISTS indexing_job_events (
    namespace_id    Int64,
    type LowCardinality(String),
    created_at DateTime DEFAULT now(),
    status Enum('created' = 0, 'started' = 1, 'completed' = 2, 'failed' = 3) DEFAULT 'created',
    metadata JSON DEFAULT '{}',
)
ENGINE = MergeTree()
ORDER BY (namespace_id, type, created_at);

-- +goose Down
DROP TABLE IF EXISTS indexed_namespaces;
DROP TABLE IF EXISTS indexing_job_events;
