import json
from collections import defaultdict
import subprocess
from pathlib import Path

def get_fixtures_metadata():
    fixtures_metadata = defaultdict(list)
    for file in Path("").glob("**/*.jsonl"):
        with open(file, "r") as f:
            print(file.name)
            lines = f.readlines()
            for line in lines:
                data = json.loads(line).get("base")
                fixtures_metadata[file.name].append(data)

    return fixtures_metadata

    
def test_opencode(fixture):
    opencode_output = subprocess.run(["npx", "opencode-ai", "--help"], capture_output=True)
    print(opencode_output.stdout)

def main():
    # Test opencode availability
    for fixture in get_fixtures_metadata().items():
        print(fixture)

if __name__ == "__main__":
    print("Starting evals")
    main()