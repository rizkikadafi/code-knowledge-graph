import os
import json
import subprocess
from pathlib import Path

from src.harness.swe_bench import SweBenchFixtureMetadata
from src.utils import TomlConfig

LOCAL = os.getenv("LOCAL") == "1"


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
