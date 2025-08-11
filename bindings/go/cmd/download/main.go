package main

import (
	"archive/tar"
	"compress/gzip"
	"context"
	"fmt"
	"io"
	"log/slog"
	"net/http"
	"os"
	"path/filepath"
	"runtime"
	"time"
)

// version is auto-updated by scripts/semantic-release-prepare.sh
const Version = "0.9.0"

func main() {
	// Initialize structured logger
	logger := slog.New(slog.NewTextHandler(os.Stdout, &slog.HandlerOptions{
		Level: slog.LevelInfo,
	}))
	slog.SetDefault(logger)

	if err := run(); err != nil {
		slog.Error("Application failed", "error", err)
		os.Exit(1)
	}
}

func run() error {
	workDir, err := os.Getwd()
	if err != nil {
		return fmt.Errorf("getting working directory: %w", err)
	}

	targetDir := filepath.Join(workDir, "libindexer")
	if len(os.Args) > 1 {
		targetDir = os.Args[1]
	}

	if libExists(targetDir) {
		slog.Warn("File already exists, skipping download", "dir", targetDir)
		return nil
	}

	fname, err := download()
	if err != nil {
		return fmt.Errorf("Failed to download lib: %v", err)
	}
	defer func() {
		if err := os.Remove(fname); err != nil {
			slog.Warn("Failed to remove temporary file", "file", fname, "error", err)
		}
	}()

	if err := extract(fname, targetDir); err != nil {
		return fmt.Errorf("failed to extract library: %w", err)
	}

	slog.Info("Successfully downloaded and extracted library", "path", targetDir)
	return nil
}

func libExists(dir string) bool {
	targetFile, err := filepath.Abs(filepath.Join(dir, "lib", "libindexer_c_bindings.a"))
	if err != nil {
		return false
	}

	_, err = os.Stat(targetFile)
	return err == nil
}

func download() (string, error) {
	projectId := "69095239" // upstream
	platform := runtime.GOOS + "-" + runtime.GOARCH
	url := fmt.Sprintf("https://gitlab.com/api/v4/projects/%s/packages/generic/release/%s/libindexer_c_bindings-%s.tar.gz", projectId, Version, platform)
	slog.Info("Starting download", "version", Version, "platform", platform)

	tmpFile, err := os.CreateTemp("", "libindexer_c_bindings-*.gz")
	if err != nil {
		return "", fmt.Errorf("creating temporary file: %w", err)
	}
	defer tmpFile.Close()

	// Create HTTP client with timeout
	client := &http.Client{
		Timeout: 5 * time.Minute,
	}

	ctx, cancel := context.WithTimeout(context.Background(), 10*time.Minute)
	defer cancel()

	req, err := http.NewRequestWithContext(ctx, "GET", url, nil)
	if err != nil {
		return "", fmt.Errorf("creating request: %w", err)
	}

	// Use GITLAB_TOKEN instead of TOKEN
	if token := os.Getenv("GITLAB_TOKEN"); token != "" {
		req.Header.Set("PRIVATE-TOKEN", token)
		slog.Debug("Using GitLab token for authentication")
	} else {
		slog.Warn("No GITLAB_TOKEN found, proceeding without authentication")
	}

	slog.Info("Downloading file", "url", url)
	resp, err := client.Do(req)
	if err != nil {
		return "", fmt.Errorf("downloading file: %w", err)
	}
	defer resp.Body.Close()

	if resp.StatusCode != http.StatusOK {
		return "", fmt.Errorf("HTTP %d: %s", resp.StatusCode, resp.Status)
	}

	// Log content length if available
	if resp.ContentLength > 0 {
		slog.Info("Download started", "size_bytes", resp.ContentLength)
	}

	if _, err = io.Copy(tmpFile, resp.Body); err != nil {
		return "", fmt.Errorf("writing to temporary file: %w", err)
	}

	return tmpFile.Name(), nil
}

func extract(src, targetDir string) error {
	tmpFile, err := os.Open(src)
	if err != nil {
		return fmt.Errorf("seeking temporary file: %w", err)
	}
	defer tmpFile.Close()

	// Ensure target directory exists
	if err := os.MkdirAll(targetDir, 0755); err != nil {
		return fmt.Errorf("failed to create target directory %s: %w", targetDir, err)
	}

	gzr, err := gzip.NewReader(tmpFile)
	if err != nil {
		return fmt.Errorf("failed to create gzip reader: %w", err)
	}
	defer gzr.Close()

	tarReader := tar.NewReader(gzr)
	slog.Info("Extracting file", "target", targetDir)
	for {
		header, err := tarReader.Next()
		if err == io.EOF {
			break
		}
		if err != nil {
			return fmt.Errorf("error while reading tar: %w", err)
		}

		switch header.Typeflag {
		case tar.TypeDir:
			if err := os.Mkdir(filepath.Join(targetDir, header.Name), 0755); err != nil {
				return fmt.Errorf("ExtractTarGz: Mkdir() failed: %w", err)
			}
		case tar.TypeReg:
			outFile, err := os.Create(header.Name)
			if err != nil {
				return fmt.Errorf("ExtractTarGz: Create() failed: %w", err)
			}
			defer outFile.Close()
			if _, err := io.Copy(outFile, tarReader); err != nil {
				return fmt.Errorf("ExtractTarGz: Copy() failed: %w", err)
			}
		default:
			return fmt.Errorf("ExtractTarGz: unknown type: %s in %s", header.Typeflag, header.Name)
		}
	}
	return nil
}
