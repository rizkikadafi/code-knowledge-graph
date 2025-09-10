import json

from constants import PATCHES_PATH, FIXTURES_DIR_PATH, FIXTURES_METADATA_PATH
from harness.multiswebench import MultiSweBenchConfig, run_multiswebench
from download import remove_worktrees
from harness.multiswebench import MultiSweBenchFixtureMetadata

def run_evals(toml_config: dict):
    try:
        # load fixtures metadata + remove worktrees
        with open(FIXTURES_METADATA_PATH, "r") as f:
            fixtures_md = json.load(f)
        fixtures = [MultiSweBenchFixtureMetadata.from_dict(fixtures_md) for fixtures_md in fixtures_md]
        remove_worktrees(fixtures)


        patch_files = [PATCHES_PATH.absolute().resolve().__str__()]
        print("patch_files:")
        for pf in patch_files:
            print(pf)

        dataset_files = [fixture_file.absolute().resolve().__str__() for fixture_file in FIXTURES_DIR_PATH.glob("**/*.jsonl")]
        print("dataset_files:")
        for df in dataset_files:
            print(df)

        run_multiswebench(MultiSweBenchConfig(
            patch_files=patch_files,
            dataset_files=dataset_files,
            force_build=toml_config.get("multiswebench", {}).get("force_build", False)
        ))
        print("Evals completed successfully!")
    except Exception as e:
        print(e)
