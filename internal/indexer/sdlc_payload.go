package indexer

import (
	"encoding/json"
	"fmt"
	"time"
)

type SDLCJobType string

const (
	SDLCJobTypeInitial     SDLCJobType = "initial"
	SDLCJobTypeIncremental SDLCJobType = "incremental"
)

type SDLCPayload struct {
	NamespaceID int64       `json:"namespace_id"`
	JobType     SDLCJobType `json:"type"`
	Date        time.Time   `json:"date"`
}

func ParseSDLCPayload(raw json.RawMessage) (SDLCPayload, error) {
	var input struct {
		NamespaceID int64       `json:"namespace_id"`
		JobType     SDLCJobType `json:"type"`
		Date        *time.Time  `json:"date,omitempty"`
	}

	if err := json.Unmarshal(raw, &input); err != nil {
		return SDLCPayload{}, fmt.Errorf("invalid payload: %w", err)
	}

	if input.NamespaceID <= 0 {
		return SDLCPayload{}, fmt.Errorf("namespace_id must be positive")
	}

	if input.JobType != SDLCJobTypeInitial && input.JobType != SDLCJobTypeIncremental {
		return SDLCPayload{}, fmt.Errorf("type must be 'initial' or 'incremental'")
	}

	date := time.Now()
	if input.Date != nil {
		date = *input.Date
	}

	return SDLCPayload{
		NamespaceID: input.NamespaceID,
		JobType:     input.JobType,
		Date:        date,
	}, nil
}
