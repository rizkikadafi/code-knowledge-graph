import subprocess
from pipeline.src.opencode import OpenCodeConfig
import os

from dotenv import load_dotenv

load_dotenv()

ANTHROPIC_API_KEY = os.getenv("ANTHROPIC_API_KEY")

if ANTHROPIC_API_KEY is None:
    raise ValueError("ANTHROPIC_API_KEY is not set")

LOCAL = os.getenv("LOCAL")


def test_opencode():
    if LOCAL:
        opencode_output = subprocess.run(["opencode", "--help"], capture_output=True)
    else:
        opencode_output = subprocess.run(
            ["npx", "opencode-ai", "--help"], capture_output=True
        )
    print(opencode_output.stderr.decode("utf-8"))
    print(opencode_output.stdout.decode("utf-8"))


if __name__ == "__main__":
    print("Evals")
    test_opencode()

    ## TODOS:

    # 1. Actually generate the opencode.json file and store it at ~/.config/opencode/opencode.json
    # 1.1 Also populate the envs with the global .env file

    # 2. Trigger opencode run on the particular worktree + issue description (if applicable)
