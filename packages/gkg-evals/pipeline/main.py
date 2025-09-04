import subprocess
from pathlib import Path

def main():
    ## get files from fixtures
    fixtures_path = Path("../fixtures")
    for file in fixtures_path.glob("**/*.json"):
        with open(file, "r") as f:
            print(file.name)

    # Test opencode availability
    subprocess.run(["npx", "opencode-ai", "--help"])


if __name__ == "__main__":
    main()