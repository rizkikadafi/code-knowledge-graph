import json
from concurrent.futures import ThreadPoolExecutor, as_completed
from constants import FIXTURES_METADATA_PATH, PATCHES_PATH, METRICS_PATH
from harness.multiswebench import MultiSweBenchFixtureMetadata
from opencode.models import OpencodeRunSessionData
from opencode.opencode import Opencode
from harness.multiswebench import MultiSweBenchPatch
from download import create_worktree
from random import shuffle

BATCH_SIZE = 15
LOGS_STDOUT = BATCH_SIZE == 1

def process_fixture(opencode: Opencode, fixture: MultiSweBenchFixtureMetadata, index: int) -> tuple[MultiSweBenchPatch, OpencodeRunSessionData, Exception]:
    """Process a single fixture and return the results."""
    try:
        print(f"Processing fixture {index + 1}: {fixture.org}/{fixture.repo}#{fixture.number}")
        patch, session_data = opencode.run(fixture)
        print(f"Completed fixture {index + 1}: {fixture.org}/{fixture.repo}#{fixture.number}")
        return patch, session_data, None
    except Exception as e:
        print(f"Error processing fixture {index + 1} ({fixture.org}/{fixture.repo}#{fixture.number}): {e}")
        return None, None, e

def run_agent():
    try:
        opencode = Opencode(logs_stdout=LOGS_STDOUT)
        
        patches: list[MultiSweBenchPatch] = []
        session_data: list[OpencodeRunSessionData] = []
        
        with open(FIXTURES_METADATA_PATH, "r") as f:
            fixtures_metadata = json.load(f)
        
        fixtures = [MultiSweBenchFixtureMetadata.from_dict(fixture) for fixture in fixtures_metadata]
        total_fixtures = len(fixtures)
        fixtures = [f for f in fixtures if f.org != "alibaba"]
        shuffle(fixtures)
        print(f"Total fixtures to process: {total_fixtures}")

        # In case you are re-running this after the evals phase:
        for fixture in fixtures:
            success, worktree_path = create_worktree(fixture)
            if success:
                print(f"Created worktree: {worktree_path}")
                fixture.add_worktree_path(worktree_path)
                repo_path = worktree_path.parent.parent
                fixture.add_repo_path(repo_path)
        
        # Process fixtures in batches of 10
        batch_size = BATCH_SIZE
        for batch_start in range(0, total_fixtures, batch_size):
            batch_end = min(batch_start + batch_size, total_fixtures)
            batch_fixtures = fixtures[batch_start:batch_end]
            
            print(f"Processing batch {batch_start // batch_size + 1}: fixtures {batch_start + 1}-{batch_end}")
            
            # Use ThreadPoolExecutor to run the batch concurrently
            with ThreadPoolExecutor(max_workers=batch_size) as executor:
                # Submit all fixtures in the current batch
                future_to_fixture = {
                    executor.submit(process_fixture, opencode, fixture, batch_start + i): (fixture, batch_start + i)
                    for i, fixture in enumerate(batch_fixtures)
                }
                
                # Collect results as they complete
                for future in as_completed(future_to_fixture):
                    fixture, index = future_to_fixture[future]
                    patch, _session_data, error = future.result()
                    
                    if error is None and patch is not None:
                        print(f"Successfully completed patch for {fixture.org}/{fixture.repo}#{fixture.number}")
                        patches.append(patch)
                        session_data.append(_session_data)
                    else:
                        print(f"Skipping fixture {index + 1} due to error: {error}")
            
            print(f"Completed batch {batch_start // batch_size + 1}")
            break
        
        print(f"Successfully processed {len(patches)} out of {total_fixtures} fixtures")

        with open(PATCHES_PATH, "w") as f:
           for patch in patches:
               f.write(json.dumps(patch.to_dict()) + "\n")

        with open(METRICS_PATH, "w") as f:
            for session in session_data:
                f.write(json.dumps(dict(session)) + "\n")

        print("Agent ran successfully!")

    except Exception as e:
        print(e)
