# Siphon Push Event Integration - Architecture Diagrams

## High Level Architecture

```mermaid
graph TB
    subgraph DevWorkflow["Developer Workflow"]
        Dev[Developer]
    end
    
    subgraph GitLabCore["GitLab Core System"]
        Rails[GitLab Rails]
        PostgreSQL[(PostgreSQL<br/>with Logical<br/>Replication)]
        InternalAPI[Internal API<br/>Endpoint]
        Gitaly[Gitaly RPC<br/>Service]
    end
    
    subgraph EventStreaming["Event Streaming Layer"]
        Siphon[Siphon CDC<br/>Producer]
        NATS[NATS JetStream<br/>Message Broker]
    end
    
    subgraph KnowledgeGraph["Knowledge Graph System"]
        HTTPServer[HTTP Server<br/>Siphon Listener]
        BranchHandler[Branch Push<br/>Processor]
        GitLabClient[GitLab API<br/>Client]
        IndexEngine[Indexing<br/>Engine]
        GraphDB[(KuzuDB<br/>Graph Store)]
    end
    
    Dev -->|git push| Rails
    Rails -->|INSERT events| PostgreSQL
    Rails -->|INSERT push_event_payloads| PostgreSQL
    
    PostgreSQL -.->|WAL Stream| Siphon
    Siphon -->|Compressed<br/>Protobuf| NATS
    
    NATS -->|events subject| HTTPServer
    NATS -->|push_event_payloads subject| HTTPServer
    
    HTTPServer --> BranchHandler
    BranchHandler -->|project_id| GitLabClient
    GitLabClient -->|JWT Auth| InternalAPI
    InternalAPI -->|GitalyConnectionInfo| GitLabClient
    GitLabClient --> BranchHandler
    
    BranchHandler -->|Trigger Index| IndexEngine
    IndexEngine -->|Fetch Repo| Gitaly
    Gitaly -->|Repository Files| IndexEngine
    IndexEngine -->|Store Graph| GraphDB
    
    style Dev fill:#e3f2fd
    style Rails fill:#fff3e0
    style PostgreSQL fill:#e8f5e9
    style Siphon fill:#f3e5f5
    style NATS fill:#e0f2f1
    style HTTPServer fill:#fce4ec
    style GraphDB fill:#f1f8e9
```

## API Flow Breakdown

```mermaid
sequenceDiagram
    autonumber
    
    participant Git as Git Push
    participant Rails as GitLab Rails
    participant DB as PostgreSQL
    participant Siphon as Siphon
    participant NATS as NATS
    participant Listener as Siphon Listener
    participant Handler as Branch Handler
    participant Client as GitLab Client
    participant API as Internal API
    participant Indexer as Indexer
    participant Kuzu as KuzuDB
    
    Git->>Rails: Push commit to main branch
    Rails->>DB: INSERT events with action=5
    Rails->>DB: INSERT push_event_payloads with ref and SHA
    
    Note over DB,Siphon: Logical Replication
    DB->>Siphon: Replicate INSERT via WAL
    
    Siphon->>Siphon: Compress payload with zstd
    Siphon->>Siphon: Encode as protobuf LogicalReplicationEvents
    Siphon->>NATS: Publish to gkg_siphon_stream.events
    Siphon->>NATS: Publish to gkg_siphon_stream.push_event_payloads
    
    NATS->>Listener: Deliver message to subscriber
    Listener->>Listener: Decompress zstd
    Listener->>Listener: Decode protobuf
    Listener->>Handler: Pass LogicalReplicationEvents
    
    Handler->>Handler: Cache event with event_id=X
    Handler->>Handler: Match push_payload by event_id=X
    Handler->>Handler: Check ref_type=0 for branch
    Handler->>Handler: Extract project_id and commit_to SHA
    
    Handler->>Client: Get Gitaly info for project_id
    Client->>Client: Generate gitlab-shell JWT
    Client->>API: GET gitaly_connection_info with JWT
    
    API->>API: Verify JWT signature with secret
    API->>API: Lookup Project model
    API->>API: Get repository_storage field
    API->>API: Call Gitlab::GitalyClient.connection_data
    API->>API: Get disk_path from repository
    API->>Client: Return Address, Storage, Path, Token
    
    Client->>Handler: Return GitalyConnectionInfo
    Handler->>Indexer: Spawn async: fetch_and_index_full
    
    Indexer->>Indexer: Create temp directory
    Indexer->>Indexer: Connect to Gitaly with config
    Indexer->>Indexer: Pull repository at commit SHA
    Indexer->>Indexer: Parse source files
    Indexer->>Indexer: Extract symbols and relationships
    Indexer->>Indexer: Write Parquet files
    
    Indexer->>Kuzu: Create database schema
    Indexer->>Kuzu: Import nodes from Parquet
    Indexer->>Kuzu: Import relationships from Parquet
    Kuzu->>Indexer: Import complete
    
    Indexer->>Handler: Log success
    
    Note over Handler: Total time: ~200-400ms
```

## Important Concepts

### 1. Change Data Capture with Siphon

```mermaid
flowchart LR
    A[PostgreSQL<br/>WAL Stream] --> B[Siphon Reader]
    B --> C[Filter by<br/>Publication]
    C --> D[Decode WAL<br/>Message]
    D --> E[Map to<br/>Subject]
    E --> F[Compress<br/>zstd]
    F --> G[Encode<br/>Protobuf]
    G --> H[Publish to<br/>NATS]
    
    style A fill:#e8f5e9
    style H fill:#e0f2f1
```

### 2. Event Correlation

```mermaid
flowchart TD
    A[Receive events<br/>Subject] --> B[Extract:<br/>id=240<br/>action=5<br/>project_id=26]
    B --> C[Cache in<br/>HashMap]
    
    D[Receive push_event_payloads<br/>Subject] --> E[Extract:<br/>event_id=240<br/>ref=main<br/>ref_type=0<br/>commit_to=SHA]
    
    C --> F{Lookup<br/>event_id=240}
    E --> F
    
    F -->|Match Found| G[Build BranchPushEvent<br/>with complete data]
    F -->|No Match| H[Skip processing]
    
    G --> I{Check<br/>ref_type}
    I -->|0 = Branch| J[Trigger Re-index]
    I -->|1 = Tag| K[Skip]
    
    style F fill:#fff3e0
    style I fill:#fff3e0
```

### 3. JWT Authentication Flow

```mermaid
flowchart LR
    A[Read Secret<br/>from Env] --> B[Create Claims<br/>iss, jti, iat,<br/>nbf, exp]
    B --> C[Encode with<br/>HS256]
    C --> D[JWT Token]
    D --> E[Set Header<br/>Gitlab-Shell-Api-Request]
    E --> F[HTTP Request<br/>to Rails]
    F --> G{Rails Verifies<br/>JWT}
    G -->|Valid| H[Return 200<br/>with Data]
    G -->|Invalid| I[Return 401<br/>Unauthorized]
    
    style A fill:#e3f2fd
    style G fill:#fff3e0
    style H fill:#e8f5e9
    style I fill:#ffebee
```

### 4. Gitaly Connection Info Construction

```mermaid
flowchart TD
    A[Receive project_id<br/>from Siphon] --> B[Call Internal API]
    B --> C[Rails Finds<br/>Project Model]
    C --> D[Get repository_storage<br/>field: default]
    D --> E[Call Gitlab::GitalyClient<br/>.connection_data]
    E --> F[Lookup in<br/>gitlab.yml config]
    F --> G[Get address and token<br/>for storage]
    C --> H[Get disk_path from<br/>project.repository]
    H --> I[Append .git<br/>to path]
    
    G --> J[Combine into<br/>GitalyConnectionInfo]
    I --> J
    D --> J
    
    J --> K[Return JSON<br/>to Rust client]
    
    style A fill:#e3f2fd
    style E fill:#fff3e0
    style J fill:#e8f5e9
```

### 5. Repository Indexing Pipeline

```mermaid
flowchart TD
    A[Receive Gitaly<br/>Connection Info] --> B[Create Temp<br/>Directory]
    B --> C[Connect to<br/>Gitaly]
    C --> D[Clone Repository<br/>at Commit SHA]
    
    D --> E[Scan Directory<br/>for Source Files]
    E --> F[Parse Each File<br/>Extract Symbols]
    
    F --> G[Build Symbol<br/>Graph]
    G --> H[Resolve<br/>Relationships]
    H --> I[Write Parquet<br/>Files]
    
    I --> J[Create KuzuDB<br/>Schema]
    J --> K[Import Nodes<br/>from Parquet]
    K --> L[Import Relationships<br/>from Parquet]
    
    L --> M[Database<br/>Ready]
    M --> N[Cleanup Temp<br/>Directory]
    N --> O[Log Success]
    
    style A fill:#e3f2fd
    style G fill:#fff3e0
    style M fill:#e8f5e9
```

## System Integration Points

| Component | Technology | Port/Address | Purpose |
|-----------|-----------|--------------|---------|
| GitLab Rails | Ruby on Rails | :3000 | Main application |
| PostgreSQL | PostgreSQL 13+ | /postgresql socket | Database with logical replication |
| Siphon | Go | N/A | CDC producer |
| NATS | NATS JetStream | :4222 | Message broker |
| Knowledge Graph | Rust/Axum | :8088 | HTTP server + indexer |
| Gitaly | Go gRPC | /gitaly.socket | Git repository access |

## Configuration Files

### Siphon: `config.yml`
```yaml
replication:
  publication_name: siphon_publication_main_1
  slot_name: siphon_slot_main_kg

queueing:
  driver: nats
  url: nats://127.0.0.1:4222
  stream_name: gkg_siphon_stream

table_mapping:
  - table: events
    schema: public
    subject: events
  - table: push_event_payloads
    schema: public
    subject: push_event_payloads
```

### Knowledge Graph: Environment Variables
```bash
GITLAB_SHELL_SECRET=from-gdk-gitlab-shell-secret-file
GITLAB_BASE_URL=http://127.0.0.1:3000
RUST_LOG=info,http_server_deployed=debug
SIPHON_LISTENER_ENABLED=true
```

## Success Metrics

When working correctly, you should see:

1. **Siphon logs**: `sent message seq=X subject=gkg_siphon_stream.events`
2. **KG logs**: `Fetching Gitaly connection info from GitLab`
3. **KG logs**: `Successfully fetched Gitaly connection info`
4. **KG logs**: `Triggering knowledge graph re-index`
5. **KG logs**: `Successfully completed knowledge graph re-index`

Total time: **~200-400ms** from push to fully indexed.

