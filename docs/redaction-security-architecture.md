# Knowledge Graph Redaction Layer & Security Architecture

## Overview

This document describes the authorization and redaction architecture for querying the Knowledge Graph with SDLC data, ensuring users only access data they have permissions for.

## Current Architecture: Rails-Based Authorization

```mermaid
flowchart TB
    subgraph Client["MCP Client / LLM"]
        Agent[Agent]
        OAuth[OAuth Token]
    end
    
    subgraph Rails["GitLab Rails"]
        Endpoint[MCP Endpoint]
        AuthCheck{Verify OAuth<br/>Token}
        TraversalCalc[Calculate<br/>Traversal IDs]
        Redaction[Redaction<br/>Layer]
    end
    
    subgraph KnowledgeGraph["Knowledge Graph Service"]
        QueryParser[Query<br/>Sanitizer]
        QueryEngine[Cipher Query<br/>Engine]
        GraphDB[(Graph<br/>Database)]
    end
    
    Agent -->|MCP Tool Call<br/>with OAuth| Endpoint
    Endpoint --> AuthCheck
    AuthCheck -->|Valid| TraversalCalc
    AuthCheck -->|Invalid| Reject[Return 401]
    
    TraversalCalc -->|User's accessible<br/>namespace IDs| QueryParser
    QueryParser -->|Sanitized query<br/>+ Traversal IDs| QueryEngine
    QueryEngine -->|Execute Cipher| GraphDB
    GraphDB -->|Raw Results| Redaction
    
    Redaction -->|Filter by<br/>resource permissions| Agent
    
    style AuthCheck fill:#fff3e0
    style TraversalCalc fill:#e8f5e9
    style Redaction fill:#ffebee
    style QueryParser fill:#e3f2fd
```

## Future Architecture: Authorization Service with SpiceDB

```mermaid
flowchart TB
    subgraph Client["Client"]
        Request[HTTP Request<br/>with OAuth Token]
    end
    
    subgraph AuthService["Authorization Service"]
        Envoy[Envoy Proxy]
        AuthDaemon[Authorization<br/>Daemon]
        SpiceDB[(SpiceDB<br/>Permissions)]
    end
    
    subgraph KnowledgeGraph["Knowledge Graph Service"]
        Receiver[Request<br/>Handler]
        Validator[Query<br/>Validator]
        Executor[Query<br/>Executor]
        Redactor[Redaction<br/>Engine]
        GraphDB[(Graph<br/>Database)]
    end
    
    Request --> Envoy
    Envoy -->|Extract OAuth| AuthDaemon
    AuthDaemon -->|Lookup permissions| SpiceDB
    SpiceDB -->|Return relationships<br/>and traversal IDs| AuthDaemon
    AuthDaemon -->|Inject traversal IDs<br/>as headers| Receiver
    
    Receiver --> Validator
    Validator -->|Sanitized query| Executor
    Executor --> GraphDB
    GraphDB -->|Raw results| Redactor
    Redactor -->|Verify each resource<br/>against traversal IDs| Response[Filtered<br/>Response]
    
    Response --> Envoy
    Envoy --> Client
    
    style SpiceDB fill:#9c27b0
    style AuthDaemon fill:#00c853
    style Redactor fill:#ff6b6b
    style Validator fill:#2196f3
```

## Query Flow with Redaction

```mermaid
sequenceDiagram
    autonumber
    
    participant LLM as LLM Agent
    participant Rails as GitLab Rails
    participant TrieDS as Trie Data Structure
    participant KG as Knowledge Graph
    participant DB as Graph Database
    participant Redact as Redaction Engine
    participant Ability as Ability.allowed
    
    LLM->>Rails: MCP tool call: SDLCGraphQuery<br/>with OAuth token
    Rails->>Rails: Verify OAuth token
    Rails->>Rails: Extract current_user
    
    Rails->>TrieDS: Get traversal IDs for user
    TrieDS-->>Rails: Return accessible namespace IDs<br/>e.g., [24, 25, 83, 92]
    
    Rails->>Rails: Validate LLM query JSON schema
    Rails->>Rails: Inject traversal IDs into payload
    
    Rails->>KG: Forward query + traversal IDs
    
    KG->>KG: Parse query JSON
    KG->>KG: Validate node types allowed
    KG->>KG: Validate relationship types allowed
    KG->>KG: Check for injection patterns
    KG->>KG: Build Cipher query with WHERE clause<br/>filtering by traversal IDs
    
    KG->>DB: Execute Cipher query
    DB-->>KG: Return raw result nodes
    
    Note over KG,Redact: Redaction Phase
    
    KG->>Redact: Pass raw results
    
    loop For each node in results
        Redact->>Redact: Extract resource type and ID<br/>e.g., Issue:123, MergeRequest:456
        Redact->>Rails: POST /internal/redaction/verify<br/>resource_type, resource_id, user_id
        Rails->>Ability: allowed?(user, :read_issue, Issue.find(123))
        Ability-->>Rails: true or false
        Rails-->>Redact: Access decision
        
        alt Has Access
            Redact->>Redact: Keep node in results
        else No Access
            Redact->>Redact: Remove node from results
        end
    end
    
    Redact-->>LLM: Return filtered results
    
    Note over LLM: User only sees<br/>authorized data
```

## Security Concepts

### 1. Traversal ID Filtering

```mermaid
flowchart TD
    A[User makes query] --> B[Rails calculates<br/>traversal IDs]
    B --> C{User has<br/>access to<br/>namespace?}
    
    C -->|Yes| D[Include namespace<br/>in traversal IDs:<br/>24, 25, 83]
    C -->|No| E[Exclude namespace]
    
    D --> F[Build Cipher WHERE clause:<br/>namespace_id IN traversal_ids]
    E --> F
    
    F --> G[Query only returns nodes<br/>within accessible namespaces]
    
    G --> H[Redaction layer<br/>for fine-grained filtering]
    
    style C fill:#fff3e0
    style F fill:#e8f5e9
    style H fill:#ffebee
```

### 2. Query Sanitization Process

```mermaid
flowchart LR
    A[LLM Generated<br/>Query JSON] --> B{Validate<br/>Schema}
    
    B -->|Invalid| C[Reject with<br/>400 Bad Request]
    B -->|Valid| D{Check Node<br/>Types}
    
    D -->|Disallowed| C
    D -->|Allowed| E{Check<br/>Relationships}
    
    E -->|Disallowed| C
    E -->|Allowed| F{Check<br/>Property<br/>Selection}
    
    F -->|Custom SELECT| C
    F -->|Standard RETURN| G[Inject<br/>Traversal IDs]
    
    G --> H[Build Safe<br/>Cipher Query]
    
    H --> I[Execute Query]
    
    style B fill:#fff3e0
    style D fill:#fff3e0
    style E fill:#fff3e0
    style F fill:#ffebee
    style G fill:#e8f5e9
```

### 3. LLM Query Schema Control

```mermaid
flowchart TD
    subgraph Allowed["✅ Allowed by Schema"]
        A1[Node Types:<br/>Issue, MergeRequest,<br/>Epic, Vulnerability]
        A2[Relationship Types:<br/>RELATES_TO,<br/>AFFECTS,<br/>ASSIGNED_TO]
        A3[Filter Properties:<br/>state, created_at,<br/>author_id]
    end
    
    subgraph Controlled["🔒 System Controlled"]
        C1[Return Properties:<br/>Always includes ID,<br/>type, project_id]
        C2[Traversal ID<br/>Injection]
        C3[Result Limit:<br/>Max 1000 nodes]
    end
    
    subgraph Forbidden["❌ Forbidden"]
        F1[Custom RETURN<br/>clauses]
        F2[Raw Cipher<br/>queries]
        F3[DELETE or<br/>UPDATE operations]
    end
    
    style Allowed fill:#e8f5e9
    style Controlled fill:#e3f2fd
    style Forbidden fill:#ffebee
```

## Redaction Layer Deep Dive

### Redaction Strategy

```mermaid
stateDiagram-v2
    [*] --> ReceiveResults: Query executed
    
    ReceiveResults --> ParseNodes: Extract nodes<br/>from JSON
    
    ParseNodes --> CheckNode: For each node
    
    CheckNode --> ExtractMetadata: Get type, ID,<br/>project_id
    
    ExtractMetadata --> BuildBatch: Add to verification batch
    
    BuildBatch --> AllProcessed: All nodes extracted?
    AllProcessed --> BatchVerify: Yes
    AllProcessed --> CheckNode: No
    
    BatchVerify --> CallRails: POST /internal/redaction/batch_verify
    CallRails --> RailsCheck: Rails checks permissions
    
    RailsCheck --> ReceiveDecisions: Return access map
    
    ReceiveDecisions --> FilterResults: Remove unauthorized nodes
    
    FilterResults --> [*]: Return filtered JSON
    
    note right of BatchVerify
        Batch API reduces
        N+1 queries
        50ms for 100 resources
    end note
    
    note right of RailsCheck
        Uses existing
        Ability.allowed?
        with DeclarativePolicy
    end note
```

### Resource Permission Check

```mermaid
flowchart TD
    A[Node from Query<br/>Issue ID=123] --> B{Extract<br/>Resource Info}
    
    B --> C[Type: Issue<br/>ID: 123<br/>Project ID: 26]
    
    C --> D[Rails Ability Check]
    
    D --> E{User can<br/>read_issue?}
    
    E -->|Yes| F{Issue<br/>confidential?}
    E -->|No| G[Remove from results]
    
    F -->|No| H[Include in results]
    F -->|Yes| I{User can read<br/>confidential_issue?}
    
    I -->|Yes| H
    I -->|No| G
    
    H --> J[Return to LLM]
    G --> K[Redacted]
    
    style E fill:#fff3e0
    style F fill:#fff3e0
    style I fill:#fff3e0
    style H fill:#e8f5e9
    style G fill:#ffebee
```

## SpiceDB Integration Architecture

### Current vs Future Authorization

```mermaid
flowchart TB
    subgraph Current["Current: Rails PostgreSQL"]
        PG[(PostgreSQL)]
        Trie[Trie Data<br/>Structure]
        Policy[Declarative<br/>Policy]
        
        PG -->|Load memberships| Trie
        PG -->|Load permissions| Policy
    end
    
    subgraph Future["Future: SpiceDB"]
        Spice[(SpiceDB)]
        Schema[Permission<br/>Schema]
        RPC[gRPC API]
        
        Schema -->|Define relationships| Spice
        Spice -->|Expose| RPC
    end
    
    subgraph Queries["Query Types"]
        Q1[Get all projects<br/>for user X]
        Q2[Can user X<br/>read issue Y?]
        Q3[Get all issues<br/>in namespace Z<br/>for user X]
    end
    
    Current -.->|Migrate to| Future
    
    Trie --> Q1
    Policy --> Q2
    
    RPC --> Q1
    RPC --> Q2
    RPC --> Q3
    
    style Current fill:#e0f7fa
    style Future fill:#f3e5f5
    style RPC fill:#c8e6c9
```

### SpiceDB Permission Model

```mermaid
erDiagram
    USER ||--o{ MEMBERSHIP : has
    GROUP ||--o{ MEMBERSHIP : has
    PROJECT ||--o{ MEMBERSHIP : has
    GROUP ||--o{ PROJECT : contains
    GROUP ||--o{ GROUP : "parent of"
    
    USER {
        string id PK
    }
    
    GROUP {
        string id PK
        group parent_id FK
    }
    
    PROJECT {
        string id PK
        group parent_id FK
    }
    
    MEMBERSHIP {
        string user_id FK
        string resource_id FK
        string resource_type
        string role
    }
    
    ISSUE {
        string id PK
        string project_id FK
        boolean confidential
    }
    
    MERGE_REQUEST {
        string id PK
        string project_id FK
        string source_branch
        string target_branch
    }
```

## End-to-End Security Flow

```mermaid
sequenceDiagram
    autonumber
    
    participant User as User
    participant LLM as LLM Agent
    participant Rails as GitLab Rails
    participant AuthProxy as Auth Proxy<br/>Future
    participant SpiceDB as SpiceDB<br/>Future
    participant KG as Knowledge Graph
    participant Redact as Redaction Engine
    
    User->>LLM: Ask: Find all open issues in gitlab-org
    LLM->>Rails: MCP tool: SDLCGraphQuery<br/>OAuth token in header
    
    Note over Rails: Current Architecture
    Rails->>Rails: Verify OAuth token
    Rails->>Rails: Extract user_id from token
    Rails->>Rails: Query Trie structure<br/>for accessible namespaces
    Rails->>Rails: Build traversal IDs array
    
    Note over Rails,KG: Payload Structure
    Rails->>KG: POST /api/v1/graph_query<br/>query JSON + traversal_ids
    
    Note over AuthProxy,SpiceDB: Future Architecture
    AuthProxy->>AuthProxy: Intercept request
    AuthProxy->>SpiceDB: ReadRelationships<br/>subject: user:123<br/>resource_type: project
    SpiceDB-->>AuthProxy: Return all project:* relationships
    AuthProxy->>AuthProxy: Extract traversal IDs
    AuthProxy->>KG: Forward request<br/>inject traversal_ids header
    
    Note over KG: Query Processing
    KG->>KG: Parse query JSON schema
    KG->>KG: Validate node types<br/>Issue, Epic, MergeRequest allowed
    KG->>KG: Validate no custom RETURN clause
    KG->>KG: Inject WHERE namespace_id IN traversal_ids
    KG->>KG: Execute Cipher query
    KG->>KG: Get raw results with all properties
    
    Note over KG,Redact: Redaction Phase
    KG->>Redact: Raw results array
    
    loop For each node
        Redact->>Redact: Extract: type, id, project_id
        Redact->>Rails: POST /internal/redaction/verify<br/>type, id, user_id
        Rails->>Rails: Ability.allowed?(user, :read_issue, issue)
        Rails->>Rails: Check confidential flag
        Rails->>Rails: Check custom role permissions
        Rails-->>Redact: Access decision: true/false
        
        alt Authorized
            Redact->>Redact: Keep in results
        else Unauthorized
            Redact->>Redact: Remove from results
        end
    end
    
    Redact-->>LLM: Filtered results
    LLM-->>User: Natural language response
```

## Query Schema Design

### LLM-Generated Query Structure

```mermaid
flowchart TD
    A[LLM generates<br/>Query JSON] --> B{Schema<br/>Validation}
    
    B -->|Valid| C[Query Structure]
    B -->|Invalid| Z[Reject Query]
    
    C --> D[Node Types<br/>Specified]
    C --> E[Filters<br/>Specified]
    C --> F[Relationships<br/>to Traverse]
    
    D --> G{Allowed<br/>Node Types?}
    G -->|Yes| H[Proceed]
    G -->|No| Z
    
    E --> I{Allowed<br/>Filter Props?}
    I -->|Yes| H
    I -->|No| Z
    
    F --> J{Allowed<br/>Relationships?}
    J -->|Yes| H
    J -->|No| Z
    
    H --> K[System Injects<br/>Standard RETURN]
    K --> L[System Adds<br/>Traversal ID Filter]
    
    L --> M[Safe Cipher<br/>Query Built]
    
    style G fill:#fff3e0
    style I fill:#fff3e0
    style J fill:#fff3e0
    style K fill:#e8f5e9
    style L fill:#e8f5e9
    style Z fill:#ffebee
```

### Example Query Transformation

**LLM Input:**
```json
{
  "node_type": "Issue",
  "filters": {
    "state": "opened",
    "created_after": "2025-01-01"
  },
  "relationships": [
    {
      "type": "ASSIGNED_TO",
      "target_node": "User"
    }
  ],
  "limit": 50
}
```

**System Transforms To:**
```cypher
MATCH path = (i:Issue)-[r:ASSIGNED_TO]->(u:User)
WHERE i.state = 'opened'
  AND i.created_at > datetime('2025-01-01')
  AND i.namespace_id IN [24, 25, 83, 92]
RETURN i.id, i.type, i.title, i.description, 
       i.project_id, i.confidential, i.state,
       r, u.id, u.username
LIMIT 50
```

**Note**: System always includes `id`, `type`, `project_id` for redaction verification.

## Security Guarantees

### Defense in Depth

```mermaid
flowchart TD
    Q[Query Request] --> L1[Layer 1:<br/>OAuth Verification]
    L1 --> L2[Layer 2:<br/>Traversal ID<br/>Pre-filtering]
    L2 --> L3[Layer 3:<br/>Query Schema<br/>Validation]
    L3 --> L4[Layer 4:<br/>Injection<br/>Prevention]
    L4 --> L5[Layer 5:<br/>Result Set<br/>Redaction]
    L5 --> L6[Layer 6:<br/>Property<br/>Sanitization]
    
    L6 --> R[Secure Response]
    
    L1 -.->|Fail| Reject
    L2 -.->|Empty set| Reject
    L3 -.->|Invalid| Reject
    L4 -.->|Detected| Reject
    L5 -.->|All filtered| Empty[Empty Results]
    
    Reject[401/403 Error]
    
    style L1 fill:#ffebee
    style L2 fill:#fff3e0
    style L3 fill:#e3f2fd
    style L4 fill:#ffebee
    style L5 fill:#f3e5f5
    style L6 fill:#e8f5e9
```

### Attack Prevention

| Attack Vector | Prevention Mechanism | Implementation |
|--------------|---------------------|----------------|
| Cipher Injection | Schema validation | Only allow predefined node/relationship types |
| Property Bypass | System-controlled RETURN | LLM cannot specify which properties to return |
| Traversal ID Manipulation | Server-side calculation | Client never provides traversal IDs directly |
| Unauthorized Access | Dual-layer filtering | Traversal IDs + post-query redaction |
| Token Tampering | HMAC/JWT signature | Verify OAuth token before processing |
| Resource Enumeration | Rate limiting | Limit queries per user per minute |
| Large Result DoS | Hard limits | Max 1000 nodes per query |

## Redaction API Design

### Batch Verification Endpoint

```mermaid
flowchart LR
    A[Knowledge Graph] --> B[POST /internal/redaction/batch_verify]
    
    B --> C[Request Body:<br/>user_id<br/>resources array]
    
    C --> D[Rails Processes<br/>in Parallel]
    
    D --> E[Response:<br/>access_map]
    
    E --> F[Knowledge Graph<br/>Filters Results]
    
    subgraph RequestBody["Request Structure"]
        R1[user_id: 49]
        R2[resources:<br/>- type: Issue, id: 123<br/>- type: Issue, id: 124<br/>- type: MergeRequest, id: 456]
    end
    
    subgraph ResponseBody["Response Structure"]
        S1[access_map:<br/>Issue:123 → true<br/>Issue:124 → false<br/>MergeRequest:456 → true]
    end
    
    RequestBody --> C
    E --> ResponseBody
    
    style C fill:#e3f2fd
    style E fill:#e8f5e9
```

### Performance Optimization

```mermaid
flowchart TD
    A[50 nodes returned<br/>from query] --> B[Group by<br/>resource type]
    
    B --> C[Issues: 30<br/>MergeRequests: 15<br/>Epics: 5]
    
    C --> D[Single batch API call<br/>instead of 50 individual calls]
    
    D --> E[Rails uses<br/>eager loading]
    
    E --> F[Ability checks<br/>with preloaded data]
    
    F --> G[Return access map<br/>in ~50ms]
    
    G --> H[Filter 50 nodes<br/>client-side]
    
    H --> I[Return 35 authorized<br/>15 filtered out]
    
    style D fill:#e8f5e9
    style G fill:#c8e6c9
```

## Data Isolation Models

### Code Graph: Project-Level Isolation

```mermaid
flowchart TD
    subgraph Isolation["File-Based Isolation"]
        P1[Project 26<br/>Database File]
        P2[Project 27<br/>Database File]
        P3[Project 28<br/>Database File]
    end
    
    Q[Query for<br/>Project 26] --> Check{User has<br/>access to<br/>Project 26?}
    
    Check -->|Yes| Load[Load Project 26<br/>database file<br/>into memory]
    Check -->|No| Deny[Return 403]
    
    Load --> Query[Execute query<br/>on isolated graph]
    Query --> Results[Return results<br/>No cross-contamination]
    
    style Check fill:#fff3e0
    style Load fill:#e8f5e9
    style Deny fill:#ffebee
```

### SDLC Graph: Namespace-Level with Redaction

```mermaid
flowchart TD
    subgraph SharedGraph["Single Namespace Graph"]
        N[gitlab-org<br/>Namespace Graph]
        
        I1[Issue 1<br/>Project 26<br/>Public]
        I2[Issue 2<br/>Project 26<br/>Confidential]
        I3[Issue 3<br/>Project 27<br/>Private]
        
        N --> I1
        N --> I2
        N --> I3
    end
    
    Query[User Query] --> Filter1[Traversal ID Filter:<br/>namespace_id IN 24, 83]
    
    Filter1 --> Prelim[Preliminary Results:<br/>Issues 1, 2, 3]
    
    Prelim --> Redact[Redaction Check]
    
    Redact --> Check1{Can read<br/>Issue 1?}
    Redact --> Check2{Can read<br/>Issue 2?}
    Redact --> Check3{Can read<br/>Issue 3?}
    
    Check1 -->|Public| Include1[✓ Include]
    Check2 -->|Confidential<br/>No access| Exclude2[✗ Exclude]
    Check3 -->|Private project<br/>No access| Exclude3[✗ Exclude]
    
    Include1 --> Final[Final Results:<br/>Issue 1 only]
    
    style Filter1 fill:#e3f2fd
    style Redact fill:#fff3e0
    style Include1 fill:#e8f5e9
    style Exclude2 fill:#ffebee
    style Exclude3 fill:#ffebee
```

## Authorization Service Architecture

### Service Integration Model

```mermaid
flowchart TB
    subgraph External["External Clients"]
        CLI[GitLab CLI]
        IDE[VS Code Extension]
        MCP[MCP Client]
    end
    
    subgraph Gateway["API Gateway Layer"]
        Envoy[Envoy Proxy]
        ExtAuth[External<br/>Authorization<br/>Filter]
    end
    
    subgraph AuthZ["Authorization Service"]
        AuthDaemon[Auth Daemon]
        SpiceDB[(SpiceDB)]
        Cache[Permission<br/>Cache]
    end
    
    subgraph Services["Backend Services"]
        Rails[GitLab Rails]
        KG[Knowledge Graph]
        Zoekt[Zoekt Search]
    end
    
    CLI --> Envoy
    IDE --> Envoy
    MCP --> Envoy
    
    Envoy --> ExtAuth
    ExtAuth --> AuthDaemon
    AuthDaemon --> SpiceDB
    AuthDaemon --> Cache
    
    ExtAuth -->|Inject URT<br/>+ Traversal IDs| Rails
    ExtAuth -->|Inject URT<br/>+ Traversal IDs| KG
    ExtAuth -->|Inject URT<br/>+ Traversal IDs| Zoekt
    
    style Envoy fill:#5a67d8
    style AuthDaemon fill:#00c853
    style SpiceDB fill:#9c27b0
    style KG fill:#ff6b6b
```

### Token Flow and Conversion

```mermaid
sequenceDiagram
    participant Client as Client
    participant Envoy as Envoy Proxy
    participant Auth as Auth Daemon
    participant Spice as SpiceDB
    participant KG as Knowledge Graph
    
    Client->>Envoy: Request with<br/>OAuth Access Token
    Envoy->>Auth: External Auth Check
    
    Auth->>Auth: Validate OAuth token signature
    Auth->>Auth: Extract user_id and scopes
    
    Auth->>Spice: ReadRelationships<br/>subject: user:123<br/>resource: project:*
    Spice-->>Auth: All project relationships
    
    Auth->>Auth: Extract traversal IDs<br/>from relationships
    
    Auth->>Auth: Generate URT macaroon<br/>with user_id, scopes
    
    Auth-->>Envoy: Inject headers:<br/>X-GitLab-URT<br/>X-GitLab-Traversal-IDs
    
    Envoy->>KG: Forward request<br/>with injected headers
    
    KG->>KG: Verify URT signature
    KG->>KG: Extract traversal IDs from header
    KG->>KG: Execute query with filters
    KG->>KG: Redact unauthorized resources
    
    KG-->>Client: Filtered response
```

## Implementation Phases

### Phase 1: Current - Rails-Based Authorization

```mermaid
flowchart LR
    A[Phase 1:<br/>Rails Direct] --> B[OAuth in Rails]
    B --> C[Traversal IDs<br/>from PostgreSQL]
    C --> D[Redaction in<br/>Rails callback]
    D --> E[Status:<br/>Working Today]
    
    style E fill:#e8f5e9
```

### Phase 2: Transition - SpiceDB Backend

```mermaid
flowchart LR
    A[Phase 2:<br/>SpiceDB Backend] --> B[OAuth still in Rails]
    B --> C[Traversal IDs<br/>from SpiceDB API]
    C --> D[Redaction in<br/>Rails callback]
    D --> E[Status:<br/>Ready for Testing]
    
    style E fill:#fff3e0
```

### Phase 3: Future - Decoupled Authorization

```mermaid
flowchart LR
    A[Phase 3:<br/>Auth Service] --> B[OAuth in<br/>Auth Proxy]
    B --> C[Traversal IDs<br/>from SpiceDB]
    C --> D[Redaction in<br/>Knowledge Graph]
    D --> E[Status:<br/>Future State]
    
    style E fill:#e3f2fd
```

## Redaction Performance Analysis

### Batch Processing Benefits

```mermaid
flowchart TD
    subgraph Naive["❌ Naive Approach"]
        N1[Query returns<br/>100 resources]
        N2[100 individual<br/>API calls]
        N3[100 DB queries]
        N4[Total: 5000ms]
    end
    
    subgraph Optimized["✅ Optimized Approach"]
        O1[Query returns<br/>100 resources]
        O2[1 batch API call]
        O3[Eager loading<br/>in Rails]
        O4[Total: 50ms]
    end
    
    N1 --> N2 --> N3 --> N4
    O1 --> O2 --> O3 --> O4
    
    style Naive fill:#ffebee
    style Optimized fill:#e8f5e9
```

### Caching Strategy

```mermaid
flowchart TD
    A[Redaction Request] --> B{Cache<br/>Exists?}
    
    B -->|Yes| C[Return Cached<br/>Permissions]
    B -->|No| D[Query SpiceDB/<br/>PostgreSQL]
    
    D --> E[Store in Cache<br/>TTL: 60s]
    E --> C
    
    C --> F[Filter Results]
    
    G[Membership Change<br/>Event] --> H[Invalidate Cache<br/>for User]
    
    H -.->|Clear| B
    
    style B fill:#fff3e0
    style E fill:#e3f2fd
    style H fill:#ff6b6b
```

## Security Properties Required

### For Each Node in Results

```mermaid
flowchart TD
    Node[Graph Node] --> Props{Required<br/>Properties<br/>Present?}
    
    Props -->|Missing| Reject[Cannot Verify<br/>Reject Node]
    Props -->|Present| Extract[Extract:<br/>id<br/>type<br/>project_id<br/>namespace_id]
    
    Extract --> Verify{Verification<br/>Possible?}
    
    Verify -->|No| Reject
    Verify -->|Yes| Check[Permission<br/>Check]
    
    Check --> Decision{Authorized?}
    
    Decision -->|Yes| Include[Include in<br/>Response]
    Decision -->|No| Exclude[Exclude from<br/>Response]
    
    style Props fill:#fff3e0
    style Verify fill:#fff3e0
    style Decision fill:#fff3e0
    style Include fill:#e8f5e9
    style Exclude fill:#ffebee
    style Reject fill:#ffebee
```

## Key Takeaways

1. **Dual-Layer Security**:
   - Pre-filtering with traversal IDs reduces result set
   - Post-query redaction ensures fine-grained access control

2. **Schema Control**:
   - LLM can specify filters and traversals
   - System controls which properties are returned
   - Prevents bypassing redaction logic

3. **Performance**:
   - Batch verification API avoids N+1 queries
   - Caching reduces redundant permission checks
   - Expected: ~50ms for 100 resource verification

4. **Future Path**:
   - SpiceDB enables authorization as a service
   - Auth proxy decouples from Rails
   - Knowledge Graph becomes directly queryable

5. **Migration Strategy**:
   - Start with Rails + PostgreSQL traversal IDs
   - Migrate to SpiceDB backend for traversal IDs
   - Eventually move to auth service proxy model

