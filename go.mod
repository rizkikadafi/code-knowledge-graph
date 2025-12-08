module gitlab.com/gitlab-org/rust/knowledge-graph

go 1.23

require (
	github.com/klauspost/compress v1.17.11
	github.com/nats-io/nats.go v1.38.0
	gitlab.com/gitlab-org/analytics-section/siphon/pkg/pb v0.0.0
	google.golang.org/protobuf v1.36.6
)

require (
	github.com/nats-io/nkeys v0.4.9 // indirect
	github.com/nats-io/nuid v1.0.1 // indirect
	golang.org/x/crypto v0.31.0 // indirect
	golang.org/x/sys v0.28.0 // indirect
	golang.org/x/text v0.21.0 // indirect
)

replace gitlab.com/gitlab-org/analytics-section/siphon/pkg/pb => ./pkg/pb
