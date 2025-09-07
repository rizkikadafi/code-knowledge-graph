from pathlib import Path
import os

LOCAL = os.getenv("LOCAL") == "1"

BASE_DIR = Path("repos").resolve() if LOCAL else Path("/app/repos")
FIXTURES_METADATA_PATH = Path("fixtures_metadata.json") if LOCAL else Path("/app/fixtures_metadata.json")
