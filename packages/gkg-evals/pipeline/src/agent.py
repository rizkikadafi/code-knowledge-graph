import json
from constants import FIXTURES_METADATA_PATH, PATCHES_PATH, METRICS_PATH
from dtos import FixtureMetadata, OpencodeRunSessionData
from opencode.opencode import Opencode
from multiswebench import MultiSweBenchPatch

def run_agent():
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

        with open(METRICS_PATH, "w") as f:
            for session in session_data:
                f.write(json.dumps(dict(session)) + "\n")

        print("Agent ran successfully!")

    except Exception as e:
        print(e)
