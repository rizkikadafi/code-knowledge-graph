from pathlib import Path
import os
from dotenv import load_dotenv

load_dotenv()
LOCAL = os.getenv("LOCAL") == "1"

# These paths are relative to the gkg-evals subdirectory
BASE_DIR = Path("./data/repos").absolute() if LOCAL else Path("/app/data/repos")
FIXTURES_METADATA_PATH = Path("./data/fixtures_metadata.json").absolute() if LOCAL else Path("/app/data/fixtures_metadata.json")
FIXTURES_DIR_PATH = Path("./data/fixtures").absolute() if LOCAL else Path("/app/data/fixtures")
PATCHES_PATH = Path("./data/patches.jsonl").absolute() if LOCAL else Path("/app/data/patches.jsonl")
METRICS_PATH = Path("./data/metrics.jsonl").absolute() if LOCAL else Path("/app/data/metrics.jsonl")
OPENCODE_AUTH_PATH = Path("~/.local/share/opencode/auth.json").expanduser()
OPENCODE_CONFIG_PATH = Path("./data/opencode_config.json").absolute()
OPENCODE_LOGS_PATH = Path("./data/opencode_logs.txt").absolute()

# Executables, relative to the gkg-evals subdirectory
GKG_PATH = Path("../../target/release/gkg").resolve()

