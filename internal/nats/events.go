package nats

import (
	"fmt"
	"log/slog"

	pb "gitlab.com/gitlab-org/analytics-section/siphon/pkg/pb"
)

func LogEvents(pkg *pb.LogicalReplicationEvents) error {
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
	return nil
}

func extractRow(columns []string, event *pb.ReplicationEvent) map[string]any {
	row := make(map[string]any, len(event.Columns))
	for _, col := range event.Columns {
		if int(col.ColumnIndex) >= len(columns) {
			break
		}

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
