import subprocess
from pathlib import Path
from concurrent.futures import ThreadPoolExecutor, as_completed
import json

from constants import BASE_DIR, FIXTURES_METADATA_PATH, FIXTURES_DIR_PATH
from harness.multiswebench import MultiSweBenchFixtureMetadata, get_fixtures_metadata

def clone_fixtures():
    FIXTURES_DIR_PATH.mkdir(parents=True, exist_ok=True)


def clone_repository(repo_key: str, base_path: Path = BASE_DIR) -> tuple[bool, Path]:
    org, repo = repo_key.split("/")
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
        subprocess.run(
            ["git", "clone", repo_url, str(repo_path)],
            check=True,
            capture_output=True,
            text=True,
        )
        return True, repo_path
    except subprocess.CalledProcessError as e:
        print(f"Failed to clone {repo_key}: {e.stderr}")
        return False, None
    except Exception as e:
        print(f"Error cloning {repo_key}: {str(e)}")
        return False, None


def create_worktree(fixture: MultiSweBenchFixtureMetadata) -> tuple[bool, Path]:
    org, repo = fixture.org, fixture.repo
    repo_path = BASE_DIR / org / repo
    repo_key = f"{fixture.org}/{fixture.repo}"

    # Create a unique worktree name
    worktree_name = f"{fixture.ref}_{fixture.sha[:8]}"
    worktree_path = repo_path / "worktrees" / worktree_name

    if worktree_path.exists():
        print(f"Worktree already exists: {repo_key}/{worktree_name}")
        return True, worktree_path

    print(f"Creating worktree: {repo_key}/{worktree_name}")

    try:
        # Create worktree directory parent
        worktree_path.parent.mkdir(parents=True, exist_ok=True)

        # Use absolute paths to avoid any relative path issues
        abs_repo_path = str(repo_path.resolve())
        abs_worktree_path = str(worktree_path.resolve())

        # Try to create the worktree directly with the SHA
        result = subprocess.run(
            [
                "git",
                "-C",
                abs_repo_path,
                "worktree",
                "add",
                abs_worktree_path,
                fixture.sha,
            ],
            capture_output=True,
            text=True,
        )

        if result.returncode != 0:
            # If direct SHA doesn't work, try fetching it first
            print(f"Fetching specific commit for {worktree_name}")
            subprocess.run(
                ["git", "-C", abs_repo_path, "fetch", "origin", fixture.sha],
                check=True,
                capture_output=True,
                text=True,
            )

            # Try creating worktree again
            subprocess.run(
                [
                    "git",
                    "-C",
                    abs_repo_path,
                    "worktree",
                    "add",
                    abs_worktree_path,
                    fixture.sha,
                ],
                check=True,
                capture_output=True,
                text=True,
            )

        print(f"Successfully created worktree: {repo_key}/{worktree_name}")
        return True, worktree_path

    except subprocess.CalledProcessError as e:
        print(f"Failed to create worktree {repo_key}/{worktree_name}: {e.stderr}")
        return False, None
    except Exception as e:
        print(f"Error processing {repo_key}/{worktree_name}: {str(e)}")
        return False, None


def checkout_repositories(
    file_to_fixtures: dict[str, list[MultiSweBenchFixtureMetadata]],
) -> list[MultiSweBenchFixtureMetadata]:
    """
    Check out repositories using git worktrees with parallel processing.

    Args:
        fixtures_metadata: Dictionary with fixture names as keys and lists of FixtureMetadata as values
        max_workers: Maximum number of threads for parallel processing
    """
    BASE_DIR.mkdir(parents=True, exist_ok=True)

    # Collect and clone all unique repositories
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

    all_fixtures = [
        fixture for fixtures in file_to_fixtures.values() for fixture in fixtures
    ]
    for fixture in all_fixtures:
        success, worktree_path = create_worktree(fixture)
        if success:
            print(f"Created worktree: {worktree_path}")
            fixture.add_worktree_path(worktree_path)
            repo_path = worktree_path.parent.parent
            fixture.add_repo_path(repo_path)
        else:
            print(
                f"Failed to create worktree: {fixture.org}/{fixture.repo}/{fixture.sha[:8]}"
            )

    return all_fixtures


def remove_worktrees(fixtures: list[MultiSweBenchFixtureMetadata]):
    """
    Remove git worktrees for the given fixtures.
    
    Args:
        fixtures: List of FixtureMetadata objects containing worktree paths to remove
    """
    for fixture in fixtures:
        if not fixture.worktree_path or not fixture.repo_path:
            print(f"Skipping {fixture.org}/{fixture.repo}: missing path information")
            continue
            
        if not fixture.worktree_path.exists():
            print(f"Worktree already removed: {fixture.worktree_path}")
            continue
            
        repo_key = f"{fixture.org}/{fixture.repo}"
        worktree_name = fixture.worktree_path.name
        
        print(f"Removing worktree: {repo_key}/{worktree_name}")
        
        try:
            # Use absolute paths to avoid any relative path issues
            abs_repo_path = str(fixture.repo_path.resolve())
            abs_worktree_path = str(fixture.worktree_path.resolve())
            
            # Remove the worktree using git
            subprocess.run(
                [
                    "git",
                    "-C",
                    abs_repo_path,
                    "worktree",
                    "remove",
                    "--force",  # Force removal even if worktree is dirty
                    abs_worktree_path,
                ],
                check=True,
                capture_output=True,
                text=True,
            )
            
            print(f"Successfully removed worktree: {repo_key}/{worktree_name}")
            
        except subprocess.CalledProcessError as e:
            print(f"Failed to remove worktree {repo_key}/{worktree_name}: {e.stderr}")
            # Try to manually clean up the directory if git command fails
            try:
                import shutil
                if fixture.worktree_path.exists():
                    shutil.rmtree(fixture.worktree_path)
                    print(f"Manually removed worktree directory: {fixture.worktree_path}")
            except Exception as cleanup_error:
                print(f"Failed to manually clean up {fixture.worktree_path}: {cleanup_error}")
                
        except Exception as e:
            print(f"Error removing worktree {repo_key}/{worktree_name}: {str(e)}")
    
    print("Worktree removal completed")


def main():
    # Get fixtures metadata
    fixtures_metadata = get_fixtures_metadata()

    # Check out repositories using git worktrees
    fixtures = checkout_repositories(fixtures_metadata)

    # Dump to file
    with open(FIXTURES_METADATA_PATH, "w") as f:
        json.dump([fx.to_dict() for fx in fixtures], f, indent=4)
