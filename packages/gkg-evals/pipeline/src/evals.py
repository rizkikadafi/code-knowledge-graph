import json
from pipeline.src.constants import FIXTURES_METADATA_PATH, PATCHES_PATH, METRICS_PATH, FIXTURES_DIR_PATH
from pipeline.src.dtos import FixtureMetadata, OpencodeRunSessionData
from pipeline.src.opencode.opencode import Opencode
from pipeline.src.multiswebench import MultiSweBenchConfig, MultiSweBenchPatch, run_multiswebench

def run_evals():
    try:
        opencode = Opencode()
        
        patches: list[MultiSweBenchPatch] = []
        session_data: list[OpencodeRunSessionData] = []
        
        with open(FIXTURES_METADATA_PATH, "r") as f:
            fixtures_metadata = json.load(f)
        for fixture in fixtures_metadata:
            fixture = FixtureMetadata.from_dict(fixture)
            patch, _session_data = opencode.run(fixture)
            patches.append(patch)
            session_data.append(_session_data)
            break

        with open(PATCHES_PATH, "w") as f:
           for patch in patches:
               f.write(json.dumps(patch.to_dict()) + "\n")

        # with open(METRICS_PATH, "w") as f:
        #     for session in session_data:
        #         f.write(json.dumps(session.to_dict()) + "\n")

        run_multiswebench(MultiSweBenchConfig(
            patch_files=[PATCHES_PATH.absolute().__str__()],
            dataset_files=[fixture_file.absolute().__str__() for fixture_file in FIXTURES_DIR_PATH.glob("**/*.jsonl")]
        ))

        print("Evals completed successfully!")

    except Exception as e:
        print(e)

if __name__ == "__main__":
    run_evals()
