package main

import (
	"context"
	"errors"
	"flag"
	"fmt"
	"log/slog"
	"os"
	"os/signal"
	"strings"
	"syscall"
	"time"

	"github.com/klauspost/compress/zstd"
	"github.com/nats-io/nats.go"
	"github.com/nats-io/nats.go/jetstream"
	"google.golang.org/protobuf/proto"

	pb "gitlab.com/gitlab-org/analytics-section/siphon/pkg/pb"
)

var (
	// Overridden at build time via -ldflags
	Version   = "dev"
	BuildTime = ""
	GitTag    = ""
)

func printHelp() {
	usage := `Usage: %s <command> [options]

Commands:
  indexer       Run the indexer (consumes NATS events)
  version       Print version information

For command specific help:
  %s <command> -help

`
	_, _ = fmt.Fprintf(os.Stderr, usage, os.Args[0], os.Args[0])
}

func main() {
	if len(os.Args) < 2 {
		printHelp()
		os.Exit(1)
	}

	command := os.Args[1]

	if command == "help" || command == "-help" || command == "--help" || command == "-h" {
		printHelp()
		os.Exit(0)
	}

	if command == "version" {
		printVersion()
		os.Exit(0)
	}

	switch strings.ToLower(command) {
	case "indexer":
		runIndexer(os.Args[2:])
	default:
		slog.Error("Unknown command", "command", command)
		printHelp()
		os.Exit(1)
	}
}

func printVersion() {
	version := Version
	if GitTag != "" && GitTag != Version {
		version = fmt.Sprintf("%s (%s)", Version, GitTag)
	}

	if BuildTime != "" {
		_, _ = fmt.Fprintf(os.Stdout, "%s %s (built at: %s)\n", os.Args[0], version, BuildTime)
	} else {
		_, _ = fmt.Fprintf(os.Stdout, "%s %s\n", os.Args[0], version)
	}
}

func getEnvOrDefault(key, defaultValue string) string {
	if v := os.Getenv(key); v != "" {
		return v
	}
	return defaultValue
}

func buildNATSURL() string {
	if url := os.Getenv("NATS_URL"); url != "" {
		return url
	}
	host := getEnvOrDefault("NATS_HOST", "localhost")
	port := getEnvOrDefault("NATS_PORT", "4222")
	return fmt.Sprintf("nats://%s:%s", host, port)
}

func runIndexer(args []string) {
	fs := flag.NewFlagSet("indexer", flag.ExitOnError)
	natsURL := buildNATSURL()
	streamName := fs.String("stream", "test_stream", "JetStream stream name")
	subject := fs.String("subject", "issues", "Subject to subscribe to")
	consumerName := fs.String("consumer", "knowledge-graph-indexer", "Durable consumer name")
	if err := fs.Parse(args); err != nil {
		slog.Error("Failed to parse arguments", "error", err)
		os.Exit(1)
	}

	if err := runNATSConsumer(natsURL, *streamName, *subject, *consumerName); err != nil {
		slog.Error("Indexer failed", "error", err)
		os.Exit(1)
	}
}

func runNATSConsumer(natsURL, streamName, subject, consumerName string) error {
	nc, err := nats.Connect(natsURL)
	if err != nil {
		return fmt.Errorf("connecting to NATS: %w", err)
	}
	defer nc.Close()

	js, err := jetstream.New(nc)
	if err != nil {
		return fmt.Errorf("creating JetStream context: %w", err)
	}

	ctx, cancel := signal.NotifyContext(context.Background(), syscall.SIGINT, syscall.SIGTERM)
	defer cancel()

	fullSubject := fmt.Sprintf("%s.%s", streamName, subject)
	slog.Info("Subscribing", "stream", streamName, "subject", fullSubject)

	consumer, err := waitForConsumer(ctx, js, streamName, fullSubject, consumerName)
	if err != nil {
		return err
	}

	decoder, err := zstd.NewReader(nil)
	if err != nil {
		return fmt.Errorf("creating zstd decoder: %w", err)
	}
	defer decoder.Close()

	slog.Info("Waiting for messages (Ctrl+C to quit)")

	for {
		select {
		case <-ctx.Done():
			slog.Info("Shutting down")
			return nil
		default:
		}

		msg, err := consumer.Next(jetstream.FetchMaxWait(5 * time.Second))
		if err != nil {
			if errors.Is(err, context.DeadlineExceeded) || errors.Is(err, jetstream.ErrNoMessages) || errors.Is(err, nats.ErrTimeout) {
				continue
			}
			return fmt.Errorf("fetching message: %w", err)
		}

		if err := processMessage(decoder, msg); err != nil {
			slog.Error("Processing message failed", "error", err)
			_ = msg.Nak()
			continue
		}
		_ = msg.Ack()
	}
}

func waitForConsumer(ctx context.Context, js jetstream.JetStream, streamName, fullSubject, consumerName string) (jetstream.Consumer, error) {
	cfg := jetstream.ConsumerConfig{
		Durable:        consumerName,
		Name:           consumerName,
		FilterSubjects: []string{fullSubject},
		DeliverPolicy:  jetstream.DeliverAllPolicy,
		AckPolicy:      jetstream.AckExplicitPolicy,
		MaxAckPending:  1,
	}

	for {
		select {
		case <-ctx.Done():
			return nil, ctx.Err()
		default:
		}

		consumer, err := js.CreateOrUpdateConsumer(ctx, streamName, cfg)
		if err == nil {
			return consumer, nil
		}

		if errors.Is(err, jetstream.ErrStreamNotFound) {
			slog.Info("Stream not found, waiting...", "stream", streamName)
			time.Sleep(5 * time.Second)
			continue
		}
		return nil, fmt.Errorf("creating consumer: %w", err)
	}
}

func processMessage(decoder *zstd.Decoder, msg jetstream.Msg) error {
	decompressed, err := decoder.DecodeAll(msg.Data(), nil)
	if err != nil {
		return fmt.Errorf("decompressing: %w", err)
	}

	events := &pb.LogicalReplicationEvents{}
	if err := proto.Unmarshal(decompressed, events); err != nil {
		return fmt.Errorf("unmarshaling protobuf: %w", err)
	}

	printEvents(events)
	return nil
}

func printEvents(pkg *pb.LogicalReplicationEvents) {
	slog.Info("Received batch",
		"table", fmt.Sprintf("%s.%s", pkg.Schema, pkg.Table),
		"event_type", pkg.Event.String(),
		"app_id", pkg.ApplicationIdentifier,
		"count", len(pkg.Events),
	)

	for i, event := range pkg.Events {
		row := extractRow(pkg.Columns, event)
		slog.Info("Event",
			"index", i,
			"operation", event.Operation.String(),
			"row", row,
		)
	}
}

func extractRow(columns []string, event *pb.ReplicationEvent) map[string]any {
	row := make(map[string]any, len(event.Columns))
	for _, col := range event.Columns {
		name := columns[col.ColumnIndex]
		row[name] = extractValue(col.Value)
	}
	return row
}

func extractValue(v *pb.Value) any {
	if v == nil {
		return nil
	}
	switch val := v.Value.(type) {
	case *pb.Value_StringValue:
		return val.StringValue
	case *pb.Value_Int64Value:
		return val.Int64Value
	case *pb.Value_Int16Value:
		return val.Int16Value
	case *pb.Value_DoubleValue:
		return val.DoubleValue
	case *pb.Value_TimestampValue:
		return val.TimestampValue.AsTime()
	case *pb.Value_BooleanValue:
		return val.BooleanValue
	case *pb.Value_Int64ArrayValue:
		return val.Int64ArrayValue.Values
	case *pb.Value_Int16ArrayValue:
		return val.Int16ArrayValue.Values
	case *pb.Value_TextArrayValue:
		return val.TextArrayValue.Values
	case *pb.Value_ToastMarker:
		return "[TOAST]"
	default:
		return "[unknown]"
	}
}
