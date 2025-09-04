import orjson
from collections import defaultdict
import subprocess
from pathlib import Path
from dataclasses import dataclass
from concurrent.futures import ThreadPoolExecutor, as_completed
import threading

BASE_DIR = Path("repos")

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

def clone_repository(repo_key: str, base_path: Path = BASE_DIR) -> tuple[bool, Path]:
    org, repo = repo_key.split('/')
    repo_path = base_path / org / repo
    
    if repo_path.exists():
        print(f"Repository already exists: {repo_key}")
        return True, repo_path
    
    print(f"Cloning repository: {repo_key}")
    repo_url = f"https://github.com/{repo_key}.git"
    
    try:
        # Create parent directory
        repo_path.parent.mkdir(parents=True, exist_ok=True)
        
        # Clone the repository
        subprocess.run([
            "git", "clone", repo_url, str(repo_path)
        ], check=True, capture_output=True, text=True)
        return True, repo_path
    except subprocess.CalledProcessError as e:
        print(f"Failed to clone {repo_key}: {e.stderr}")
        return False, None
    except Exception as e:
        print(f"Error cloning {repo_key}: {str(e)}")
        return False, None

def create_worktree(repo_key: str, fixture: FixtureMetadata, base_path: Path) -> bool:
    org, repo = repo_key.split('/')
    repo_path = base_path / org / repo
    
    # Create a unique worktree name
    worktree_name = f"{fixture.ref}_{fixture.sha[:8]}"
    worktree_path = repo_path / "worktrees" / worktree_name
    
    if worktree_path.exists():
        print(f"Worktree already exists: {repo_key}/{worktree_name}")
        return True
    
    print(f"Creating worktree: {repo_key}/{worktree_name}")
    
    try:
        # Create worktree directory
        worktree_path.parent.mkdir(parents=True, exist_ok=True)
        
        # Try to create the worktree directly with the SHA
        result = subprocess.run([
            "git", "-C", str(repo_path), "worktree", "add", str(worktree_path), fixture.sha
        ], capture_output=True, text=True)
        
        if result.returncode != 0:
            # If direct SHA doesn't work, try fetching it first
            print(f"Fetching specific commit for {worktree_name}")
            subprocess.run([
                "git", "-C", str(repo_path), "fetch", "origin", fixture.sha
            ], check=True, capture_output=True, text=True)
            
            # Try creating worktree again
            subprocess.run([
                "git", "-C", str(repo_path), "worktree", "add", str(worktree_path), fixture.sha
            ], check=True, capture_output=True, text=True)
        
        print(f"Successfully created worktree: {repo_key}/{worktree_name}")
        return True
        
    except subprocess.CalledProcessError as e:
        print(f"Failed to create worktree {repo_key}/{worktree_name}: {e.stderr}")
        return False
    except Exception as e:
        print(f"Error processing {repo_key}/{worktree_name}: {str(e)}")
        return False

def checkout_repositories(file_to_fixtures: dict[str, list[FixtureMetadata]]):
    """
    Check out repositories using git worktrees with parallel processing.
    
    Args:
        fixtures_metadata: Dictionary with fixture names as keys and lists of FixtureMetadata as values
        max_workers: Maximum number of threads for parallel processing
    """
    BASE_DIR.mkdir(exist_ok=True)

    # Collect all unique repositories
    all_repos = set()
    for fixtures in file_to_fixtures.values():
        for fixture in fixtures:
            all_repos.add(f"{fixture.org}/{fixture.repo}")
    futures = {}
    with ThreadPoolExecutor(max_workers=4) as executor:
        for repo_key in all_repos:
            futures[executor.submit(clone_repository, repo_key)] = repo_key
        for future in as_completed(futures):
            repo_key = futures[future]
            success, repo_path = future.result()
            if success:
                print(f"Cloned repository: {repo_path}")
            else:
                print(f"Failed to clone repository: {repo_key}")
    
    # # Step 2: Create worktrees in parallel (with per-repo locking)
    # print("Step 2: Creating worktrees...")
    # repo_locks = {repo_key: threading.Lock() for repo_key in all_repos}
    
    # with ThreadPoolExecutor(max_workers=max_workers) as executor:
    #     worktree_futures = {
    #         executor.submit(
    #             create_worktree, 
    #             repo_key, 
    #             fixture, 
    #             base_path, 
    #             repo_locks[repo_key]
    #         ): (repo_key, fixture) 
    #         for repo_key, fixture in all_fixtures
    #     }
        
    #     for future in as_completed(worktree_futures):
    #         repo_key, fixture = worktree_futures[future]
    #         try:
    #             success = future.result()
    #             if not success:
    #                 print(f"Failed to create worktree for {repo_key}:{fixture.sha[:8]}")
    #         except Exception as e:
    #             print(f"Exception creating worktree for {repo_key}:{fixture.sha[:8]}: {str(e)}")
    
    print("Checkout process completed!")

def test_opencode():
    opencode_output = subprocess.run(["npx", "opencode-ai", "--help"], capture_output=True)
    print(opencode_output.stdout)

def main():
    # Get fixtures metadata
    fixtures_metadata = get_fixtures_metadata()
    
    # Print fixtures info (for debugging)
    for fixture in fixtures_metadata.items():
        print(fixture)
    
    # Check out repositories using git worktrees
    checkout_repositories(fixtures_metadata)

    # test_opencode()

if __name__ == "__main__":
    print("Starting evals")
    main()