from dataclasses import dataclass, field
from collections import defaultdict
from pathlib import Path
import orjson


@dataclass
class FixtureIssue:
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
class FixtureMetadata:
    org: str
    repo: str
    number: int
    label: str
    ref: str
    sha: str
    worktree_path: Path = field(default_factory=lambda: None)
    resolved_issues: list[FixtureIssue] = field(default_factory=lambda: [])

    def add_worktree_path(self, worktree_path: Path):
        self.worktree_path = worktree_path

    def to_dict(self):
        return {
            "org": self.org,
            "repo": self.repo,
            "number": self.number,
            "label": self.label,
            "ref": self.ref,
            "sha": self.sha,
            "worktree_path": str(self.worktree_path.absolute())
            if self.worktree_path
            else None,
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
            worktree_path=Path(d.get("worktree_path")) if d.get("worktree_path") else None,
            resolved_issues=[FixtureIssue.from_dict(issue) for issue in d.get("resolved_issues", [])]
        )


def get_fixtures_metadata() -> dict[str, list[FixtureMetadata]]:
    fixtures_metadata = defaultdict(list)
    for file in Path("").glob("**/*.jsonl"):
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
                        FixtureIssue(
                            number=resolved_issue_raw.get("number"),
                            title=resolved_issue_raw.get("title"),
                            body=resolved_issue_raw.get("body"),
                        )
                    )

                fixtures_metadata[file.name].append(
                    FixtureMetadata(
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
class MultiSweBenchPatch:
    org: str
    repo: str
    number: int
    patch: str

    def to_dict(self):
        return {"org": self.org, "repo": self.repo, "number": self.number, "patch": self.patch}

    @classmethod
    def from_dict(cls, d: dict):
        return cls(
            org=d.get("org"),
            repo=d.get("repo"),
            number=d.get("number"),
            patch=d.get("patch")
        )