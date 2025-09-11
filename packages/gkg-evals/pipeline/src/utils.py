from concurrent.futures import ThreadPoolExecutor, as_completed 

def run_threaded(func, items: list, max_workers: int = 10):
    with ThreadPoolExecutor(max_workers=max_workers) as executor:
        futures = {executor.submit(func, item): item for item in items}
        for future in as_completed(futures):
            item = futures[future]
            future.result()