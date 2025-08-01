package main

import (
	"compress/gzip"
	"fmt"
	"io"
	"net/http"
	"os"
	"path/filepath"
	"runtime"
)

// version is auto-updated by scripts/semantic-release-prepare.sh
const Version = "0.8.0"

func main() {
	workDir, err := os.Getwd()
	if err != nil {
		fmt.Printf("Error getting working directory: %v\n", err)
		os.Exit(1)
	}

	targetDir := filepath.Join(workDir, "lib")
	if len(os.Args) > 1 {
		targetDir = os.Args[1]
	}

	targetFile, err := filepath.Abs(filepath.Join(targetDir, "libindexer_c_bindings.a"))
	if err != nil {
		fmt.Printf("Failed to get target location: %v\n", err)
		os.Exit(1)
	}

	if _, err := os.Stat(targetFile); err == nil {
		fmt.Printf("File already exists at %s. Skipping download.\n", targetFile)
		os.Exit(0)
	}

	// when the repository is public, we can switch to
	// https://gitlab.com/gitlab-org/rust/knowledge-graph/-/releases URL
	// for now REST API is used to authenticate with TOKEN
	projectId := "" // https://gitlab.com/gitlab-org/rust/knowledge-graph
	platform := runtime.GOOS + "-" + runtime.GOARCH
	url := fmt.Sprintf("https://gitlab.com/api/v4/projects/%s/packages/generic/release/%s/libindexer_c_bindings-%s.a.gz", projectId, Version, platform)
	if err = downloadAndExtract(url, targetFile); err != nil {
		fmt.Printf("Failed to download and extract library: %v\n", err)
		os.Exit(1)
	}
	fmt.Printf("Successfully downloaded and extracted library to: %s\n", targetFile)
}

func downloadAndExtract(url string, targetFile string) error {
	tmpFile, err := os.CreateTemp("", "libindexer_c_bindings-*.gz")
	if err != nil {
		return fmt.Errorf("failed to create temporary file: %w", err)
	}
	defer os.Remove(tmpFile.Name())
	defer tmpFile.Close()

	client := &http.Client{}
	req, err := http.NewRequest("GET", url, nil)
	if err != nil {
		return fmt.Errorf("failed to create request: %w", err)
	}
	if token := os.Getenv("TOKEN"); token != "" {
		req.Header.Set("PRIVATE-TOKEN", token)
	}

	fmt.Printf("downloading URL %s\n", url)
	resp, err := client.Do(req)
	if err != nil {
		return fmt.Errorf("failed to download file: %w", err)
	}
	defer resp.Body.Close()

	if resp.StatusCode != http.StatusOK {
		return fmt.Errorf("bad status: %s", resp.Status)
	}

	if _, err = io.Copy(tmpFile, resp.Body); err != nil {
		return fmt.Errorf("failed to write to temporary file: %w", err)
	}

	if _, err = tmpFile.Seek(0, io.SeekStart); err != nil {
		return fmt.Errorf("failed to seek temporary file: %w", err)
	}

	targetDir := filepath.Dir(targetFile)
	if err := os.MkdirAll(targetDir, 0755); err != nil {
		return fmt.Errorf("failed to create target directory %s: %w", targetDir, err)
	}

	out, err := os.Create(targetFile)
	if err != nil {
		return fmt.Errorf("failed to create target file %s: %w", targetFile, err)
	}
	defer out.Close()

	gzr, err := gzip.NewReader(tmpFile)
	if err != nil {
		return fmt.Errorf("failed to create gzip reader: %w", err)
	}
	defer gzr.Close()

	if _, err = io.Copy(out, gzr); err != nil {
		return fmt.Errorf("failed to extract content: %w", err)
	}

	return nil
}
