import subprocess
from pipeline.src.opencode import OpenCodeConfig
import os
import json
from dotenv import load_dotenv
from pipeline.src.constants import FIXTURES_METADATA_PATH, PATCHES_PATH
from pipeline.src.utils import FixtureMetadata, MultiSweBenchPatch

load_dotenv()

LOCAL = os.getenv("LOCAL") == "1"

def test_opencode():
    if LOCAL:
        opencode_output = subprocess.run(["opencode", "--help"], capture_output=True)
    else:
        opencode_output = subprocess.run(
            ["npx", "opencode-ai", "--help"], capture_output=True
        )
    print(opencode_output.stderr.decode("utf-8"))
    print(opencode_output.stdout.decode("utf-8"))

def setup_opencode_auth():
    anthropic_api_key = os.getenv("ANTHROPIC_API_KEY")
    if anthropic_api_key is None:
        raise ValueError("anthropic_api_key is not set")

    with open(os.path.expanduser("~/.local/share/opencode/auth.json"), "r") as f:
        auth_data = json.load(f)
    auth_data["anthropic_api_key"] = anthropic_api_key
    with open(os.path.expanduser("~/.local/share/opencode/auth.json"), "w") as f:
        json.dump(auth_data, f)

def opencode_run(fixture: FixtureMetadata) -> MultiSweBenchPatch:
    config = OpenCodeConfig()
    if len(fixture.resolved_issues) == 0:
        raise ValueError("No issues to fix")
    issue = fixture.resolved_issues[0]

    user_prompt = """
    Fix the following Github issue for the codebase:
    <issue>
    <title>
    {issue.title}
    </title>
    <description>
    {issue.body}
    </issue>
    """.format(issue=issue)

    # write config to the worktree directory
    with open(os.path.join(fixture.worktree_path, "opencode.json"), "w") as f:
        f.write(config.to_json())

    subprocess.run(["opencode", "run", user_prompt], cwd=fixture.worktree_path)

    # get git diff from the worktree directory
    git_diff = subprocess.run(["git", "diff", "HEAD"], cwd=fixture.worktree_path, capture_output=True)

    if git_diff.returncode != 0:
        raise ValueError("Failed to get git diff")

    # Then rollback the changes (both modified and new files)
    subprocess.run(["git", "restore", "."], cwd=fixture.worktree_path)
    subprocess.run(["git", "clean", "-fd"], cwd=fixture.worktree_path)

    return MultiSweBenchPatch(
        org=fixture.org,
        repo=fixture.repo,
        number=fixture.number,
        patch=git_diff.stdout.decode("utf-8")
    )

if __name__ == "__main__":
    try:
        setup_opencode_auth()

        # read in the fixtures metadata
        with open(FIXTURES_METADATA_PATH, "r") as f:
            fixtures_metadata = json.load(f)

        patches = []
        for fixture in fixtures_metadata:
            fixture = FixtureMetadata.from_dict(fixture)
            patch = opencode_run(fixture)
            patches.append(patch)
            break

        with open(PATCHES_PATH, "w") as f:
           for patch in patches:
               f.write(json.dumps(patch.to_dict()) + "\n")

    except Exception as e:
        print(e)