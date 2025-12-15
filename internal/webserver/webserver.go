package webserver

import (
	"database/sql"
	"net/http"
	"os"
	"time"

	log "gitlab.com/gitlab-org/labkit/log"
	chconfig "gitlab.com/gitlab-org/rust/knowledge-graph/internal/db/clickhouse"
	"gitlab.com/gitlab-org/rust/knowledge-graph/internal/nats"
	endpoints "gitlab.com/gitlab-org/rust/knowledge-graph/internal/webserver/endpoints"
)

func Run() {
	natsClient, err := nats.NewClient(nats.BuildURL())
	if err != nil {
		log.WithError(err).Fatal("Failed to connect to NATS")
	}
	defer natsClient.Close()

	dataLakeDB, err := sql.Open("clickhouse", chconfig.BuildDataLakeDSN())
	if err != nil {
		log.WithError(err).Fatal("Failed to connect to data lake")
	}
	defer dataLakeDB.Close()

	if err := dataLakeDB.Ping(); err != nil {
		log.WithError(err).Fatal("Failed to ping data lake")
	}

	port := os.Getenv("HTTP_PORT")
	if port == "" {
		port = "8080"
	}

	mux := http.NewServeMux()
	mux.HandleFunc("GET /health", func(w http.ResponseWriter, r *http.Request) {
		w.WriteHeader(http.StatusOK)
		_, _ = w.Write([]byte("OK"))
	})
	mux.HandleFunc("GET /ready", func(w http.ResponseWriter, r *http.Request) {
		w.WriteHeader(http.StatusOK)
		_, _ = w.Write([]byte("OK"))
	})

	jobsHandler := endpoints.NewJobHandler(natsClient, dataLakeDB)
	mux.HandleFunc("POST /jobs", jobsHandler.CreateJob)

	server := &http.Server{
		Addr:              ":" + port,
		Handler:           mux,
		ReadHeaderTimeout: 10 * time.Second,
	}

	log.WithField("addr", server.Addr).Info("Starting server")
	if err := server.ListenAndServe(); err != nil {
		log.WithError(err).Fatal("Server failed")
	}
}
