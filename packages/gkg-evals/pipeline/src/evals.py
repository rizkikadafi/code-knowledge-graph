import json
from pipeline.src.constants import FIXTURES_METADATA_PATH, PATCHES_PATH, METRICS_PATH
from pipeline.src.dtos import FixtureMetadata, OpencodeRunMetrics, MultiSweBenchPatch
from pipeline.src.opencode.opencode import Opencode


def run_evals():
    try:
        opencode = Opencode()

        # read in the fixtures metadata
        with open(FIXTURES_METADATA_PATH, "r") as f:
            fixtures_metadata = json.load(f)

        patches: list[MultiSweBenchPatch] = []
        metrics_list: list[OpencodeRunMetrics] = []

        for fixture in fixtures_metadata:
            fixture = FixtureMetadata.from_dict(fixture)
            patch, metrics = opencode.run(fixture)
            patches.append(patch)
            metrics_list.append(metrics)
            break

        with open(PATCHES_PATH, "w") as f:
           for patch in patches:
               f.write(json.dumps(patch.to_dict()) + "\n")

        with open(METRICS_PATH, "w") as f:
            for metrics in metrics_list:
                f.write(json.dumps(metrics.to_dict(), indent=4) + "\n")   

        print("Evals completed successfully!")

    except Exception as e:
        print(e)

if __name__ == "__main__":
    run_evals()