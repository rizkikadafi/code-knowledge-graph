from dataclasses import dataclass
from collections import defaultdict
from pathlib import Path
import orjson

@dataclass
class FixtureMetadata:
    org: str
    repo: str
    label: str
    ref: str
    sha: str


def get_fixtures_metadata() -> dict[str, list[FixtureMetadata]]:
    fixtures_metadata = defaultdict(list)
    for file in Path("").glob("**/*.jsonl"):
        with open(file, "r") as f:
            print(file.name)
            lines = f.readlines()
            for line in lines:
                data = orjson.loads(line)
                base = data.get("base")
                fixtures_metadata[file.name].append(
                    FixtureMetadata(
                        org=data.get("org"),
                        repo=data.get("repo"),
                        label=base.get("label"),
                        ref=base.get("ref"),
                        sha=base.get("sha")
                    )
                )
    return fixtures_metadata
