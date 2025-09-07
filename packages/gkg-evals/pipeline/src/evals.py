import subprocess
from pipeline.src.opencode import OpenCodeConfig
import os
import json
from dotenv import load_dotenv
from pipeline.src.constants import FIXTURES_METADATA_PATH, PATCHES_PATH, OPENCODE_AUTH_PATH, OPENCODE_CONFIG_PATH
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

    with open(OPENCODE_AUTH_PATH, "w") as f:
        auth_data = {
            "anthropic" : {
                "type": "api",
                "key": anthropic_api_key
            }
        }
        json.dump(auth_data, f)

def setup_opencode_config():
    config = OpenCodeConfig()
    with open(OPENCODE_CONFIG_PATH, "w") as f:
        f.write(config.to_json())

def opencode_run(fixture: FixtureMetadata) -> MultiSweBenchPatch:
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

    print(f"Running opencode for {fixture.org}/{fixture.repo}#{fixture.number}")
    print(f"Working directory: {fixture.worktree_path}")
    print(f"Command: opencode run '{user_prompt[:100]}...'")
    
    # Run opencode and capture output to see what's happening
    result = subprocess.run(
        ["opencode", "run", user_prompt], 
        cwd=fixture.worktree_path,
        capture_output=True,
        text=True
    )
    
    print(f"OpenCode exit code: {result.returncode}")
    
    if result.returncode != 0:
        print(f"WARNING: OpenCode failed with exit code {result.returncode}")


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

def run_evals():
    try:
        setup_opencode_auth()
        setup_opencode_config()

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

if __name__ == "__main__":
    run_evals()