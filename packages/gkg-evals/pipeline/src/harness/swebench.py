from dataclasses import dataclass, field
from typing import List
import subprocess
import json
import sys
from pathlib import Path
from collections import defaultdict
import orjson

from constants import SWEBENCH_LOCATION, SWEBENCH_PATCHES_PATH, SWEBENCH_FIXTURES_DIR_PATH

@dataclass
class SweBenchFixtureIssue:
    number: int
    title: str
    body: str

    def to_dict(self):
        return {"number": self.number, "title": self.title, "body": self.body}

    @classmethod
    def from_dict(cls, d: dict):
        return cls(
            number=d.get("number"),
            title=d.get("title"),
            body=d.get("body")
        )


@dataclass
class SweBenchFixtureMetadata:
    org: str
    repo: str
    number: int
    label: str
    ref: str
    sha: str
    repo_path: Path = field(default_factory=lambda: None)
    worktree_path: Path = field(default_factory=lambda: None)
    resolved_issues: list[SweBenchFixtureIssue] = field(default_factory=lambda: [])

    def add_worktree_path(self, worktree_path: Path):
        self.worktree_path = worktree_path

    def add_repo_path(self, repo_path: Path):
        self.repo_path = repo_path

    def to_dict(self):
        return {
            "org": self.org,
            "repo": self.repo,
            "number": self.number,
            "label": self.label,
            "ref": self.ref,
            "sha": self.sha,
            "repo_path": str(self.repo_path.absolute()) if self.repo_path else None,
            "worktree_path": str(self.worktree_path.absolute()) if self.worktree_path else None,
            "resolved_issues": [issue.to_dict() for issue in self.resolved_issues],
        }

    @classmethod
    def from_dict(cls, d: dict):
        return cls(
            org=d.get("org"),
            repo=d.get("repo"),
            number=d.get("number"),
            label=d.get("label"),
            ref=d.get("ref"),
            sha=d.get("sha"),
            repo_path=Path(d.get("repo_path")) if d.get("repo_path") else None,
            worktree_path=Path(d.get("worktree_path")) if d.get("worktree_path") else None,
            resolved_issues=[SweBenchFixtureIssue.from_dict(issue) for issue in d.get("resolved_issues", [])]
        )

def get_fixtures_metadata() -> dict[str, list[SweBenchFixtureIssue]]:
    fixtures_metadata = defaultdict(list)
    for file in SWEBENCH_FIXTURES_DIR_PATH.glob("**/*.jsonl"):
        with open(file, "r") as f:
            print(file.name)
            lines = f.readlines()
            for line in lines:
                data = orjson.loads(line)
                base = data.get("base")
                resolved_issues_raw = data.get("resolved_issues", [])
                resolved_issues = []
                for resolved_issue_raw in resolved_issues_raw:
                    resolved_issues.append(
                        SweBenchFixtureIssue(
                            number=resolved_issue_raw.get("number"),
                            title=resolved_issue_raw.get("title"),
                            body=resolved_issue_raw.get("body"),
                        )
                    )

                fixtures_metadata[file.name].append(
                    SweBenchFixtureMetadata(
                        org=data.get("org"),
                        repo=data.get("repo"),
                        number=data.get("number"),
                        label=base.get("label"),
                        ref=base.get("ref"),
                        sha=base.get("sha"),
                        resolved_issues=resolved_issues,
                    )
                )
    return fixtures_metadata


@dataclass
class SweBenchPatch:
    org: str
    repo: str
    number: int
    fix_patch: str

    def to_dict(self):
        return {"org": self.org, "repo": self.repo, "number": self.number, "fix_patch": self.fix_patch}

    @classmethod
    def from_dict(cls, d: dict):
        return cls(
            org=d.get("org"),
            repo=d.get("repo"),
            number=d.get("number"),
            fix_patch=d.get("fix_patch")
        )

# {
#   "instance_id": "repo_owner__repo_name-issue_number",
#   "model_name_or_path": "your-model-name",
#   "model_patch": "the patch content as a string"
# }

dede

def run_swebench():
    # python -m swebench.harness.run_evaluation \
    # --dataset_name princeton-nlp/SWE-bench_Lite \
    # --predictions_path <path_to_predictions> \
    # --max_workers 8 \
    # --run_id my_evaluation_run
    cwd = SWEBENCH_LOCATION.absolute().resolve().__str__()
    subprocess.run([sys.executable, "-m", "swebench.harness.run_evaluation", "--dataset_name", "princeton-nlp/SWE-bench_Lite", "--predictions_path", SWEBENCH_PATCHES_PATH, "--max_workers", "8", "--run_id", "my_evaluation_run"], cwd=cwd)
