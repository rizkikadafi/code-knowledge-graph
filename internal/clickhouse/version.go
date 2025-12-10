package clickhouse

// CurrentDatabaseVersion is the expected database migration version.
// Set at build time via:
//
//	VERSION=$(ls migrations/*.sql | sed 's/.*\/0*\([0-9]*\)_.*/\1/' | sort -n | tail -1)
//	go build -ldflags "-X gitlab.com/gitlab-org/rust/knowledge-graph/internal/clickhouse.CurrentDatabaseVersion=$VERSION" ./cmd/...
var CurrentDatabaseVersion string = "0"
