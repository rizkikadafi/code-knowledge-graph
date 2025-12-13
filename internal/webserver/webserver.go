package webserver

import (
	"net/http"
	"os"

	log "gitlab.com/gitlab-org/labkit/log"
)

func Run() {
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

	addr := ":" + port
	log.WithField("addr", addr).Info("Starting web server")

	if err := http.ListenAndServe(addr, mux); err != nil {
		log.WithError(err).Fatal("Web server failed")
	}
}

