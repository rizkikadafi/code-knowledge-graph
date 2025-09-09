from constants import PATCHES_PATH, FIXTURES_DIR_PATH
from multiswebench import MultiSweBenchConfig, run_multiswebench

def run_evals():
    try:
        run_multiswebench(MultiSweBenchConfig(
            patch_files=[PATCHES_PATH.absolute().__str__()],
            dataset_files=[fixture_file.absolute().__str__() for fixture_file in FIXTURES_DIR_PATH.glob("**/*.jsonl")]
        ))
        print("Evals completed successfully!")
    except Exception as e:
        print(e)
