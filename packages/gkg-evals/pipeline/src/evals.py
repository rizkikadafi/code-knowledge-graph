import json
from pipeline.src.constants import FIXTURES_METADATA_PATH, PATCHES_PATH
from pipeline.src.utils import FixtureMetadata
from pipeline.src.opencode import Opencode

def run_evals():
    try:
        opencode = Opencode()

        # read in the fixtures metadata
        with open(FIXTURES_METADATA_PATH, "r") as f:
            fixtures_metadata = json.load(f)

        patches = []
        for fixture in fixtures_metadata:
            fixture = FixtureMetadata.from_dict(fixture)
            patch = opencode.run(fixture)
            patches.append(patch)
            break

        with open(PATCHES_PATH, "w") as f:
           for patch in patches:
               f.write(json.dumps(patch.to_dict()) + "\n")
    except Exception as e:
        print(e)

if __name__ == "__main__":
    run_evals()
