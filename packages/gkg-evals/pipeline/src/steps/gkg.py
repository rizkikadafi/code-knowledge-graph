import os
import json
import subprocess
import time
import requests
from pathlib import Path

from src.harness.swe_bench import SweBenchFixtureMetadata
from src.utils import TomlConfig

LOCAL = os.getenv("LOCAL") == "1"

def start_gkg_server(toml_config: TomlConfig) -> subprocess.Popen:
    gkg_path = toml_config.pipeline.gkg_path
    print(f"Starting new GKG server")
    args = [gkg_path, "server", "start"]
    gkg_process = subprocess.Popen(args, 
        stdout=subprocess.PIPE, 
        stderr=subprocess.PIPE,
        text=True
    )
    print(f"GKG server started with PID: {gkg_process.pid}")
    
    # Wait for server to be fully ready
    print("Waiting for server to start...")
    time.sleep(3)
    
    # Verify server is running and wait for it to be ready
    max_attempts = 10
    attempt = 1
    while attempt <= max_attempts:
        print(f"Checking if GKG server is ready... (attempt {attempt}/{max_attempts})")
        # Check if process is still running
        if gkg_process.poll() is not None:
            print("Error: gkg server process exited unexpectedly")
            stdout, stderr = gkg_process.communicate()
            print(f"stdout: {stdout}")
            print(f"stderr: {stderr}")
            raise RuntimeError("GKG server failed to start")
        
        # Try to connect to the server to ensure it's ready
        try:
            response = requests.get("http://localhost:27495/health", timeout=2)
            if response.status_code == 200:
                print(f"✓ gkg server is ready and responding (PID: {gkg_process.pid})")
                return gkg_process
        except (requests.RequestException, requests.ConnectionError):
            print(f"GKG Server process running but not ready yet... (attempt {attempt}/{max_attempts})")
        
        time.sleep(10)
        attempt += 1
    
    # If we get here, server failed to become ready
    print(f"Error: gkg server failed to become ready after {max_attempts} attempts")
    gkg_process.terminate()
    raise RuntimeError("GKG server failed to become ready")

def stop_gkg_server(gkg_process: subprocess.Popen):
    gkg_pid = gkg_process.pid    
    print(f"Stopping GKG server with PID: {gkg_pid}")
    gkg_process.terminate()
    print(f"Successfully stopped GKG server with PID: {gkg_pid}")


def gkg_clean(gkg_path: str):
    print(f"Cleaning GKG")
    gkg_output = subprocess.run([gkg_path, "clean"], capture_output=True)
    print(gkg_output.stderr.decode("utf-8"))
    print(gkg_output.stdout.decode("utf-8"))


def index_worktree(gkg_path: str, worktree_path: Path):
    print(f"Indexing worktree from {worktree_path}")
    gkg_output = subprocess.run([gkg_path, "index", worktree_path], capture_output=True)
    print(gkg_output.stderr.decode("utf-8"))
    print(gkg_output.stdout.decode("utf-8"))


def index_worktrees(toml_config: TomlConfig):
    fixtures_metadata_path = toml_config.pipeline.session_paths.fixtures_metadata_path
    with open(fixtures_metadata_path, "r") as f:
        print(f"Loading fixtures metadata from {fixtures_metadata_path}")
        fixtures_metadata = json.load(f)
    fixtures = [SweBenchFixtureMetadata.from_dict(f) for f in fixtures_metadata]
    worktrees_paths = set([f.worktree_path for f in fixtures])
    gkg_clean(toml_config.pipeline.gkg_path)
    for worktree_path in worktrees_paths:
        index_worktree(toml_config.pipeline.gkg_path, worktree_path)
    print(f"Indexed {len(worktrees_paths)} worktrees")
    print(f"Finished indexing worktrees")
