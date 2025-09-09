#!/bin/bash

#####
# This will be used as an entrypoint to trigger the dockerfile and run the evals against the multi-swe-bench repo
#####

set -e  # Exit on any error

# Function to check if a command exists
command_exists() {
    command -v "$1" >/dev/null 2>&1
}

# Function to run locally
run_local() {
    local skip_gkg_index="$1"
    echo "Running locally..."
    
    # Check if opencode is available in PATH
    if ! command_exists opencode; then
        echo "Error: opencode is not found in PATH."
        echo "Please install it globally with: npm install -g opencode-ai"
        exit 1
    fi
    
    echo "✓ opencode found in PATH"
    
    # Check if mise is available
    if ! command_exists mise; then
        echo "Error: mise is not found in PATH. Please install mise."
        exit 1
    fi
    
    echo "✓ mise found in PATH"
    
    # Navigate to the gkg-evals directory
    SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
    cd "$SCRIPT_DIR"
    
    # Create harness directory if it doesn't exist
    mkdir -p harness
    
    # Check if multi-swe-bench already exists in harness/
    if [ -d "harness/multi-swe-bench" ]; then
        echo "✓ multi-swe-bench already exists in harness/ - skipping clone"
    else
        echo "Cloning multi-swe-bench repository..."
        mkdir -p harness
        cd harness
        git clone https://github.com/multi-swe-bench/multi-swe-bench.git
        cd multi-swe-bench
        
        # Checkout specific commit
        echo "Checking out commit a3051748c123c19a775c8d2a64c4c954d02000a5..."
        git checkout a3051748c123c19a775c8d2a64c4c954d02000a5
        
        echo "Installing multi-swe-bench..."
        make install
        
        cd "$SCRIPT_DIR"
        echo "✓ multi-swe-bench setup completed successfully!"
    fi
    
    # Trust and install mise tools
    echo "Setting up mise environment..."
    mise trust
    mise install
    
    # Activate mise environment for this session
    eval "$(mise activate bash)"
    
    # Note: opencode is expected to be globally installed via npm install -g opencode-ai
    
    # Navigate to pipeline directory and install Python dependencies
    echo "Installing Python dependencies..."
    cd pipeline
    uv sync
    cd ..
    
    # Check if repos directory already exists (cached)
    if [ -d "repos" ]; then
        echo "✓ repos/ directory already exists - skipping download phase (using cache)"
        echo "Repositories are available in ./repos/ directory"
        if [ -f "fixtures_metadata.json" ]; then
            echo "Fixture metadata available in ./fixtures_metadata.json"
        fi
    else
        # Run the download phase
        echo "Running download phase..."
        LOCAL=1 PYTHONPATH="$PWD" uv run --project pipeline python pipeline/src/download.py
        
        echo "✓ Download phase completed successfully!"
        echo "Repositories have been cloned to ./repos/ directory"
        echo "Fixture metadata saved to ./fixtures_metadata.json"
    fi

    # Index the worktrees (unless skipped)
    if [ "$skip_gkg_index" != "true" ]; then
        echo "Indexing worktrees..."
        LOCAL=1 PYTHONPATH="$PWD" uv run --project pipeline python pipeline/src/gkg.py
        echo "✓ Worktrees indexed successfully!"
    else
        echo "⚠ Skipping GKG indexing (--skip-gkg-index flag provided)"
    fi

    # Start the gkg http server in background
    echo "Starting gkg server in release mode..."
    cd ../../
    cargo build -p gkg
    
    # Start server in background and capture PID
    echo "Starting gkg server on port 27495..."
    cargo run --bin gkg server start &
    GKG_PID=$!

    # Wait a moment for server to start
    echo "Waiting for server to start..."
    sleep 3

    # Verify server is running
    if ! kill -0 $GKG_PID 2>/dev/null; then
        echo "Error: gkg server failed to start"
        exit 1
    fi
    
    echo "gkg server started successfully (PID: $GKG_PID)"

    # Return to gkg-evals directory
    cd packages/gkg-evals
    
    # Run the evals phase
    echo "Running evals phase..."
    LOCAL=1 PYTHONPATH="$PWD" uv run --project pipeline python pipeline/src/evals.py
    
    echo "Evals completed successfully!"
    echo "Stopping gkg server (PID: $GKG_PID)..."
    kill $GKG_PID 2>/dev/null || true
    wait $GKG_PID 2>/dev/null || true
    echo "gkg server stopped"
    exit 0
}

# Parse command line arguments
skip_gkg_index="false"

# Process all arguments
while [[ $# -gt 0 ]]; do
    case $1 in
        --local)
            local_mode="true"
            shift
            ;;
        --skip-gkg-index)
            skip_gkg_index="true"
            shift
            ;;
        *)
            echo "Usage: $0 [--local] [--skip-gkg-index]"
            echo "  --local           Run locally (requires opencode in PATH)"
            echo "  --skip-gkg-index  Skip the GKG indexing step"
            echo "  (no args)         Run with Docker (default)"
            exit 1
            ;;
    esac
done

# Run based on mode
if [ "${local_mode:-false}" = "true" ]; then
    run_local "$skip_gkg_index"
else
    # Default behavior - run with Docker
    echo "Running with Docker..."
    
    # TODO: Clone the multi-swe-bench repo

    # Build the dockerfile (with buildx support) - we might also be able to store it in a registry (and pull it from there)
    # Build from the knowledge-graph root directory with the Dockerfile in packages/gkg-evals/
    cd ../../ && docker buildx build --platform linux/amd64 -f packages/gkg-evals/Dockerfile -t gkg-evals . && docker run --rm gkg-evals

    # Run the multi-swe-bench script against the dockerfile (might need help with gradle setup here)

    # Emit the formatted results to a file (so it can be consumed by ci, etc)
fi
