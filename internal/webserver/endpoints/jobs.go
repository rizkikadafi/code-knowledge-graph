package endpoints

import (
	"context"
	"database/sql"
	"encoding/json"
	"fmt"
	"net/http"

	"github.com/google/uuid"

	"gitlab.com/gitlab-org/rust/knowledge-graph/internal/indexer"
	"gitlab.com/gitlab-org/rust/knowledge-graph/internal/nats"
	"gitlab.com/gitlab-org/rust/knowledge-graph/internal/task"
)

type PayloadValidator interface {
	Validate(ctx context.Context, payload json.RawMessage) error
}

type JobHandler struct {
	natsClient *nats.Client
	validators map[task.Type]PayloadValidator
}

func NewJobHandler(natsClient *nats.Client, dataLakeDB *sql.DB) *JobHandler {
	validators := make(map[task.Type]PayloadValidator)
	validators["sdlc"] = NewSDLCPayloadValidator(dataLakeDB)
	return &JobHandler{natsClient: natsClient, validators: validators}
}

type CreateJobRequest struct {
	Type    task.Type       `json:"type"`
	Payload json.RawMessage `json:"payload,omitempty"`
}

type CreateJobResponse struct {
	JobID string `json:"job_id"`
}

func (h *JobHandler) CreateJob(w http.ResponseWriter, r *http.Request) {
	var req CreateJobRequest
	if err := json.NewDecoder(r.Body).Decode(&req); err != nil {
		http.Error(w, "invalid json", http.StatusBadRequest)
		return
	}

	if req.Type == "" {
		http.Error(w, "type required", http.StatusBadRequest)
		return
	}

	if validator, ok := h.validators[req.Type]; ok {
		if err := validator.Validate(r.Context(), req.Payload); err != nil {
			http.Error(w, err.Error(), http.StatusBadRequest)
			return
		}
	}

	t := task.Task{
		ID:      uuid.NewString(),
		Type:    req.Type,
		Payload: req.Payload,
	}

	data, _ := json.Marshal(t)
	subject := fmt.Sprintf("gkg.indexing.tasks.%s", req.Type)

	if err := h.natsClient.Publish(r.Context(), subject, data); err != nil {
		http.Error(w, "failed to enqueue job", http.StatusInternalServerError)
		return
	}

	w.Header().Set("Content-Type", "application/json")
	json.NewEncoder(w).Encode(CreateJobResponse{JobID: t.ID})
}

// SDLC job payload validator

type SDLCPayloadValidator struct {
	db *sql.DB
}

func NewSDLCPayloadValidator(db *sql.DB) *SDLCPayloadValidator {
	return &SDLCPayloadValidator{db: db}
}

func (v *SDLCPayloadValidator) Validate(ctx context.Context, raw json.RawMessage) error {
	payload, err := indexer.ParseSDLCPayload(raw)
	if err != nil {
		return err
	}
	return v.checkNamespaceEnabled(ctx, payload.NamespaceID)
}

func (v *SDLCPayloadValidator) checkNamespaceEnabled(ctx context.Context, namespaceID int64) error {
	query := `
		SELECT 1 FROM siphon_knowledge_graph_enabled_namespaces
		WHERE id = ? AND _siphon_deleted = false
		LIMIT 1
	`

	var exists int
	err := v.db.QueryRowContext(ctx, query, namespaceID).Scan(&exists)
	if err == sql.ErrNoRows {
		return fmt.Errorf("namespace %d not found or not enabled", namespaceID)
	}
	if err != nil {
		return fmt.Errorf("failed to check namespace: %w", err)
	}
	return nil
}
