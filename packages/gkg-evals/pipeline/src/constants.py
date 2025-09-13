import os
from pathlib import Path

from dotenv import load_dotenv

ENV_PATH = Path("../.env").absolute()
load_dotenv(ENV_PATH)
LOCAL = os.getenv("LOCAL") == "1"

# These paths are relative to the gkg-evals subdirectory
FIXTURES_METADATA_PATH = Path("./../data/fixtures_metadata.json").absolute()
FIXTURES_DIR_PATH = Path("./../data/fixtures").absolute()
PATCHES_PATH = Path("./../data/patches.jsonl").absolute()
SESSION_DATA_PATH = Path("./../data/session_data.jsonl").absolute()
OPENCODE_LOGS_PATH = Path("./../data/opencode_logs.txt").absolute()
OPENCODE_CONFIG_PATH = Path("./../data/opencode_config.json").absolute() # this is just for logging

# MultiSweBench
BASE_DIR_MULTISWEBENCH = Path("./../data/repos/multi-swe-bench").absolute()
MULTISWEBENCH_CONFIG_PATH = Path("./../data/multiswebench_config.json").absolute().resolve()
MULTISWEBENCH_OUTPUT_DIR = Path("./../data/multiswebench_output").absolute().resolve()
MULTISWEBENCH_LOCATION = Path("./../harness/multi-swe-bench").absolute().resolve()
MULTISWEBENCH_WORKDIR = Path("./../data/evals_workdir").absolute().resolve()

# SweBench
BASE_DIR_SWEBENCH = Path("./../data/repos/swebench").absolute()
SWEBENCH_LOCATION = Path("./../harness/SWE-bench").absolute().resolve()
SWEBENCH_FIXTURES_DIR_PATH = Path("./../data/fixtures/swebench").absolute().resolve()
SWEBENCH_PATCHES_PATH = Path("./../data/swebench_patches.jsonl").absolute().resolve()
SWEBENCH_REPORT_DIR = Path("./../data/swebench_report").absolute().resolve()

# Executables, relative to the gkg-evals subdirectory
GKG_PATH_RELEASE = Path("./../../../target/release/gkg").absolute()
GKG_PATH_DEBUG = Path("./../../../target/debug/gkg").absolute()

# OpenCode
OPENCODE_BASE_PATH = Path("~/.local/share/opencode").expanduser().absolute()
OPENCODE_AUTH_PATH = OPENCODE_BASE_PATH / "auth.json"
OPENCODE_STORAGE_PATH = OPENCODE_BASE_PATH / "storage"
OPENCODE_MESSAGES_PATH = OPENCODE_STORAGE_PATH / "message"
OPENCODE_MESSAGE_PARTS_PATH = OPENCODE_STORAGE_PATH / "part"
