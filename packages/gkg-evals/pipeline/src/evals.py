import subprocess
from pipeline.src.opencode import OpenCodeConfig
import os
import json
from dotenv import load_dotenv
from pipeline.src.constants import FIXTURES_METADATA_PATH
from pipeline.src.utils import FixtureMetadata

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

def opencode_run(fixture: FixtureMetadata):
    config = OpenCodeConfig()

    for issue in fixture.resolved_issues:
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
        git_diff = subprocess.run(["git", "diff", "--cached"], cwd=fixture.worktree_path, capture_output=True)


if __name__ == "__main__":

    # 1. Actually generate the opencode.json file and store it at ~/.config/opencode/opencode.json
    # 1.1 Also populate the envs with the global .env file

    # 2. Trigger opencode run on the particular worktree + issue description (if applicable)

    try:
        test_opencode()
        setup_opencode_auth()

        # read in the fixtures metadata
        with open(FIXTURES_METADATA_PATH, "r") as f:
            fixtures_metadata = json.load(f)

        for fixture in fixtures_metadata:
            print(fixture)
            fixture = FixtureMetadata.from_dict(fixture)
            opencode_run(fixture)
    except Exception as e:
        print(e)