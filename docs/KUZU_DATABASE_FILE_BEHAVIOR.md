# Kuzu Database File Behavior Analysis

## Executive Summary

**⚠️ CRITICAL FINDING**: Swapping out Kuzu database files while connections are open will cause **data corruption, crashes, and undefined behavior**. The webserver and indexer **MUST NOT** share the same database file simultaneously.

## Architecture Overview

### How Kuzu Manages Database Files

1. **Database Instance** (`kuzu::main::Database`)
   - Created with a specific database path (e.g., `/path/to/database.kz`)
   - Opens and memory-maps database files during initialization
   - Maintains in-memory structures tied to the physical files

2. **Virtual Memory Regions** (`VMRegion`)
   - Uses `mmap()` (Unix) or `VirtualAlloc()` (Windows) to create private anonymous mappings
   - These mappings are **MAP_PRIVATE** and **MAP_ANONYMOUS**
   - Not directly tied to the database files, but used as a buffer pool

3. **Storage Manager** (`StorageManager`)
   - Manages actual database file I/O
   - Maintains file handles to the database files
   - Coordinates WAL (Write-Ahead Log) for transactions

4. **Buffer Manager** (`BufferManager`)
   - Manages page-level caching
   - Reads from disk into memory-mapped regions
   - Writes dirty pages back to disk

## What Happens When Files Are Swapped?

### Scenario: Indexer Replaces Database While Webserver is Running

```
Time 0: Webserver opens /data/graph.kz
  - Database instance created
  - File handles opened to graph.kz, .wal, metadata files
  - Pages cached in buffer pool
  - Catalog loaded into memory

Time 1: Indexer builds new graph.kz
  - Creates new database in temporary location
  - Replaces /data/graph.kz atomically (mv temp.kz graph.kz)

Time 2: Webserver continues operating
  ⚠️ PROBLEM: Multiple issues occur:
```

### Issues That WILL Occur:

1. **File Handle Staleness**
   - Webserver's file handles still point to the OLD inode
   - On Unix systems, the old file persists until all handles are closed
   - Webserver continues reading/writing to a "ghost" file
   - New queries see old data indefinitely

2. **Metadata Corruption**
   - Catalog (schema) is loaded into memory at startup
   - New database has different schema/table IDs
   - Webserver's in-memory catalog is now invalid
   - Queries will fail with "table not found" or segfault

3. **Buffer Pool Corruption**
   - Buffer pool has cached pages from old database
   - Page IDs in cache don't match new database structure
   - Reading "page 42" from new file returns different data
   - Results in corrupted query results or crashes

4. **WAL Inconsistency**
   - Webserver's WAL is for the old database
   - New database has its own WAL
   - Transaction state is completely inconsistent
   - Data loss is guaranteed

5. **No Automatic Reload**
   - Kuzu does NOT monitor file changes
   - No inotify/FSEvents watching
   - No automatic invalidation of connections
   - The Database object NEVER realizes files changed

## Source Code Evidence

### Database Constructor (database.cpp:86-138)

```cpp
Database::Database(std::string_view databasePath, SystemConfig systemConfig,
    construct_bm_func_t constructBMFunc)
    : dbConfig(systemConfig) {
    initMembers(databasePath, constructBMFunc);
}

void Database::initMembers(std::string_view dbPath, construct_bm_func_t initBmFunc) {
    databasePath = StorageUtils::expandPath(&clientContext, dbPathStr);
    vfs = std::make_unique<VirtualFileSystem>(databasePath);

    bufferManager = initBmFunc(*this);
    memoryManager = std::make_unique<MemoryManager>(bufferManager.get(), vfs.get());

    catalog = std::make_unique<Catalog>();
    storageManager = std::make_unique<StorageManager>(databasePath, dbConfig.readOnly,
        dbConfig.enableChecksums, *memoryManager, dbConfig.enableCompression, vfs.get());
    transactionManager = std::make_unique<TransactionManager>(storageManager->getWAL());

    // Opens files and loads schema
    StorageManager::recover(clientContext, dbConfig.throwOnWalReplayFailure,
        dbConfig.enableChecksums);
}
```

**Key Points:**
- File handles opened during initialization
- Catalog loaded into memory (not re-read)
- No file watching mechanism
- Recovery happens only at startup

### VMRegion Memory Mapping (vm_region.cpp:39-44)

```cpp
region = static_cast<uint8_t*>(mmap(NULL, getMaxRegionSize(), PROT_READ | PROT_WRITE,
    MAP_PRIVATE | MAP_ANONYMOUS | MAP_NORESERVE, -1 /* fd */, 0 /* offset */));
```

**Key Points:**
- `MAP_PRIVATE | MAP_ANONYMOUS` means NOT backed by a file
- Used as a buffer pool, not direct file mapping
- Pages are explicitly read from disk files
- No automatic update when disk files change

### Our Rust Wrapper (database.rs:34-74)

```rust
pub fn get_or_create_database(
    &self,
    database_path: &str,
    config: Option<DatabaseConfig>,
) -> Option<Arc<Database>> {
    let mut databases_guard = self.databases.lock().unwrap();

    if databases_guard.contains_key(database_path) {
        return Some(databases_guard.get(database_path).unwrap().clone());
    }

    let database = Database::new(database_path, SystemConfig::default());
    let database_arc = Arc::new(database.unwrap());
    databases_guard.insert(database_path.to_string(), database_arc.clone());
    Some(database_arc)
}
```

**Key Points:**
- Caches Database instances by path
- Reuses existing Database for same path
- No invalidation when file changes
- No detection of file modifications

## Recommended Solutions

### ✅ Solution 1: Separate Database Files (RECOMMENDED)

**Use different database paths for indexer and webserver:**

```bash
# Indexer writes to:
/data/graphs/namespace_indexing.kz

# Webserver reads from:
/data/graphs/namespace_serving.kz

# After indexing completes:
cp /data/graphs/namespace_indexing.kz /data/graphs/namespace_serving.kz
# Then restart webserver OR force database reload
```

**Pros:**
- Simple and safe
- No risk of corruption
- Clear separation of concerns

**Cons:**
- Requires restart or reload mechanism
- Double disk space during copy

### ✅ Solution 2: Reload Database on Demand

**Add a reload API endpoint to webserver:**

```rust
// In http-server-deployed
impl KuzuDatabase {
    pub fn reload_database(&self, database_path: &str) {
        // Drop the old database instance
        self.drop_database(database_path);

        // Next query will create fresh instance
        // This picks up the new files
    }
}

// Expose via REST API
POST /api/v1/admin/reload-database
{
    "database_path": "/data/graphs/namespace_serving.kz"
}
```

**Implementation Steps:**
1. Indexer builds new database to temp location
2. Atomically replace serving database file
3. Call reload API endpoint
4. Webserver drops old Database instance
5. Next query creates fresh Database with new files

**Pros:**
- Atomic cutover
- No downtime
- Clear control

**Cons:**
- Brief query delay during reload
- Requires coordination

### ✅ Solution 3: Version-Based Serving

**Use versioned database files:**

```
/data/graphs/namespace_v1.kz  <- Current
/data/graphs/namespace_v2.kz  <- Being built
/data/graphs/namespace_current.kz -> symlink to v1
```

**Process:**
1. Indexer builds `namespace_v2.kz`
2. Update symlink: `ln -sf namespace_v2.kz namespace_current.kz`
3. Reload webserver database
4. Delete old `namespace_v1.kz`

**Pros:**
- Clean versioning
- Easy rollback
- Can keep multiple versions

**Cons:**
- More complex file management
- Still requires reload

### ❌ Solution 4: Read-Only Mode (INSUFFICIENT)

**Opening in read-only mode does NOT solve the problem:**

```rust
SystemConfig {
    readOnly: true,
    // ...
}
```

**Why it doesn't work:**
- File handles still become stale
- Catalog still cached in memory
- Buffer pool still has old pages
- No automatic reload mechanism

## Current Implementation Analysis

### http-server-deployed Modes

Our current architecture has three modes:

1. **Both Mode** (start-with-siphon.sh)
   - ⚠️ PROBLEM: Same process reads and writes
   - But: Writes go through proper Kuzu transactions
   - Risk: Medium (should be safe within same process)

2. **Indexer Mode** (start-indexer.sh)
   - Builds graphs via siphon
   - Updates database through transactions
   - Safe as long as not sharing with webserver

3. **Webserver Mode** (start-webserver.sh)
   - Only reads from database
   - ⚠️ PROBLEM: If indexer is separate process, file swap causes issues

### Risk Assessment by Deployment

| Deployment | Risk | Notes |
|------------|------|-------|
| Both mode (single process) | 🟡 Low | Same Database instance, proper transactions |
| Separate indexer + webserver (same DB) | 🔴 **HIGH** | **File swap causes corruption** |
| Separate DBs for index/serve | 🟢 None | Recommended approach |

## Recommended Implementation

### Immediate Actions

1. **Update Documentation**
   - Warn about file swap danger
   - Document recommended deployment patterns

2. **Add Configuration**
   ```rust
   // In app_config.rs
   pub fn kuzu_serving_database_path() -> PathBuf {
       // Separate from kuzu_database_path
   }
   ```

3. **Implement Reload API**
   ```rust
   // POST /api/v1/admin/reload-namespace-graph
   async fn reload_namespace_graph(
       State(state): State<AppState>,
   ) -> impl IntoResponse {
       let db_path = config.kuzu_serving_database_path();
       state.database.drop_database(&db_path.to_string_lossy());
       (StatusCode::OK, Json(json!({"status": "reloaded"})))
   }
   ```

4. **Indexer Completion Hook**
   ```rust
   // After namespace indexer completes
   async fn on_namespace_index_complete() {
       // Copy from indexing DB to serving DB
       fs::copy(indexing_path, serving_path)?;

       // Notify webserver to reload (if separate process)
       if let Some(webserver_url) = env::var("WEBSERVER_ADMIN_URL") {
           client.post(format!("{}/api/v1/admin/reload-namespace-graph", webserver_url))
               .send().await?;
       }
   }
   ```

## Conclusion

**Kuzu databases CANNOT be safely swapped while connections are open.** The file handles, in-memory catalog, and buffer pool all become stale. There is no automatic detection or reload mechanism.

**Action Required:** Implement Solution 2 (Reload API) or Solution 3 (Versioned Serving) to safely handle database updates in separate process deployments.

## References

- Kuzu Source: `/Users/angelo.rivera/developer/kuzu/src/main/database.cpp`
- VM Region: `/Users/angelo.rivera/developer/kuzu/src/storage/buffer_manager/vm_region.cpp`
- Storage Manager: `/Users/angelo.rivera/developer/kuzu/src/include/storage/storage_manager.h`
- Our Wrapper: `crates/database/src/kuzu/database.rs`
