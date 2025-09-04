import json
from collections import defaultdict
import subprocess
from pathlib import Path
from dataclasses import dataclass
import os
from concurrent.futures import ThreadPoolExecutor, as_completed
import threading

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
                data = json.loads(line)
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

def clone_repository(repo_key: str, base_path: Path) -> bool:
    """
    Clone a single repository.
    
    Args:
        repo_key: Repository in format "org/repo"
        base_path: Base directory for repositories
        
    Returns:
        True if successful, False otherwise
    """
    org, repo = repo_key.split('/')
    repo_path = base_path / org / repo
    
    if repo_path.exists():
        print(f"Repository already exists: {repo_key}")
        return True
    
    print(f"Cloning repository: {repo_key}")
    repo_url = f"https://github.com/{repo_key}.git"
    
    try:
        # Create parent directory
        repo_path.parent.mkdir(parents=True, exist_ok=True)
        
        # Clone the repository
        subprocess.run([
            "git", "clone", repo_url, str(repo_path)
        ], check=True, capture_output=True, text=True)
        
        # Fetch all branches and tags to ensure we have all commits
        subprocess.run([
            "git", "-C", str(repo_path), "fetch", "--all"
        ], check=True, capture_output=True, text=True)
        
        print(f"Successfully cloned and fetched: {repo_key}")
        return True
        
    except subprocess.CalledProcessError as e:
        print(f"Failed to clone {repo_key}: {e.stderr}")
        return False
    except Exception as e:
        print(f"Error cloning {repo_key}: {str(e)}")
        return False

def create_worktree(repo_key: str, fixture: FixtureMetadata, base_path: Path, lock: threading.Lock) -> bool:
    """
    Create a worktree for a specific fixture.
    
    Args:
        repo_key: Repository in format "org/repo"
        fixture: Fixture metadata
        base_path: Base directory for repositories
        lock: Thread lock for git operations
        
    Returns:
        True if successful, False otherwise
    """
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
        # Use lock to ensure git operations don't conflict
        with lock:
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

def checkout_repositories(fixtures_metadata: dict[str, list[FixtureMetadata]], base_dir="repos", max_workers=4):
    """
    Check out repositories using git worktrees with parallel processing.
    
    Args:
        fixtures_metadata: Dictionary with fixture names as keys and lists of FixtureMetadata as values
        base_dir: Base directory to store the repositories
        max_workers: Maximum number of threads for parallel processing
    """
    base_path = Path(base_dir)
    base_path.mkdir(exist_ok=True)
    
    # Collect all unique repositories
    all_repos = set()
    all_fixtures = []
    
    for fixture_name, fixture_list in fixtures_metadata.items():
        print(f"Processing fixture: {fixture_name}")
        
        for fixture in fixture_list:
            if fixture and fixture.org and fixture.repo:
                repo_key = f"{fixture.org}/{fixture.repo}"
                all_repos.add(repo_key)
                all_fixtures.append((repo_key, fixture))
    
    print(f"Found {len(all_repos)} unique repositories")
    print(f"Found {len(all_fixtures)} total fixtures to process")
    
    # Step 1: Clone all repositories in parallel
    print("Step 1: Cloning repositories...")
    with ThreadPoolExecutor(max_workers=max_workers) as executor:
        clone_futures = {
            executor.submit(clone_repository, repo_key, base_path): repo_key 
            for repo_key in all_repos
        }
        
        for future in as_completed(clone_futures):
            repo_key = clone_futures[future]
            try:
                success = future.result()
                if not success:
                    print(f"Skipping worktrees for failed repository: {repo_key}")
            except Exception as e:
                print(f"Exception cloning {repo_key}: {str(e)}")
    
    # Step 2: Create worktrees in parallel (with per-repo locking)
    print("Step 2: Creating worktrees...")
    repo_locks = {repo_key: threading.Lock() for repo_key in all_repos}
    
    with ThreadPoolExecutor(max_workers=max_workers) as executor:
        worktree_futures = {
            executor.submit(
                create_worktree, 
                repo_key, 
                fixture, 
                base_path, 
                repo_locks[repo_key]
            ): (repo_key, fixture) 
            for repo_key, fixture in all_fixtures
        }
        
        for future in as_completed(worktree_futures):
            repo_key, fixture = worktree_futures[future]
            try:
                success = future.result()
                if not success:
                    print(f"Failed to create worktree for {repo_key}:{fixture.sha[:8]}")
            except Exception as e:
                print(f"Exception creating worktree for {repo_key}:{fixture.sha[:8]}: {str(e)}")
    
    print("Checkout process completed!")

def cleanup_worktrees(base_dir="repos"):
    """
    Clean up all git worktrees in the specified directory.
    
    Args:
        base_dir: Base directory containing the repositories
    """
    base_path = Path(base_dir)
    if not base_path.exists():
        print(f"Directory {base_dir} does not exist")
        return
    
    for repo_path in base_path.iterdir():
        if repo_path.is_dir() and (repo_path / ".git").exists():
            print(f"Cleaning up worktrees for: {repo_path.name}")
            
            try:
                os.chdir(repo_path)
                
                # List all worktrees
                result = subprocess.run([
                    "git", "worktree", "list", "--porcelain"
                ], capture_output=True, text=True, check=True)
                
                # Parse worktree list and remove all except main
                lines = result.stdout.strip().split('\n')
                worktree_paths = []
                
                for line in lines:
                    if line.startswith('worktree '):
                        worktree_path = line.replace('worktree ', '')
                        # Don't remove the main repository
                        if worktree_path != str(repo_path):
                            worktree_paths.append(worktree_path)
                
                # Remove each worktree
                for worktree_path in worktree_paths:
                    try:
                        subprocess.run([
                            "git", "worktree", "remove", worktree_path
                        ], check=True, capture_output=True, text=True)
                        print(f"Removed worktree: {worktree_path}")
                    except subprocess.CalledProcessError as e:
                        print(f"Failed to remove worktree {worktree_path}: {e.stderr}")
                        
            except subprocess.CalledProcessError as e:
                print(f"Error listing worktrees for {repo_path.name}: {e.stderr}")
            except Exception as e:
                print(f"Error processing {repo_path.name}: {str(e)}")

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
    checkout_repositories(fixtures_metadata, max_workers=6)

    # test_opencode()

if __name__ == "__main__":
    print("Starting evals")
    main()