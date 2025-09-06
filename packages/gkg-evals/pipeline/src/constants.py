from pathlib import Path
import os

LOCAL = os.getenv("LOCAL") == "1"

BASE_DIR = Path("repos") if not LOCAL else Path("/app/repos")
FIXTURES_METADATA_PATH = Path("/app/fixtures_metadata.json") if not LOCAL else Path("fixtures_metadata.json")
