import json

from src.steps.download import remove_worktrees
from src.harness.swe_bench import SweBenchFixtureMetadata, SweBenchConfig, run_swebench
from src.harness.multi_swe_bench import MultiSweBenchFixtureMetadata, MultiSweBenchConfig, run_multiswebench
from src.utils import TomlConfig

from src.constants import PATCHES_PATH, FIXTURES_DIR_PATH, FIXTURES_METADATA_PATH

def run_evals_multiswebench(toml_config: TomlConfig):
    pass

def run_evals_swebench(toml_config: TomlConfig):
    pass
