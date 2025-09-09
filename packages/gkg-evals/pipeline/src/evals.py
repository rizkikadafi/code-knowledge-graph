import json
from pipeline.src.constants import FIXTURES_METADATA_PATH, PATCHES_PATH, METRICS_PATH
from pipeline.src.dtos import FixtureMetadata, OpencodeRunSessionData, MultiSweBenchPatch
from pipeline.src.opencode.opencode import Opencode


def run_evals():
    try:
        opencode = Opencode()

        # read in the fixtures metadata
        with open(FIXTURES_METADATA_PATH, "r") as f:
            fixtures_metadata = json.load(f)

        patches: list[MultiSweBenchPatch] = []
        session_data: list[OpencodeRunSessionData] = []

        for fixture in fixtures_metadata:
            fixture = FixtureMetadata.from_dict(fixture)
            patch, session_data = opencode.run(fixture)
            patches.append(patch)
            session_data.append(session_data)
            break

        with open(PATCHES_PATH, "w") as f:
           for patch in patches:
               f.write(json.dumps(patch.to_dict()) + "\n")

        with open(METRICS_PATH, "w") as f:
            for session in session_data:
                f.write(json.dumps(session.to_dict(), indent=4) + "\n")   

        print("Evals completed successfully!")

    except Exception as e:
        print(e)

if __name__ == "__main__":
    run_evals()