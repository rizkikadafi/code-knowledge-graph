-- +goose Up
CREATE TABLE IF NOT EXISTS table_migrations (
    version Int64,
    table_name String,
    created_at DateTime
) ENGINE = MergeTree()
ORDER BY (version, table_name);

-- +goose Down
DROP TABLE IF EXISTS table_migrations;
