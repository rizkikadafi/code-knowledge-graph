# Siphon Branch Push Events Architecture

## High Level Architecture

```mermaid
flowchart TB
    subgraph GitLab["GitLab Instance"]
        Rails["GitLab Rails<br/>Application"]
        DB[(PostgreSQL<br/>Database)]
        Gitaly["Gitaly<br/>Git RPC Service"]
        
        Rails --> DB
        Rails --> Gitaly
    end
    
    subgraph DataPipeline["Data Pipeline"]
        Siphon["Siphon<br/>CDC Producer"]
        NATS["NATS JetStream<br/>Message Bus"]
        
        DB -->|Logical<br/>Replication| Siphon
        Siphon -->|Publish<br/>Events| NATS
    end
    
    subgraph KnowledgeGraph["Knowledge Graph System"]
        Server["HTTP Server<br/>Rust/Axum"]
        Indexer["Repository<br/>Indexer"]
        KuzuDB[(KuzuDB<br/>Graph Database)]
        
        Server --> Indexer
        Indexer --> KuzuDB
    end
    
    NATS -->|Subscribe<br/>Push Events| Server
    Server -->|Internal API<br/>Get Gitaly Info| Rails
    Server -->|Clone Repo<br/>at Commit SHA| Gitaly
    
    User["Developer"] -->|Git Push| Rails
    
```

## Data Flow: Git Push to Knowledge Graph Index

```mermaid
sequenceDiagram
    participant Dev as Developer
    participant Git as GitLab Rails
    participant PG as PostgreSQL
    participant Siphon as Siphon CDC
    participant NATS as NATS JetStream
    participant KG as Knowledge Graph Server
    participant API as GitLab Internal API
    participant Gitaly as Gitaly Service
    participant DB as KuzuDB

    Dev->>Git: git push origin main
    Git->>PG: INSERT into events<br/>action=5, project_id=26
    Git->>PG: INSERT into push_event_payloads<br/>ref=main, commit_to=SHA
    
    Note over PG,Siphon: Logical Replication Stream
    PG-->>Siphon: WAL changes detected
    
    Siphon->>Siphon: Decode WAL events
    Siphon->>Siphon: Compress with zstd
    Siphon->>Siphon: Encode as protobuf
    
    Siphon->>NATS: Publish to<br/>gkg_siphon_stream.events
    Siphon->>NATS: Publish to<br/>gkg_siphon_stream.push_event_payloads
    
    NATS-->>KG: Subscribe: events received
    NATS-->>KG: Subscribe: push_event_payloads received
    
    KG->>KG: Decompress zstd payload
    KG->>KG: Decode protobuf
    KG->>KG: Match event_id between tables
    KG->>KG: Filter ref_type=0 for branches
    KG->>KG: Extract project_id=26, commit_to=SHA
    
    KG->>KG: Generate gitlab-shell JWT token
    KG->>API: GET /internal/knowledge_graph/gitaly_connection_info<br/>with JWT header
    
    API->>API: Verify JWT signature
    API->>API: Find Project by ID
    API->>API: Get repository_storage from project
    API->>API: Call Gitlab::GitalyClient.connection_data
    API->>API: Get disk_path from project.repository
    
    API-->>KG: Return GitalyConnectionInfo<br/>Address, Token, Storage, Path
    
    KG->>Gitaly: Clone repository at commit SHA
    Gitaly-->>KG: Repository contents
    
    KG->>KG: Parse source code
    KG->>KG: Extract symbols and relationships
    KG->>KG: Generate Parquet files
    
    KG->>DB: Load graph data
    DB-->>KG: Import complete
    
    KG->>KG: Log: Successfully completed re-index
```

## Database Schema: Push Events

```mermaid
erDiagram
    EVENTS ||--o| PUSH_EVENT_PAYLOADS : "has details"
    EVENTS ||--o| PROJECTS : "belongs to"
    
    EVENTS {
        bigint id PK
        bigint project_id FK
        bigint author_id FK
        smallint action "5 for pushed"
        timestamp created_at
        timestamp updated_at
    }
    
    PUSH_EVENT_PAYLOADS {
        bigint event_id PK,FK
        bigint project_id FK
        smallint action "0=created, 1=removed, 2=pushed"
        smallint ref_type "0=branch, 1=tag"
        bytea commit_from "Previous SHA"
        bytea commit_to "New SHA"
        text ref "Branch or tag name"
        varchar commit_title "First line of commit message"
        bigint commit_count
    }
    
    PROJECTS {
        bigint id PK
        text name
        text path
        bigint namespace_id FK
        text repository_storage "default"
    }
    
    PROJECT_REPOSITORIES {
        bigint project_id PK,FK
        text disk_path "hashed path on disk"
        text object_format
    }
```

## Component Breakdown

### Siphon CDC Producer

**Purpose**: Replicate PostgreSQL changes to NATS in real-time

**Key Features**:
- Uses PostgreSQL logical replication slots
- Subscribes to publication: `siphon_publication_main_1`
- Compresses payloads with zstd
- Encodes as protobuf
- Publishes to subject per table

**Configuration**:
```yaml
table_mapping:
  - table: events
    subject: events
  - table: push_event_payloads
    subject: push_event_payloads
```

### NATS JetStream

**Purpose**: Message bus for event distribution

**Subjects**:
- `gkg_siphon_stream.events`
- `gkg_siphon_stream.push_event_payloads`
- `gkg_siphon_stream.projects`
- `gkg_siphon_stream.project_repositories`
- `gkg_siphon_stream.namespaces`
- `gkg_siphon_stream.routes`
- `gkg_siphon_stream.shards`

### Knowledge Graph HTTP Server

**Purpose**: Listen for push events and trigger repository indexing

**Modules**:

1. **SiphonListener**
   - Connects to NATS
   - Subscribes to configured subjects
   - Decompresses and decodes events
   - Dispatches to BranchPushProcessor

2. **BranchPushProcessor**
   - Caches events table data
   - Matches event_id from push_event_payloads
   - Filters for branch pushes only
   - Triggers re-indexing flow

3. **GitLabClient**
   - Generates gitlab-shell JWT tokens
   - Calls internal API for Gitaly connection info
   - Handles HTTP communication with Rails

4. **IndexingExecutor**
   - Fetches repository from Gitaly
   - Parses source code
   - Extracts symbols and relationships
   - Stores in KuzuDB

### GitLab Internal API

**Endpoint**: `GET /api/v4/internal/knowledge_graph/gitaly_connection_info`

**Authentication**: gitlab-shell JWT with HMAC signature

**Response**:
```json
{
  "GitalyConnectionInfo": {
    "Address": "unix:/path/to/gitaly.socket",
    "Token": null,
    "Storage": "default",
    "Path": "@hashed/ab/cd/abcd...git"
  }
}
```

**Purpose**: Provide Gitaly connection details that are:
- Not stored in database tables
- Derived from Rails configuration
- Specific to storage configuration

## Event Processing Flow

```mermaid
stateDiagram-v2
    [*] --> WaitingForEvents: Server starts,<br/>connects to NATS
    
    WaitingForEvents --> EventReceived: NATS message arrives
    
    EventReceived --> DecompressPayload: Decompress zstd
    DecompressPayload --> DecodeProtobuf: Decode protobuf
    DecodeProtobuf --> CheckTableName: Check table name
    
    CheckTableName --> CacheEvent: table = events
    CheckTableName --> ProcessPushPayload: table = push_event_payloads
    CheckTableName --> WaitingForEvents: Other table
    
    CacheEvent --> WaitingForEvents: Store for matching
    
    ProcessPushPayload --> FilterRefType: Extract ref_type
    FilterRefType --> WaitingForEvents: ref_type = 1 for tags
    FilterRefType --> MatchEventID: ref_type = 0 for branches
    
    MatchEventID --> LookupProjectID: Find cached event
    LookupProjectID --> GenerateJWT: project_id found
    
    GenerateJWT --> CallGitLabAPI: Create JWT token
    CallGitLabAPI --> ParseResponse: API returns 200 OK
    CallGitLabAPI --> WaitingForEvents: API returns 401/404
    
    ParseResponse --> SpawnIndexTask: Extract Gitaly info
    
    SpawnIndexTask --> FetchRepo: Async task spawned
    FetchRepo --> ParseCode: Clone at commit SHA
    ParseCode --> StoreInDB: Extract symbols
    StoreInDB --> LogSuccess: Write to KuzuDB
    
    LogSuccess --> WaitingForEvents: Re-index complete
```

## Key Concepts

### Logical Replication

PostgreSQL streams WAL changes to Siphon via:
- **Publication**: `siphon_publication_main_1`
- **Replication Slot**: `siphon_slot_main_kg`
- **WAL Level**: logical

Only tables in the publication are replicated.

### Event Matching

Push events span two tables:
- `events`: metadata for action=5 for pushed
- `push_event_payloads`: detailed push information

The processor matches them using `event_id` field.

### JWT Authentication

GitLab internal APIs use HMAC-signed JWT tokens:
- **Issuer**: `gitlab-shell`
- **Algorithm**: HS256
- **Secret**: Shared between Rails and clients
- **Expiry**: 60 seconds
- **Claims**: iss, jti, iat, nbf, exp

### Repository Identification

To fetch a repository from Gitaly, you need:
- **Address**: Socket or TCP address
- **Storage**: Storage name from config
- **Path**: Hashed disk path
- **Token**: Optional auth token

This info comes from Rails configuration, not database tables.

### Incremental vs Full Indexing

Current implementation: Full re-index on every push
- Removes existing database
- Clones full repository at commit SHA
- Re-parses all files
- Rebuilds entire graph

Future optimization: Use `commit_from` → `commit_to` for differential updates

## Performance Characteristics

**Typical Flow Timing**:
- Event replication: < 100ms
- NATS publish/receive: < 50ms
- GitLab API call: ~20ms
- Gitaly clone: ~50ms
- Indexing: ~170ms for 6 files
- Total: ~400ms from push to indexed

**Bottlenecks**:
- Full repository clone on every push
- Complete re-parsing of all files
- Database recreation

**Scaling Considerations**:
- Large repos will take longer to clone and index
- High push frequency may queue up re-index tasks
- Consider debouncing for rapid consecutive pushes

