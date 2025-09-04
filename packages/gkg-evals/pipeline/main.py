import json
from collections import defaultdict
import subprocess
from pathlib import Path
from dataclasses import dataclass
import os
import shutil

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

    
def check_git_availability():
    """Check if git is available in the system."""
    try:
        subprocess.run(["git", "--version"], capture_output=True, check=True)
        return True
    except (subprocess.CalledProcessError, FileNotFoundError):
        return False

def checkout_repositories(fixtures_metadata: dict[str, list[FixtureMetadata]], base_dir="repos"):
    """
    Check out repositories using git worktrees based on fixtures metadata.
    
    Args:
        fixtures_metadata: Dictionary with fixture names as keys and lists of FixtureMetadata as values
        base_dir: Base directory to store the repositories
    """
    # Check if git is available
    if not check_git_availability():
        print("Error: git is not available in the system. Please install git.")
        return
    
    base_path = Path(base_dir)
    base_path.mkdir(exist_ok=True)
    
    for fixture_name, fixture_list in fixtures_metadata.items():
        print(f"Processing fixture: {fixture_name}")
        
        # Group by repository (org/repo combination)
        repos_by_key = defaultdict(list)
        for fixture in fixture_list:
            if fixture and fixture.org and fixture.repo:
                repo_key = f"{fixture.org}/{fixture.repo}"
                repos_by_key[repo_key].append(fixture)
        
        for repo_key, fixtures in repos_by_key.items():
            org, repo = repo_key.split('/')
            repo_path = base_path / org / repo
            
            # Clone the main repository if it doesn't exist
            if not repo_path.exists():
                print(f"Cloning repository: {repo_key}")
                repo_url = f"https://github.com/{repo_key}.git"
                
                try:
                    # Create parent directory
                    repo_path.parent.mkdir(parents=True, exist_ok=True)
                    
                    subprocess.run([
                        "git", "clone", repo_url, str(repo_path)
                    ], check=True, capture_output=True, text=True)
                    print(f"Successfully cloned {repo_key}")
                except subprocess.CalledProcessError as e:
                    print(f"Failed to clone {repo_key}: {e.stderr}")
                    continue
                except FileNotFoundError:
                    print(f"Git not found. Please install git.")
                    return
            
            # Create worktrees for each version
            for fixture in fixtures:
                # Create a unique worktree name
                worktree_name = f"{fixture.ref}_{fixture.sha[:8]}"
                worktree_path = repo_path / "worktrees" / worktree_name
                
                if worktree_path.exists():
                    print(f"Worktree already exists: {worktree_name}")
                    continue
                
                print(f"Creating worktree: {repo_key}/{worktree_name}")
                
                try:
                    # Ensure we're in the main repo directory
                    original_cwd = os.getcwd()
                    os.chdir(repo_path)
                    
                    # Fetch the specific commit if needed
                    subprocess.run([
                        "git", "fetch", "origin", fixture.sha
                    ], check=True, capture_output=True, text=True)
                    
                    # Create worktree directory
                    worktree_path.parent.mkdir(parents=True, exist_ok=True)
                    
                    # Create the worktree
                    subprocess.run([
                        "git", "worktree", "add", str(worktree_path), fixture.sha
                    ], check=True, capture_output=True, text=True)
                    
                    print(f"Successfully created worktree: {worktree_name}")
                    
                    # Return to original directory
                    os.chdir(original_cwd)
                    
                except subprocess.CalledProcessError as e:
                    print(f"Failed to create worktree {worktree_name}: {e.stderr}")
                    os.chdir(original_cwd)
                except Exception as e:
                    print(f"Error processing {worktree_name}: {str(e)}")
                    os.chdir(original_cwd)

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

def test_opencode(fixture):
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

if __name__ == "__main__":
    print("Starting evals")
    main()