import os
import json
import subprocess
from pathlib import Path

from utils import TomlConfig

from constants import FIXTURES_METADATA_PATH, GKG_PATH
LOCAL = os.getenv("LOCAL") == "1"

def test_gkg():
    print(f"Running gkg from {GKG_PATH}")
    gkg_output = subprocess.run([GKG_PATH, "help"], capture_output=True)
    print(gkg_output.stderr.decode("utf-8"))
    print(gkg_output.stdout.decode("utf-8"))

def index_worktree(worktree_path: Path):
    print(f"Indexing worktree from {worktree_path}")
    gkg_output = subprocess.run([GKG_PATH, "index", worktree_path], capture_output=True)
    print(gkg_output.stderr.decode("utf-8"))
    print(gkg_output.stdout.decode("utf-8"))

def index_worktrees(toml_config: TomlConfig):
    with open(FIXTURES_METADATA_PATH, "r") as f:
        print(f"Loading fixtures metadata from {FIXTURES_METADATA_PATH}")
        fixtures_metadata = json.load(f)
    worktrees_paths = set([fixture["worktree_path"] for fixture in fixtures_metadata])
    for worktree_path in worktrees_paths:
        index_worktree(worktree_path)
    print(f"Indexed {len(worktrees_paths)} worktrees")
    print(f"Finished indexing worktrees")
