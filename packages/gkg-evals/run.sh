#!/bin/bash

#####
# This will be used as an entrypoint to trigger the dockerfile and run the evals against the multi-swe-bench repo
#####

set -e  # Exit on any error

# Function to check if a command exists
command_exists() {
    command -v "$1" >/dev/null 2>&1
}

# Function to check and set DOCKER_HOST if needed
check_docker_host() {
    if [ -z "$DOCKER_HOST" ]; then
        # Try common Docker socket locations
        if [ -S "/var/run/docker.sock" ]; then
            export DOCKER_HOST="unix:///var/run/docker.sock"
            echo "✓ DOCKER_HOST set to unix:///var/run/docker.sock"
        elif [ -S "$HOME/.docker/run/docker.sock" ]; then
            export DOCKER_HOST="unix://$HOME/.docker/run/docker.sock"
            echo "✓ DOCKER_HOST set to unix://$HOME/.docker/run/docker.sock"
        else
            echo "Warning: Could not find Docker socket. Please set DOCKER_HOST manually."
            echo "Common locations:"
            echo "  - unix:///var/run/docker.sock (Linux/WSL)"
            echo "  - unix://$HOME/.docker/run/docker.sock (Docker Desktop)"
            echo "Example: export DOCKER_HOST=unix:///var/run/docker.sock"
        fi
    else
        echo "✓ DOCKER_HOST already set to: $DOCKER_HOST"
    fi
}

# Function to verify Docker connectivity
verify_docker() {
    if command_exists docker; then
        echo "✓ Docker command found"
        if docker info >/dev/null 2>&1; then
            echo "✓ Docker daemon is accessible"
            return 0
        else
            echo "⚠ Warning: Docker daemon is not accessible. Multi-swe-bench may fail."
            echo "Please ensure Docker is running and DOCKER_HOST is set correctly."
            return 1
        fi
    else
        echo "⚠ Warning: Docker command not found. Multi-swe-bench requires Docker."
        return 1
    fi
}

git_lfs_verify_and_pull() {
    echo "Installing git lfs..."
    git lfs install
    echo "Verifying and pulling git lfs files..."
    git lfs pull
}

setup_swebench() {
    # Check if SWE-bench already exists in harness/
    if [ -d "harness/SWE-bench" ]; then
        echo "✓ SWE-bench already exists in harness/ - skipping clone"
    else
        echo "Cloning SWE-bench repository..."
        mkdir -p harness
        cd harness
        git clone https://github.com/princeton-nlp/SWE-bench.git
        cd SWE-bench
        
        # Checkout specific commit
        echo "Checking out commit c7c22a916c9215e709722bc5ab18df4062dc6248..."
        git checkout c7c22a916c9215e709722bc5ab18df4062dc6248
        pip install -e .
        
        cd "$SCRIPT_DIR"
        echo "✓ SWE-bench setup completed successfully!"
        echo "Note: SWE-bench dependencies are managed through uv/pyproject.toml"
    fi
}

setup_multiswebench() {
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
}

# Function to run locally
run_local() {
    local config_path="$1"
    local phase="$2"
    local local_mode="$3"

    # Convert config path to absolute path immediately before any directory changes
    local config_abs_path=$(realpath "$config_path")

    echo "Running locally..."
    if [ "$local_mode" = "1" ]; then
        echo "Local mode enabled"
    fi

    git_lfs_verify_and_pull
    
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
    
    # Check and set up Docker environment
    check_docker_host
    verify_docker
    
    # Navigate to the gkg-evals directory
    SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
    cd "$SCRIPT_DIR"
    
    # Create harness directory if it doesn't exist
    mkdir -p harness
    
    setup_swebench
    # setup_multiswebench
    
    # Trust and install mise tools
    echo "Setting up mise environment..."
    mise trust
    mise install
    
    # Activate mise environment for this session
    eval "$(mise activate bash)"
    
    # Navigate to pipeline directory and install Python dependencies
    echo "Installing Python dependencies..."
    cd pipeline
    uv sync
    cd ..
    
    # Handle different phases
    case "$phase" in
        download)
            echo "Running download phase with config: $config_abs_path"
            cd pipeline && LOCAL=$local_mode PYTHONPATH=src:../harness/SWE-bench uv run python src/main.py "$config_abs_path" download && cd ..
            ;;
        index)
            echo "Running index phase with config: $config_abs_path"
            cd pipeline && LOCAL=$local_mode PYTHONPATH=src:../harness/SWE-bench uv run python src/main.py "$config_abs_path" index && cd ..
            ;;
        agent)
            start_gkg_server
            echo "Running agent phase with config: $config_abs_path"
            cd pipeline && LOCAL=$local_mode PYTHONPATH=src:../harness/SWE-bench uv run python src/main.py "$config_abs_path" agent && cd ..
            stop_gkg_server
            ;;
        evals)
            echo "Running evals phase with config: $config_abs_path"
            cd pipeline && LOCAL=$local_mode PYTHONPATH=src:../harness/SWE-bench uv run python src/main.py "$config_abs_path" evals && cd ..
            ;;
        report)
            echo "Running report phase with config: $config_abs_path"
            cd pipeline && LOCAL=$local_mode PYTHONPATH=src:../harness/SWE-bench uv run python src/main.py "$config_abs_path" report && cd ..
            ;;
        all)
            echo "Running full pipeline with config: $config_abs_path"
            # Run download and indexing phases
            cd pipeline && LOCAL=$local_mode PYTHONPATH=src:../harness/SWE-bench uv run python src/main.py "$config_abs_path" download && cd ..
            cd pipeline && LOCAL=$local_mode PYTHONPATH=src:../harness/SWE-bench uv run python src/main.py "$config_abs_path" index && cd ..
            start_gkg_server
            cd pipeline && LOCAL=$local_mode PYTHONPATH=src:../harness/SWE-bench uv run python src/main.py "$config_abs_path" agent && cd ..
            stop_gkg_server
            cd pipeline && LOCAL=$local_mode PYTHONPATH=src:../harness/SWE-bench uv run python src/main.py "$config_abs_path" evals && cd ..
            cd pipeline && LOCAL=$local_mode PYTHONPATH=src:../harness/SWE-bench uv run python src/main.py "$config_abs_path" report && cd ..
            ;;
    esac
    
    echo "Phase '$phase' completed successfully!"
    exit 0
}

# Function to start GKG server
start_gkg_server() {
    echo "Starting gkg server in release mode..."
    
    # Remember current directory and go to knowledge-graph root
    local original_dir=$(pwd)
    cd ../../
    cargo build -p gkg
    
    # Start server in background and capture PID
    echo "Starting gkg server on port 27495..."
    cargo run --bin gkg server start &
    GKG_PID=$!

    # Wait for server to be fully ready
    echo "Waiting for server to start..."
    sleep 3
    
    # Verify server is running and wait for it to be ready
    max_attempts=10
    attempt=1
    while [ $attempt -le $max_attempts ]; do
        if kill -0 $GKG_PID 2>/dev/null; then
            # Try to connect to the server to ensure it's ready
            if curl -s http://localhost:27495/health >/dev/null 2>&1; then
                echo "✓ gkg server is ready and responding (PID: $GKG_PID)"
                break
            else
                echo "Server process running but not ready yet... (attempt $attempt/$max_attempts)"
            fi
        else
            echo "Error: gkg server process not running"
            exit 1
        fi
        
        sleep 2
        attempt=$((attempt + 1))
    done
    
    if [ $attempt -gt $max_attempts ]; then
        echo "Error: gkg server failed to become ready after $max_attempts attempts"
        exit 1
    fi

    # Return to original directory
    cd "$original_dir"
}

# Function to stop GKG server
stop_gkg_server() {
    if [ -n "$GKG_PID" ]; then
        echo "Stopping gkg server (PID: $GKG_PID)..."
        kill $GKG_PID 2>/dev/null || true
        wait $GKG_PID 2>/dev/null || true
        echo "gkg server stopped"
        GKG_PID=""
    fi
}

# Parse command line arguments
local_mode=0
config_path=""
phase="all"

# Process all arguments
while [[ $# -gt 0 ]]; do
    case $1 in
        --local)
            local_mode=1
            shift
            ;;
        --help|-h)
            echo "Usage: $0 <config.toml> [phase] [--local]"
            echo "  config.toml       Path to TOML configuration file"
            echo "  phase             Optional phase: download, index, evals, all (default: all)"
            echo "  --local           Run in local mode"
            echo "  --help, -h        Show this help message"
            exit 0
            ;;
        -*)
            echo "Unknown option: $1"
            echo "Use --help for usage information"
            exit 1
            ;;
        *)
            if [ -z "$config_path" ]; then
                config_path="$1"
            elif [ "$phase" = "all" ]; then
                phase="$1"
            else
                echo "Too many arguments"
                echo "Use --help for usage information"
                exit 1
            fi
            shift
            ;;
    esac
done

# Validate config file exists
if [ -z "$config_path" ]; then
    echo "Error: Config file is required"
    echo "Use --help for usage information"
    exit 1
fi

if [ ! -f "$config_path" ]; then
    echo "Error: Config file not found: $config_path"
    exit 1
fi

# Validate phase
case "$phase" in
    download|index|agent|evals|report|all)
        ;;
    *)
        echo "Error: Invalid phase '$phase'. Valid phases: download, index, agent, evals, report, all"
        exit 1
        ;;
esac

echo "Using config: $config_path"
echo "Running phase: $phase"
echo "Local mode: $local_mode"

# Run the pipeline
run_local "$config_path" "$phase" "$local_mode"
