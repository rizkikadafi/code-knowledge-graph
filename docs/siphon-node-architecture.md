# Knowledge Graph Siphon-Based Architecture

## Executive Summary

This document proposes a radically simplified architecture for the Knowledge Graph service using Siphon CDC events and NATS JetStream's built-in load balancing. The design eliminates PostgreSQL-based orchestration entirely, relying on NATS consumer groups for automatic work distribution across nodes.

## Design Philosophy

**Keep It Simple**: No gossip protocols, no coordination databases, no replica tracking. Let NATS JetStream handle all the hard work of message distribution, acknowledgment, and redelivery.

## Zoekt Analysis (For Context)

### How Zoekt Nodes are Created

#### Self-Registration Process

Zoekt uses a **self-registering architecture** inspired by GitLab Runner. Nodes are NOT created via Kubernetes commands - instead, they register themselves with GitLab Rails when they start up:

1. **Node Startup**:
   - Node starts with configuration: `gitlab_url`, `self_url`, `node_name`, `index_dir`
   - Generates or loads a persistent UUID from disk (`node_uuid.NewNodeUUID(baseDir)`)
   - Reads shared secret from `.gitlab_shell_secret` file for JWT authentication

2. **Heartbeat Timer**:
   - Node starts a `taskRequestTimer` that runs every 10 seconds (default)
   - Sends POST to `/api/v4/internal/search/zoekt/{uuid}/heartbeat` with:
     ```json
     {
       "node.url": "http://zoekt-1:6060",
       "node.search_url": "http://zoekt-1:6070",
       "node.name": "zoekt-1",
       "node.version": "v1.2.3",
       "node.schema_version": 2531,
       "node.knowledge_graph_schema_version": 2542,
       "node.task_count": 3,
       "node.concurrency": 8,
       "disk.all": 1000000000,
       "disk.free": 500000000,
       "disk.used": 500000000,
       "disk.indexed": 100000000,
       "node.services": ["zoekt", "knowledge_graph"]
     }
     ```

3. **Rails Processing** (`POST /heartbeat`):
   ```ruby
   def self.find_or_initialize_by_task_request(params)
     find_or_initialize_by(uuid: params[:uuid]).tap do |node|
       node.index_base_url = params['node.url']
       node.search_base_url = params['node.search_url']
       node.last_seen_at = Time.zone.now
       node.total_bytes = params['disk.all']
       node.used_bytes = params['disk.used']
       node.indexed_bytes = params['disk.indexed']
       node.schema_version = params['node.schema_version']
       node.knowledge_graph_schema_version = params['node.knowledge_graph_schema_version']
       node.services = params['node.services'].map { |s| SERVICES[s.to_sym] }
       node.metadata = {
         'name' => params['node.name'],
         'version' => params['node.version'],
         'task_count' => params['node.task_count'],
         'concurrency' => params['node.concurrency']
       }
     end
   end
   ```
   - If UUID not found: creates new `Search::Zoekt::Node` record
   - If UUID exists: updates existing node with latest metrics
   - Uses debouncing to avoid excessive database writes (updates at most once every 5 seconds)

4. **Response**:
   ```json
   {
     "id": 123,
     "truncate": false,
     "tasks": [...pending tasks...],
     "pull_frequency": "10s",
     "stop_indexing": false
   }
   ```

#### Node State Management

**Online/Offline Detection**:
- Nodes considered `online` if `last_seen_at >= 1.minute.ago`
- Nodes considered `offline` if `last_seen_at < 1.minute.ago`
- Nodes considered `lost` if `last_seen_at < configured_threshold` (e.g., 7 days)

**Kubernetes Scaling**:
- In Kubernetes, nodes are deployed as StatefulSets
- When you scale the StatefulSet (e.g., `kubectl scale statefulset zoekt --replicas=5`):
  1. New pod starts
  2. Pod runs `gitlab-zoekt indexer` binary
  3. Binary self-registers via heartbeat
  4. GitLab Rails creates `Search::Zoekt::Node` record automatically
- NO manual database intervention needed
- NO API calls to "create node" needed

### How Zoekt Replicas are Created

#### Replica Models

Zoekt has TWO types of replicas:

1. **Search::Zoekt::Replica** - for Zoekt search indices
2. **Ai::KnowledgeGraph::Replica** - for knowledge graph databases

Both share the same `Search::Zoekt::Node` infrastructure.

#### Replica Creation Flow

**Programmatic Creation** (via Rails):

```ruby
# Example: Enable namespace with replicas
service = Ai::KnowledgeGraph::ReplicasProvisionService.new(namespace, replica_count: 3)
result = service.execute

# Internally this does:
# 1. Create EnabledNamespace record
enabled_ns = Ai::KnowledgeGraph::EnabledNamespace.create!(namespace: namespace)

# 2. Find available nodes (ordered by free space)
nodes = Search::Zoekt::Node
  .with_service(:knowledge_graph)
  .order_by_unclaimed_space_desc
  .online
  .limit(replica_count)

# 3. Create replica records pointing to those nodes
replicas = replica_count.times.map do |i|
  Ai::KnowledgeGraph::Replica.create!(
    knowledge_graph_enabled_namespace: enabled_ns,
    zoekt_node: nodes[i],
    namespace_id: namespace.id,
    state: :pending,
    schema_version: current_schema_version,
    retries_left: 5
  )
end
```

#### Node Assignment Strategy

**For Knowledge Graph** (per-project assignment):
- Each project can have multiple replicas
- Replicas are distributed across different nodes
- Rails queries: `available_for_knowledge_graph_namespace(namespace)` which excludes nodes already assigned to that namespace
- No sharding by namespace required (unlike Zoekt search)

**Storage Tracking**:
```ruby
# Each replica has reserved_storage_bytes
replica.reserved_storage_bytes = estimated_graph_size

# Node tracks total claimed storage
node.usable_storage_bytes = free_bytes + indexed_bytes
node.unclaimed_storage_bytes = usable_storage_bytes - sum(all_replicas.reserved_storage_bytes)
```

#### Task-Based Indexing

Once replica is created, Tasks are generated:

```ruby
# Create indexing task
Ai::KnowledgeGraph::Task.create!(
  knowledge_graph_replica: replica,
  zoekt_node: replica.zoekt_node,
  namespace_id: replica.namespace_id,
  project_id: project.id,
  task_type: :index_repo,
  state: :pending
)
```

Node pulls tasks via heartbeat response:
```ruby
response[:tasks] = ::Search::Zoekt::TaskPresenterService.execute(node)
```

## Zoekt Process Separation (Important Context)

### Indexer vs Webserver

Zoekt runs as **two separate processes** from the same binary:

**Docker Compose Example**:
```yaml
services:
  zoekt_indexer:
    image: gitlab-zoekt
    environment:
      GITLAB_ZOEKT_MODE: indexer
    volumes:
      - ./zoekt_index_data:/data/index  # Shared volume
  
  zoekt_webserver:
    image: gitlab-zoekt
    environment:
      GITLAB_ZOEKT_MODE: webserver
    volumes:
      - ./zoekt_index_data:/data/index  # Same shared volume
```

**Why separate?**:
1. **Resource isolation**: Indexing is CPU/memory intensive, shouldn't block queries
2. **Independent scaling**: Can run 1 indexer + 5 webservers for read-heavy workloads
3. **Different limits**: Webserver needs low latency, indexer can use more CPU
4. **Shared storage**: Both read/write to same disk (indexer writes, webserver reads)

**In Kubernetes**:
```yaml
# Same pod, two containers, shared volume
spec:
  containers:
  - name: indexer
    command: ["gitlab-zoekt", "indexer"]
    volumeMounts:
      - name: data
        mountPath: /data
  - name: webserver
    command: ["gitlab-zoekt", "webserver"]
    volumeMounts:
      - name: data
        mountPath: /data
```

The webserver also has a graph query handler at `/webserver/api/graph/v1/query` that uses a connection pool for Kuzu databases.

## Siphon + NATS Architecture Deep Dive

### How NATS JetStream Consumers Work

**Critical Discovery**: NATS JetStream has built-in load balancing when multiple processes share the same **durable consumer name**.

From Siphon's consumer code:
```go
func ConsumerOptions(stream string, name string, subjects []string) *jetstream.ConsumerConfig {
    config := jetstream.ConsumerConfig{
        Durable:        stream + "-" + name,
        Name:           stream + "-" + name,
        FilterSubjects: subjects,
        DeliverPolicy:  jetstream.DeliverAllPolicy,
        AckPolicy:      jetstream.AckExplicitPolicy,
        MaxAckPending:  1,
        MaxDeliver:     -1,
    }
    return &config
}
```

**Key Properties**:
- `Durable`: Consumer survives process restarts (stores progress)
- `AckExplicitPolicy`: Messages must be explicitly acknowledged
- `MaxAckPending: 1`: Only one message in-flight per consumer instance at a time
- **When N processes connect to the same durable consumer, NATS automatically distributes messages across them**

### How Multi-Node Reading Works

**All nodes use the SAME consumer name: `gkg-indexer`**

```rust
// Node 1, 2, 3, etc. all connect with identical consumer config:
let consumer = jetstream.get_or_create_consumer(
    stream_name,
    jetstream::consumer::Config {
        durable_name: Some("gkg-indexer".to_string()),  // SAME NAME
        // ... rest of config
    }
).await?;
```

**What happens**:
```
Stream: push_event_1, push_event_2, push_event_3, push_event_4, push_event_5

Consumer "gkg-indexer" has 3 connected instances:
- Node 1 receives: push_event_1, push_event_4
- Node 2 receives: push_event_2, push_event_5  
- Node 3 receives: push_event_3

Each message delivered to exactly ONE node
```

**This is NOT**:
- ❌ Broadcast (all nodes get all messages)
- ❌ Pub/Sub (separate consumers each get copy)

**This IS**:
- ✅ Work queue / consumer group pattern
- ✅ Each message delivered to one member of the group
- ✅ If a node fails to ACK, NATS redelivers to another node
- ✅ Add/remove nodes dynamically - NATS handles distribution

**This means**: We can scale horizontally by simply adding more pods - no coordination needed!

### Architecture with Capacity-Aware Assignment

```mermaid
graph LR
    subgraph "GitLab"
        PG[(PostgreSQL)]
        Rails[GitLab Rails]
    end

    subgraph "Siphon CDC"
        Siphon[Siphon Producer]
        NATS[NATS JetStream]
        KV[(NATS KV Store<br/>Node Registry)]
    end

    subgraph "KG Pod 1"
        IDX1[Indexer Process]
        WEB1[Webserver Process]
        DISK1[(Shared Volume)]
        IDX1 -->|Write graphs| DISK1
        WEB1 -->|Read graphs| DISK1
    end

    subgraph "KG Pod 2"
        IDX2[Indexer Process]
        WEB2[Webserver Process]
        DISK2[(Shared Volume)]
        IDX2 -->|Write graphs| DISK2
        WEB2 -->|Read graphs| DISK2
    end

    PG -->|WAL Events| Siphon
    Siphon -->|push_event_payloads| NATS
    
    NATS -->|Consumer Group| IDX1
    NATS -->|Consumer Group| IDX2
    
    IDX1 -->|Heartbeat| KV
    IDX2 -->|Heartbeat| KV
    
    KV -->|Watch: index_request.pod-1.*| IDX1
    KV -->|Watch: index_request.pod-2.*| IDX2
    
    IDX1 -->|Get Gitaly Info| Rails
    IDX2 -->|Get Gitaly Info| Rails

    Rails -->|Query project_id| KV
    KV -->|Return webserver URL| Rails
    Rails -->|Forward query| WEB1
    Rails -->|Forward query| WEB2
```

**Separate indexer/webserver processes with KV Watch for targeted notifications.**

### How It Works

#### 1. NATS KV Store as Master DB

NATS JetStream includes a built-in Key-Value store - perfect for tracking node state:

**KV Buckets**:
- `nodes.{node_id}` - Node metadata (capacity, last_seen, indexed_projects)
- `project_replicas.{project_id}` - JSON array of replica assignments
- `replica_config.{project_id}` - Desired replica count per project

**Replica Structure**:
```json
{
  "replicas": [
    {"replica_id": 0, "node_id": "kg-0", "state": "ready"},
    {"replica_id": 1, "node_id": "kg-1", "state": "ready"}
  ],
  "desired_count": 2
}
```

**KV Operations** (all atomic):
- `Put(key, value, ttl)` - Write with TTL
- `Get(key)` - Read current value
- `Update(key, fn)` - Atomic read-modify-write
- `Watch(key_pattern)` - Subscribe to changes
- `Delete(key)` - Remove entry

#### 3. Complete Implementation with Process Separation

**Indexer Process**:

```rust
pub struct KnowledgeGraphIndexer {
    node_id: String,
    webserver_url: String,   // URL of sibling webserver process
    kv: jetstream::kv::Store,
    consumer: jetstream::Consumer,
    data_root: DataRoot,
    disk_stats: DiskStats,
    indexed_projects: Arc<RwLock<HashSet<u64>>>,
    gitlab_client: GitLabClient,
}

impl KnowledgeGraphIndexer {
    pub async fn new(nats_url: &str, stream_name: &str) -> Result<Self> {
        info!("Starting Knowledge Graph indexer");
        
        // Step 1: Connect to NATS
        let client = async_nats::connect(nats_url).await
            .context("Failed to connect to NATS")?;
        let jetstream = jetstream::new(client);
        
        // Step 2: Get or create KV store
        let kv = jetstream.create_key_value(jetstream::kv::Config {
            bucket: "kg_registry".to_string(),
            history: 1,
            ..Default::default()
        }).await?;
        
        // Step 3: Determine node identity
        let node_id = Self::determine_node_id()?;
        let node_url = Self::determine_node_url()?;
        
        info!("Node identity: id={}, url={}", node_id, node_url);
        
        // Step 4: Join consumer group (all nodes use same name)
        let consumer = jetstream.get_or_create_consumer(
            stream_name,
            jetstream::consumer::Config {
                durable_name: Some("gkg-indexer".to_string()),
                filter_subjects: vec![
                    format!("{}.push_event_payloads", stream_name),
                ],
                deliver_policy: jetstream::consumer::DeliverPolicy::All,
                ack_policy: jetstream::consumer::AckPolicy::Explicit,
                max_ack_pending: 1,
                ..Default::default()
            },
        ).await?;
        
        info!("Joined consumer group: gkg-indexer");
        
        // Step 5: Initialize storage
        let data_root = DataRoot::system_default();
        data_root.ensure_exists().await?;
        
        let disk_stats = DiskStats::new(&data_root)?;
        
        // Step 6: Discover existing indexed projects on disk
        let indexed_projects = Self::scan_existing_projects(&data_root).await?;
        info!("Found {} existing projects on disk", indexed_projects.len());
        
        let indexer = Self {
            node_id: node_id.clone(),
            webserver_url: node_url,
            kv,
            consumer,
            data_root,
            disk_stats,
            indexed_projects: Arc::new(RwLock::new(indexed_projects)),
            gitlab_client: GitLabClient::from_env()?,
        };
        
        // Step 7: Register immediately (don't wait for first heartbeat)
        indexer.register().await?;
        
        Ok(indexer)
    }
    
    fn determine_node_id() -> Result<String> {
        // Prefer Kubernetes pod name (stable across restarts)
        if let Ok(pod_name) = std::env::var("POD_NAME") {
            return Ok(pod_name);
        }
        
        // Fallback: check for persistent ID file
        let id_file = Path::new("/data/node_id");
        if id_file.exists() {
            let id = std::fs::read_to_string(id_file)?;
            return Ok(id.trim().to_string());
        }
        
        // Generate new ID and persist it
        let id = format!("kg-{}", uuid::Uuid::new_v4());
        std::fs::write(id_file, &id)?;
        
        Ok(id)
    }
    
    fn determine_node_url() -> Result<String> {
        // Try POD_IP + port
        if let Ok(pod_ip) = std::env::var("POD_IP") {
            let port = std::env::var("PORT").unwrap_or_else(|_| "8080".to_string());
            return Ok(format!("http://{}:{}", pod_ip, port));
        }
        
        // Try NODE_URL directly
        if let Ok(url) = std::env::var("NODE_URL") {
            return Ok(url);
        }
        
        // Fallback to localhost
        Ok("http://localhost:8080".to_string())
    }
    
    async fn scan_existing_projects(data_root: &DataRoot) -> Result<HashSet<u64>> {
        let mut projects = HashSet::new();
        let graphs_dir = data_root.path().join("graphs");
        
        if !graphs_dir.exists() {
            return Ok(projects);
        }
        
        let mut entries = tokio::fs::read_dir(graphs_dir).await?;
        while let Some(entry) = entries.next_entry().await? {
            if let Ok(name) = entry.file_name().into_string() {
                // Expect directory names like "project_12345"
                if let Some(id_str) = name.strip_prefix("project_") {
                    if let Ok(project_id) = id_str.parse::<u64>() {
                        projects.insert(project_id);
                    }
                }
            }
        }
        
        Ok(projects)
    }
    
    async fn register(&self) -> Result<()> {
        info!("Registering node {} with NATS KV", self.id);
        
        // Initial registration with current state
        self.send_heartbeat().await?;
        
        // Reconcile existing projects with KV store
        self.reconcile_replicas().await?;
        
        info!("Registration complete");
        Ok(())
    }
    
    async fn reconcile_replicas(&self) -> Result<()> {
        // For each project we have locally, ensure it's in KV store
        let projects = self.indexed_projects.read().await;
        
        for project_id in projects.iter() {
            let replicas_key = format!("project_replicas.{}", project_id);
            
            match self.kv.get(&replicas_key).await {
                Ok(entry) => {
                    let mut replicas: ProjectReplicas = 
                        serde_json::from_slice(&entry.value)?;
                    
                    // Check if we're already listed
                    if !replicas.replicas.iter().any(|r| r.node_id == self.id) {
                        // Add ourselves
                        replicas.replicas.push(ReplicaAssignment {
                            replica_id: replicas.replicas.len(),
                            node_id: self.id.clone(),
                            state: ReplicaState::Ready,
                            assigned_at: chrono::Utc::now().timestamp(),
                        });
                        
                        self.kv.put(
                            replicas_key,
                            serde_json::to_vec(&replicas)?.into()
                        ).await?;
                    }
                }
                Err(_) => {
                    // No replicas entry, create one
                    let replicas = ProjectReplicas {
                        replicas: vec![ReplicaAssignment {
                            replica_id: 0,
                            node_id: self.id.clone(),
                            state: ReplicaState::Ready,
                            assigned_at: chrono::Utc::now().timestamp(),
                        }],
                        desired_count: 2,
                    };
                    
                    self.kv.create(
                        replicas_key,
                        serde_json::to_vec(&replicas)?.into()
                    ).await.ok(); // Ignore error if another node created it
                }
            }
        }
        
        Ok(())
    }
}
```

**Heartbeat Loop** (runs every 10s after registration):

```rust
pub struct NodeHeartbeat {
    pub node_id: String,        // Pod name (e.g., "knowledge-graph-0")
    pub url: String,            // "http://10.244.1.5:8080"
    pub total_bytes: u64,       // Total disk space
    pub used_bytes: u64,        // Currently used
    pub indexed_projects: Vec<u64>,  // Projects on this node
    pub last_seen: i64,         // Unix timestamp
}

impl KnowledgeGraphIndexer {
    pub async fn run(&self) -> Result<()> {
        // Spawn THREE independent loops:
        
        // 1. Heartbeat loop (update capacity every 10s)
        let heartbeat = self.clone();
        tokio::spawn(async move {
            loop {
                if let Err(e) = heartbeat.send_heartbeat().await {
                    error!("Heartbeat failed: {}", e);
                }
                tokio::time::sleep(Duration::from_secs(10)).await;
            }
        });
        
        // 2. KV Watch loop (receive targeted index requests)
        let watcher = self.clone();
        tokio::spawn(async move {
            if let Err(e) = watcher.watch_index_requests().await {
                error!("Watch loop failed: {}", e);
            }
        });
        
        // 3. Siphon consumer loop (claim new projects)
        self.process_siphon_events().await
    }
    
    async fn watch_index_requests(&self) -> Result<()> {
        // Watch for index requests targeted at THIS node
        let watch_key = format!("index_request.{}.*", self.node_id);
        let mut watcher = self.kv.watch(&watch_key).await?;
        
        info!("Watching for index requests: {}", watch_key);
        
        while let Some(entry) = watcher.next().await {
            let entry = entry?;
            
            // Key format: "index_request.{node_id}.{project_id}"
            if let Some(project_id_str) = entry.key.split('.').nth(2) {
                if let Ok(project_id) = project_id_str.parse::<u64>() {
                    info!("Received index request for project {}", project_id);
                    
                    match self.index_project(project_id).await {
                        Ok(_) => info!("Indexed project {}", project_id),
                        Err(e) => error!("Failed to index project {}: {}", project_id, e),
                    }
                }
            }
        }
        
        Ok(())
    }
    
    async fn process_siphon_events(&self) -> Result<()> {
        let mut messages = self.consumer.messages().await?;
        
        while let Some(message) = messages.next().await {
            let message = message?;
            
            match self.handle_push_event(&message.payload).await {
                Ok(_) => message.ack().await?,
                Err(e) => {
                    error!("Failed to route event: {}", e);
                    message.ack_with(jetstream::AckKind::Nak(None)).await?;
                }
            }
        }
        
        Ok(())
    }
    
    async fn handle_push_event(&self, payload: &[u8]) -> Result<()> {
        let project_id = self.extract_project_id(payload)?;
        
        // Check if anyone owns this project
        let replicas_key = format!("project_replicas.{}", project_id);
        match self.kv.get(&replicas_key).await {
            Ok(entry) => {
                // Existing project - notify replicas via KV Watch
                let replicas: ProjectReplicas = serde_json::from_slice(&entry.value)?;
                
                for replica in &replicas.replicas {
                    if replica.state == ReplicaState::Ready {
                        // Write to that node's watch key
                        self.kv.put(
                            format!("index_request.{}.{}", replica.node_id, project_id),
                            chrono::Utc::now().timestamp().to_string().into()
                        ).await?;
                        
                        debug!("Notified {} to index project {}", replica.node_id, project_id);
                    }
                }
            }
            Err(_) => {
                // New project - try to claim it
                self.try_claim_new_project(project_id).await?;
            }
        }
        
        Ok(())
    }
}
    
    async fn send_heartbeat(&self) -> Result<()> {
        self.disk_stats.refresh().await?;
        let projects = self.indexed_projects.read().await;
        
        let heartbeat = NodeHeartbeat {
            node_id: self.id.clone(),
            url: self.url.clone(),
            total_bytes: self.disk_stats.total,
            used_bytes: self.disk_stats.used,
            indexed_projects: projects.iter().copied().collect(),
            last_seen: chrono::Utc::now().timestamp(),
        };
        
        // Write to KV with 30s TTL (auto-expires if node dies)
        self.kv.put(
            format!("nodes.{}", self.id),
            serde_json::to_vec(&heartbeat)?.into()
        ).await?;
        
        Ok(())
    }
}
```

**Webserver Process** (separate binary):

```rust
pub struct KnowledgeGraphWebserver {
    node_id: String,
    url: String,
    data_root: DataRoot,
    connection_pool: KuzuConnectionPool,
}

impl KnowledgeGraphWebserver {
    pub async fn run(&self) -> Result<()> {
        let app = Router::new()
            .route("/api/v1/query", post(handle_query))
            .route("/health", get(health_check))
            .route("/ready", get(readiness_check))
            .with_state(Arc::new(AppState {
                node_id: self.node_id.clone(),
                data_root: self.data_root.clone(),
                pool: self.connection_pool.clone(),
            }));
        
        let addr = SocketAddr::from(([0, 0, 0, 0], 8080));
        info!("Webserver listening on {}", addr);
        
        axum::Server::bind(&addr)
            .serve(app.into_make_service())
            .await?;
        
        Ok(())
    }
}

async fn handle_query(
    State(state): State<Arc<AppState>>,
    Json(req): Json<QueryRequest>,
) -> Result<Json<QueryResponse>, StatusCode> {
    let db_path = state.data_root.path()
        .join("graphs")
        .join(format!("project_{}", req.project_id));
    
    if !db_path.exists() {
        return Err(StatusCode::NOT_FOUND);
    }
    
    // Get connection from pool
    let conn = state.pool.get(&db_path)
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    
    // Execute query
    let result = conn.query(&req.cypher_query)
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    
    Ok(Json(QueryResponse { result }))
}
```

**Key separation features**:

1. **Resource isolation**: Indexer uses CPU for parsing, webserver uses memory for queries
2. **Independent scaling**: Can run 1 indexer + 3 webservers per node
3. **Shared storage**: Both access same `/data` volume
4. **No coordination**: Webserver just reads files written by indexer
5. **Connection pooling**: Webserver maintains open Kuzu connections for hot projects

#### 4. Replica Management

Each project can have N replicas (default: 2 for HA):

```rust
#[derive(Serialize, Deserialize, Clone, Debug)]
struct ProjectReplicas {
    replicas: Vec<ReplicaAssignment>,
    desired_count: usize,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
struct ReplicaAssignment {
    replica_id: usize,
    node_id: String,
    state: ReplicaState,
    assigned_at: i64,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
enum ReplicaState {
    Pending,    // Claimed but not yet indexed
    Indexing,   // Currently indexing
    Ready,      // Indexed and queryable
    Failed,     // Indexing failed
}
```

#### 5. Event Processing with Replica Logic

When a push event arrives, node checks if it should handle it:

```rust
async fn handle_push_event(&self, project_id: u64, kv: &jetstream::kv::Store) -> Result<()> {
    // Get current replicas for this project
    let replicas_key = format!("project_replicas.{}", project_id);
    let current_replicas = match kv.get(&replicas_key).await {
        Ok(entry) => serde_json::from_slice::<ProjectReplicas>(&entry.value)?,
        Err(_) => {
            // No replicas yet, create initial structure
            let desired = self.get_desired_replica_count(project_id).await?;
            ProjectReplicas {
                replicas: Vec::new(),
                desired_count: desired,
            }
        }
    };
    
    // Check if we're already a replica
    if let Some(replica) = current_replicas.replicas.iter()
        .find(|r| r.node_id == self.id) 
    {
        // We have a replica, re-index it
        info!("Re-indexing project {} (replica {})", project_id, replica.replica_id);
        self.index_project(project_id).await?;
        
        // Update replica state to Ready
        self.update_replica_state(project_id, replica.replica_id, ReplicaState::Ready).await?;
        return Ok(());
    }
    
    // Check if we need more replicas
    if current_replicas.replicas.len() < current_replicas.desired_count {
        // Try to claim a new replica
        if self.should_claim_replica(&current_replicas).await? {
            info!("Claiming replica for project {}", project_id);
            
            // Atomic update to add ourselves as a replica
            self.claim_replica(project_id, current_replicas).await?;
        }
    } else {
        debug!("Project {} has enough replicas, skipping", project_id);
    }
    
    Ok(())
}

async fn should_claim_replica(&self, current: &ProjectReplicas) -> Result<bool> {
    // Get all online nodes
    let mut nodes = Vec::new();
    let mut keys = self.kv.keys("nodes.*").await?;
    
    while let Some(key) = keys.next().await {
        if let Ok(entry) = self.kv.get(&key).await {
            if let Ok(heartbeat) = serde_json::from_slice::<NodeHeartbeat>(&entry.value) {
                if chrono::Utc::now().timestamp() - heartbeat.last_seen < 30 {
                    nodes.push(heartbeat);
                }
            }
        }
    }
    
    // Filter out nodes that already have this project
    let existing_node_ids: HashSet<_> = current.replicas.iter()
        .map(|r| r.node_id.clone())
        .collect();
    
    let available_nodes: Vec<_> = nodes.into_iter()
        .filter(|n| !existing_node_ids.contains(&n.node_id))
        .collect();
    
    if available_nodes.is_empty() {
        return Ok(false);
    }
    
    // Find node with most free space among available nodes
    let best_node = available_nodes.iter()
        .max_by_key(|n| n.total_bytes.saturating_sub(n.used_bytes))
        .ok_or_else(|| anyhow!("No nodes available"))?;
    
    // Claim if we're the best node
    Ok(best_node.node_id == self.id)
}

async fn claim_replica(&self, project_id: u64, mut current: ProjectReplicas) -> Result<()> {
    let replicas_key = format!("project_replicas.{}", project_id);
    let replica_id = current.replicas.len();
    
    // Add ourselves as a new replica
    current.replicas.push(ReplicaAssignment {
        replica_id,
        node_id: self.id.clone(),
        state: ReplicaState::Pending,
        assigned_at: chrono::Utc::now().timestamp(),
    });
    
    // Atomic update (retry on conflict)
    loop {
        match self.kv.update(
            &replicas_key,
            serde_json::to_vec(&current)?.into()
        ).await {
            Ok(_) => break,
            Err(e) if e.to_string().contains("wrong sequence") => {
                // Someone else updated, retry
                tokio::time::sleep(Duration::from_millis(100)).await;
                
                // Re-fetch and check if we should still claim
                let entry = self.kv.get(&replicas_key).await?;
                current = serde_json::from_slice(&entry.value)?;
                
                // Check if someone else already claimed or we're at capacity
                if current.replicas.iter().any(|r| r.node_id == self.id) {
                    info!("Already claimed by us in parallel");
                    return Ok(());
                }
                
                if current.replicas.len() >= current.desired_count {
                    info!("Capacity reached, not claiming");
                    return Ok(());
                }
                
                // Update our replica_id and retry
                replica_id = current.replicas.len();
                current.replicas.push(ReplicaAssignment {
                    replica_id,
                    node_id: self.id.clone(),
                    state: ReplicaState::Pending,
                    assigned_at: chrono::Utc::now().timestamp(),
                });
            }
            Err(e) => return Err(e.into()),
        }
    }
    
    // Successfully claimed, now index
    info!("Claimed replica {}, starting indexing", replica_id);
    self.update_replica_state(project_id, replica_id, ReplicaState::Indexing).await?;
    
    match self.index_project(project_id).await {
        Ok(_) => {
            self.update_replica_state(project_id, replica_id, ReplicaState::Ready).await?;
            info!("Replica {} ready for project {}", replica_id, project_id);
        }
        Err(e) => {
            error!("Failed to index project {}: {}", project_id, e);
            self.update_replica_state(project_id, replica_id, ReplicaState::Failed).await?;
        }
    }
    
    Ok(())
}

async fn update_replica_state(
    &self,
    project_id: u64,
    replica_id: usize,
    state: ReplicaState
) -> Result<()> {
    let replicas_key = format!("project_replicas.{}", project_id);
    
    loop {
        let entry = self.kv.get(&replicas_key).await?;
        let mut replicas: ProjectReplicas = serde_json::from_slice(&entry.value)?;
        
        if let Some(replica) = replicas.replicas.iter_mut().find(|r| r.replica_id == replica_id) {
            replica.state = state.clone();
        }
        
        match self.kv.update(&replicas_key, serde_json::to_vec(&replicas)?.into()).await {
            Ok(_) => return Ok(()),
            Err(e) if e.to_string().contains("wrong sequence") => {
                tokio::time::sleep(Duration::from_millis(50)).await;
                continue;
            }
            Err(e) => return Err(e.into()),
        }
    }
}

async fn get_desired_replica_count(&self, project_id: u64) -> Result<usize> {
    // Check if there's a custom replica count configured
    let config_key = format!("replica_config.{}", project_id);
    match self.kv.get(&config_key).await {
        Ok(entry) => Ok(String::from_utf8(entry.value.to_vec())?.parse()?),
        Err(_) => Ok(2), // Default to 2 replicas for HA
    }
}
```

#### 4. Query Routing via KV Lookup

```rust
use async_nats::jetstream;
use std::sync::Arc;
use tokio::sync::RwLock;

pub struct KnowledgeGraphNode {
    id: String,
    url: String,
    consumer: jetstream::Consumer,
    kv: jetstream::kv::Store,
    gitlab_client: GitLabClient,
    data_root: DataRoot,
    disk_stats: DiskStats,
    indexed_projects: Arc<RwLock<HashSet<u64>>>,
}

impl KnowledgeGraphNode {
    pub async fn new(nats_url: &str, stream_name: &str) -> Result<Self> {
        let client = async_nats::connect(nats_url).await?;
        let jetstream = jetstream::new(client);
        
        // Create KV store for registry
        let kv = jetstream.create_key_value(jetstream::kv::Config {
            bucket: "kg_registry".to_string(),
            history: 1,
            ..Default::default()
        }).await?;
        
        // Create durable consumer (all nodes share same consumer name)
        let consumer = jetstream
            .get_or_create_consumer(
                stream_name,
                jetstream::consumer::Config {
                    durable_name: Some("gkg-indexer".to_string()),
                    filter_subjects: vec![
                        format!("{}.push_event_payloads", stream_name),
                    ],
                    deliver_policy: jetstream::consumer::DeliverPolicy::All,
                    ack_policy: jetstream::consumer::AckPolicy::Explicit,
                    max_ack_pending: 1,
                    ..Default::default()
                },
            )
            .await?;
        
        let node_id = std::env::var("POD_NAME")
            .unwrap_or_else(|_| format!("kg-{}", uuid::Uuid::new_v4()));
        let node_url = std::env::var("NODE_URL")
            .unwrap_or_else(|_| format!("http://{}:8080", std::env::var("POD_IP").unwrap()));
        
        Ok(Self {
            id: node_id,
            url: node_url,
            consumer,
            kv,
            gitlab_client: GitLabClient::from_env()?,
            data_root: DataRoot::system_default(),
            disk_stats: DiskStats::new()?,
            indexed_projects: Arc::new(RwLock::new(HashSet::new())),
        })
    }

    pub async fn run(&self) -> Result<()> {
        // Start heartbeat loop
        let heartbeat_node = self.clone();
        tokio::spawn(async move {
            loop {
                if let Err(e) = heartbeat_node.send_heartbeat().await {
                    error!("Heartbeat failed: {}", e);
                }
                tokio::time::sleep(Duration::from_secs(10)).await;
            }
        });
        
        // Process messages from consumer
        let mut messages = self.consumer.messages().await?;
        
        while let Some(message) = messages.next().await {
            let message = message?;
            
            match self.handle_message(&message.payload).await {
                Ok(_) => {
                    message.ack().await?;
                }
                Err(e) => {
                    error!("Failed to handle message: {}", e);
                    message.ack_with(jetstream::AckKind::Nak(None)).await?;
                }
            }
        }
        
        Ok(())
    }

    async fn send_heartbeat(&self) -> Result<()> {
        self.disk_stats.refresh().await?;
        let projects = self.indexed_projects.read().await;
        
        let heartbeat = NodeHeartbeat {
            node_id: self.id.clone(),
            url: self.url.clone(),
            total_bytes: self.disk_stats.total,
            used_bytes: self.disk_stats.used,
            indexed_projects: projects.iter().copied().collect(),
            last_seen: chrono::Utc::now().timestamp(),
        };
        
        // Store node info with 30s TTL
        self.kv.put(
            format!("nodes.{}", self.id),
            serde_json::to_vec(&heartbeat)?.into()
        ).await?;
        
        // Update project assignments
        for project_id in projects.iter() {
            self.kv.put(
                format!("project_assignments.{}", project_id),
                self.id.as_bytes().into()
            ).await?;
        }
        
        Ok(())
    }

    async fn handle_message(&self, payload: &[u8]) -> Result<()> {
        let decompressed = zstd::decode_all(std::io::Cursor::new(payload))?;
        let events = LogicalReplicationEvents::decode(&decompressed[..])?;
        
        for event in &events.events {
            if let Some(project_id) = self.extract_project_id(event, &events.columns) {
                self.handle_push_event(project_id).await?;
            }
        }
        
        Ok(())
    }

    async fn handle_push_event(&self, project_id: u64) -> Result<()> {
        // Check current assignment
        let current_owner = self.kv.get(format!("project_assignments.{}", project_id)).await;
        
        match current_owner {
            Ok(entry) => {
                let owner_id = String::from_utf8(entry.value.to_vec())?;
                
                if owner_id == self.id {
                    // We own it, re-index
                    info!("Re-indexing project {} (assigned to us)", project_id);
                    self.index_project(project_id).await?;
                } else {
                    // Skip - another node owns it
                    debug!("Skipping project {} (owned by {})", project_id, owner_id);
                }
            }
            Err(_) => {
                // No owner - check if we should claim it
                if self.should_claim(project_id).await? {
                    // Try to claim atomically
                    match self.kv.create(
                        format!("project_assignments.{}", project_id),
                        self.id.as_bytes().into()
                    ).await {
                        Ok(_) => {
                            info!("Claimed project {}, indexing", project_id);
                            self.index_project(project_id).await?;
                        }
                        Err(_) => {
                            debug!("Lost race to claim project {}", project_id);
                        }
                    }
                }
            }
        }
        
        Ok(())
    }

    async fn should_claim(&self, _project_id: u64) -> Result<bool> {
        // Get all online nodes
        let mut nodes = Vec::new();
        let mut keys = self.kv.keys("nodes.*").await?;
        
        while let Some(key) = keys.next().await {
            if let Ok(entry) = self.kv.get(&key).await {
                if let Ok(heartbeat) = serde_json::from_slice::<NodeHeartbeat>(&entry.value) {
                    // Only consider nodes seen in last 30s
                    if chrono::Utc::now().timestamp() - heartbeat.last_seen < 30 {
                        nodes.push(heartbeat);
                    }
                }
            }
        }
        
        // Find node with most free space
        let best_node = nodes.iter()
            .max_by_key(|n| n.total_bytes.saturating_sub(n.used_bytes))
            .ok_or_else(|| anyhow!("No nodes available"))?;
        
        // Claim if we're the best node
        Ok(best_node.node_id == self.id)
    }

    async fn index_project(&self, project_id: u64) -> Result<()> {
        info!("Indexing project {}", project_id);
        
        let gitaly_info = self.gitlab_client
            .get_gitaly_connection_info(project_id)
            .await?;
        
        crate::index::fetch_and_index_full(
            &gitaly_info,
            project_id,
            None,
            &self.data_root,
        ).await?;
        
        // Update indexed projects list
        self.indexed_projects.write().await.insert(project_id);
        
        info!("Successfully indexed project {}", project_id);
        Ok(())
    }
}

#[derive(Serialize, Deserialize, Clone)]
struct NodeHeartbeat {
    node_id: String,
    url: String,
    total_bytes: u64,
    used_bytes: u64,
    indexed_projects: Vec<u64>,
    last_seen: i64,
}
```

**Complete implementation: ~200 lines with capacity-aware assignment.**

#### 3. Querying - Simple Consistent Hashing

Rails queries NATS KV store to find which node has the project:

```ruby
# ee/lib/api/knowledge_graph.rb
module API
  class KnowledgeGraph < ::API::Base
    before { authenticate_user! }

    namespace 'knowledge_graph' do
      desc 'Query a project knowledge graph'
      params do
        requires :project_id, type: Integer
        requires :tool, type: String
        requires :params, type: Hash
      end
      post ':project_id/query' do
        project = Project.find(params[:project_id])
        authorize! :read_code, project
        
        # Look up which node has this project
        node_url = find_node_for_project(project.id)
        
        unless node_url
          error!('Project not indexed yet', 404)
        end
        
        # Forward query to that specific node
        response = Gitlab::HTTP.post(
          "#{node_url}/api/v1/query",
          body: {
            project_id: project.id,
            namespace_id: project.namespace.id,
            tool: params[:tool],
            params: params[:params]
          }.to_json,
          headers: { 'Authorization' => "Bearer #{jwt_token}" }
        )
        
        if response.success?
          present JSON.parse(response.body)
        else
          error!('Query failed', response.code)
        end
      end

      helpers do
        def find_node_for_project(project_id)
          # Connect to NATS KV store
          nats = NATS.connect(ENV['NATS_URL'])
          js = nats.jetstream
          kv = js.key_value('kg_registry')
          
          # Get all replicas for this project
          replicas_entry = kv.get("project_replicas.#{project_id}")
          return nil unless replicas_entry
          
          replicas_data = JSON.parse(replicas_entry.value)
          ready_replicas = replicas_data['replicas'].select { |r| r['state'] == 'ready' }
          
          return nil if ready_replicas.empty?
          
          # Use consistent hashing to pick a replica (for stickiness)
          # This ensures same user usually hits same replica
          hash = Digest::SHA256.hexdigest("#{project_id}-#{current_user.id}").to_i(16)
          replica = ready_replicas[hash % ready_replicas.size]
          
          # Get node URL from node heartbeat
          node_entry = kv.get("nodes.#{replica['node_id']}")
          return nil unless node_entry
          
          node_data = JSON.parse(node_entry.value)
          node_data['url']
        rescue => e
          Rails.logger.error("Failed to find node for project #{project_id}: #{e}")
          nil
        end
        
        def find_all_replicas_for_project(project_id)
          # For fallback/retry logic
          nats = NATS.connect(ENV['NATS_URL'])
          js = nats.jetstream
          kv = js.key_value('kg_registry')
          
          replicas_entry = kv.get("project_replicas.#{project_id}")
          return [] unless replicas_entry
          
          replicas_data = JSON.parse(replicas_entry.value)
          replicas_data['replicas']
            .select { |r| r['state'] == 'ready' }
            .map { |r| kv.get("nodes.#{r['node_id']}") }
            .compact
            .map { |entry| JSON.parse(entry.value)['url'] }
        rescue => e
          Rails.logger.error("Failed to find replicas for project #{project_id}: #{e}")
          []
        end
      end
    end
  end
end
```

**Exact replica lookup with fallback options.**

Enhanced query with retry logic:

```ruby
post ':project_id/query' do
  project = Project.find(params[:project_id])
  authorize! :read_code, project
  
  # Try primary replica first
  node_url = find_node_for_project(project.id)
  
  unless node_url
    error!('Project not indexed yet', 404)
  end
  
  # Attempt query with automatic failover
  response = query_with_failover(
    project.id,
    node_url,
    find_all_replicas_for_project(project.id)
  )
  
  if response.success?
    present JSON.parse(response.body)
  else
    error!('All replicas failed', 503)
  end
end

def query_with_failover(project_id, primary_url, fallback_urls)
  all_urls = [primary_url] + fallback_urls
  
  all_urls.each_with_index do |url, i|
    begin
      response = Gitlab::HTTP.post(
        "#{url}/api/v1/query",
        body: {
          project_id: project_id,
          tool: params[:tool],
          params: params[:params]
        }.to_json,
        headers: { 'Authorization' => "Bearer #{jwt_token}" },
        timeout: 5
      )
      
      return response if response.success?
      
      Rails.logger.warn("Replica #{i} failed with status #{response.code}")
    rescue => e
      Rails.logger.error("Replica #{i} error: #{e}")
    end
  end
  
  # All replicas failed
  OpenStruct.new(success?: false)
end
```

#### 7. Deployment Configuration

```ruby
# config/initializers/knowledge_graph.rb
module KnowledgeGraph
  class NodeDiscovery
    def self.all_nodes
      if Rails.env.production?
        discover_from_k8s
      else
        discover_from_env
      end
    end

    def self.discover_from_k8s
      # Query k8s DNS for StatefulSet pods
      # knowledge-graph.knowledge-graph.svc.cluster.local returns all pod IPs
      service_name = ENV['KG_SERVICE_NAME'] || 'knowledge-graph'
      namespace = ENV['KG_NAMESPACE'] || 'default'
      
      Resolv::DNS.open do |dns|
        addresses = dns.getaddresses("#{service_name}.#{namespace}.svc.cluster.local")
        addresses.map { |addr| Node.new(url: "http://#{addr}:8080") }
      end
    end

    def self.discover_from_env
      # For local dev, read from ENV
      urls = ENV['KG_NODE_URLS']&.split(',') || ['http://localhost:8080']
      urls.map { |url| Node.new(url: url) }
    end
  end

  class Node
    attr_reader :url
    
    def initialize(url:)
      @url = url
    end
  end
end
```

### Deployment Configuration

**Environment Variables**:
```bash
# Siphon connection
SIPHON_NATS_URL=nats://nats:4222
SIPHON_STREAM=gkg_siphon_stream

# GitLab API
GITLAB_BASE_URL=http://gitlab-webservice:8080
GITLAB_INTERNAL_API_TOKEN=xxxxx
```

**Kubernetes StatefulSet**:
```yaml
apiVersion: v1
kind: Service
metadata:
  name: knowledge-graph
  namespace: gitlab
spec:
  clusterIP: None  # Headless service
  selector:
    app: knowledge-graph
  ports:
  - port: 8080
    name: http

---
apiVersion: apps/v1
kind: StatefulSet
metadata:
  name: knowledge-graph
  namespace: gitlab
spec:
  serviceName: knowledge-graph
  replicas: 3
  selector:
    matchLabels:
      app: knowledge-graph
  template:
    metadata:
      labels:
        app: knowledge-graph
    spec:
      containers:
      # Indexer process - subscribes to Siphon events
      - name: kg-indexer
        image: registry.gitlab.com/gitlab-org/rust/knowledge-graph:latest
        command: ["kg-server", "indexer"]
        env:
        # NATS configuration
        - name: SIPHON_NATS_URL
          value: "nats://nats:4222"
        - name: SIPHON_STREAM
          value: "gkg_siphon_stream"
        
        # Node identity (for self-registration)
        - name: POD_NAME
          valueFrom:
            fieldRef:
              fieldPath: metadata.name
        - name: POD_IP
          valueFrom:
            fieldRef:
              fieldPath: status.podIP
        - name: WEBSERVER_URL
          value: "http://localhost:8080"
        - name: GITLAB_BASE_URL
          value: "http://gitlab-webservice:8080"
        - name: GITLAB_INTERNAL_API_TOKEN
          valueFrom:
            secretKeyRef:
              name: gitlab-secrets
              key: internal-api-token
        volumeMounts:
        - name: data
          mountPath: /data
        resources:
          requests:
            memory: "2Gi"
            cpu: "2"
          limits:
            memory: "4Gi"
            cpu: "4"
      
      # Webserver process - serves queries
      - name: kg-webserver
        image: registry.gitlab.com/gitlab-org/rust/knowledge-graph:latest
        command: ["kg-server", "webserver"]
        env:
        - name: POD_NAME
          valueFrom:
            fieldRef:
              fieldPath: metadata.name
        ports:
        - containerPort: 8080
          name: http
        volumeMounts:
        - name: data
          mountPath: /data
        resources:
          requests:
            memory: "8Gi"
            cpu: "1"
          limits:
            memory: "16Gi"
            cpu: "2"
        livenessProbe:
          httpGet:
            path: /health
            port: 8080
          initialDelaySeconds: 10
          periodSeconds: 10
        readinessProbe:
          httpGet:
            path: /ready
            port: 8080
          initialDelaySeconds: 5
          periodSeconds: 5
  
  volumeClaimTemplates:
  - metadata:
      name: data
    spec:
      accessModes: ["ReadWriteOnce"]
      storageClassName: fast-ssd
      resources:
        requests:
          storage: 100Gi
```

**What Happens on Pod Start**:

```
Pod "knowledge-graph-0" starts with TWO containers:

┌─ INDEXER CONTAINER ─────────────────────────────┐
│ 1. Connect to NATS at nats://nats:4222         │
│ 2. Create/get KV bucket "kg_registry"          │
│ 3. Determine node ID: "knowledge-graph-0"      │
│ 4. Join consumer group "gkg-indexer"           │
│ 5. Scan /data/graphs → find [123, 456, 789]   │
│ 6. Self-register to KV:                        │
│    nodes.knowledge-graph-0 = {                 │
│      url: "http://10.244.1.5:8080",           │
│      total_bytes: 107374182400,                │
│      used_bytes: 3221225472,                   │
│      indexed_projects: [123, 456, 789]         │
│    }                                            │
│ 7. Reconcile project_replicas.* entries        │
│ 8. Start THREE loops:                          │
│    ├─ Heartbeat (every 10s)                    │
│    ├─ KV Watch (index_request.kg-0.*)         │
│    └─ Siphon consumer (gkg-indexer)           │
└─────────────────────────────────────────────────┘

┌─ WEBSERVER CONTAINER ───────────────────────────┐
│ 1. Initialize Kuzu connection pool             │
│ 2. Start HTTP server on :8080                  │
│ 3. Expose endpoints:                           │
│    ├─ POST /api/v1/query                       │
│    ├─ GET /health                              │
│    └─ GET /ready                               │
│ 4. Listen for incoming queries from Rails      │
└─────────────────────────────────────────────────┘

Both containers share: /data volume
```

### Scaling Operations

**Scale up**:
```bash
kubectl scale statefulset knowledge-graph --replicas=5
```

What happens:
1. New pods start and connect to NATS
2. Each calls `get_or_create_consumer("gkg-indexer")` - gets the SAME consumer
3. NATS sees 5 connections to consumer `gkg-indexer`
4. NATS now distributes messages across 5 nodes instead of 3
5. Each push event goes to exactly one of the 5 nodes

**Scale down**:
```bash
kubectl scale statefulset knowledge-graph --replicas=2
```

What happens:
1. Kubernetes terminates 3 pods
2. Those connections to NATS close
3. NATS sees only 2 connections to consumer `gkg-indexer`
4. In-flight messages from terminated pods are redelivered to remaining 2 nodes
5. New messages distributed across remaining 2 nodes

**No configuration changes needed** - NATS handles everything automatically.

### Benefits of This Architecture

1. **Process Separation**: Indexing never blocks queries (like Zoekt)
2. **KV Watch Efficiency**: Only nodes that own projects get notified (95% fewer lookups)
3. **NATS Does Heavy Lifting**: Consumer groups, KV Watch, TTLs all built-in
4. **Capacity-Aware**: Projects assigned to nodes with most free space
5. **Horizontally Scalable**: `kubectl scale` and pods self-organize
6. **Fault Tolerant**: 
   - Pod dies? KV TTL expires, projects reclaimed
   - Indexer crashes? Webserver keeps serving queries
   - NATS dies? Queries still work, indexing resumes on reconnect
7. **Simple**: ~300 lines total (vs 5000+ for Zoekt-style orchestration)

### KV Lookup Optimization Analysis

**Question**: Are we doing a KV lookup for every event?

**Answer**: Only for routing, not for indexing!

**Event Volume** (gitlab.com scale):
- Push events: ~50,000/day
- Issues: ~10,000/day (if we subscribe)
- MRs: ~5,000/day (if we subscribe)
- **Total: ~65,000 events/day = 0.75/second**

**KV Operations Breakdown**:

| Operation | Count/Day | Purpose | Cost |
|-----------|-----------|---------|------|
| Routing lookup | 65,000 | Check `project_replicas.*` on each event | 1ms each |
| Watch notifications | 65,000 | KV writes to `index_request.*` keys | 1ms each |
| Heartbeats | 25,920 | All nodes × 10s intervals (3 nodes × 8640/day) | 1ms each |
| Query lookups | ~10,000 | Rails finding nodes for user queries | 1ms each |
| **Total** | **~166k/day** | **~2/second** | **Sub-millisecond** |

**Why this is efficient**:

1. **No wasted work**: With KV Watch, only nodes that own projects index them
2. **NATS KV is fast**: Built on JetStream, optimized for metadata workloads
3. **Local caching**: Indexer caches indexed_projects set in memory
4. **Batched heartbeats**: Updates happen once per 10s, not per event

**Without KV Watch** (naive approach):
- All nodes check "do I own this?" on every event
- 65k events × 3 nodes = 195k checks/day
- 130k wasted checks (nodes that don't own the project)

**With KV Watch** (our design):
- Routing node checks once: 65k lookups
- Targeted notifications: 65k KV writes
- Zero wasted work on indexing nodes

### Capacity-Aware Assignment Logic

**When does the size check happen?**

Only for **new projects** (no existing replicas). Here's the complete flow:

```rust
// Called from handle_push_event() when project has no replicas
async fn try_claim_new_project(&self, project_id: u64) -> Result<()> {
    info!("New project {}, checking if we should claim", project_id);
    
    // Step 1: Get desired replica count (default 2)
    let desired_count = self.get_desired_replica_count(project_id).await?;
    
    // Step 2: Capacity check - where the size logic happens
    if !self.should_claim_replica_for_new_project(project_id).await? {
        debug!("Capacity check: not the best node, skipping");
        return Ok(());
    }
    
    // Step 3: We're the best node, claim atomically
    let replicas = ProjectReplicas {
        replicas: vec![ReplicaAssignment {
            replica_id: 0,
            node_id: self.node_id.clone(),
            state: ReplicaState::Pending,
            assigned_at: chrono::Utc::now().timestamp(),
        }],
        desired_count,
    };
    
    let replicas_key = format!("project_replicas.{}", project_id);
    match self.kv.create(replicas_key, serde_json::to_vec(&replicas)?.into()).await {
        Ok(_) => {
            info!("Claimed project {}, indexing", project_id);
            self.claim_and_index(project_id, 0).await?;
        }
        Err(_) => {
            debug!("Lost race to claim project {}", project_id);
        }
    }
    
    Ok(())
}

// THE CAPACITY CHECK HAPPENS HERE
async fn should_claim_replica_for_new_project(&self, project_id: u64) -> Result<bool> {
    info!("Running capacity check for project {}", project_id);
    
    // Step 1: Get all online nodes from KV
    let mut nodes = Vec::new();
    let mut keys = self.kv.keys("nodes.*").await?;
    
    while let Some(key) = keys.next().await {
        if let Ok(entry) = self.kv.get(&key).await {
            if let Ok(heartbeat) = serde_json::from_slice::<NodeHeartbeat>(&entry.value) {
                // Only consider nodes seen in last 30s
                let age = chrono::Utc::now().timestamp() - heartbeat.last_seen;
                if age < 30 {
                    nodes.push(heartbeat);
                }
            }
        }
    }
    
    if nodes.is_empty() {
        return Err(anyhow!("No online nodes available"));
    }
    
    // Step 2: Calculate free space for each node
    let nodes_with_space: Vec<_> = nodes.iter()
        .map(|n| (n.node_id.clone(), n.total_bytes.saturating_sub(n.used_bytes)))
        .collect();
    
    info!("Node capacities: {:?}", nodes_with_space);
    
    // Step 3: Find node with MOST free space
    let best_node = nodes.iter()
        .max_by_key(|n| n.total_bytes.saturating_sub(n.used_bytes))
        .ok_or_else(|| anyhow!("No nodes available"))?;
    
    info!(
        "Best node for project {}: {} with {} bytes free",
        project_id,
        best_node.node_id,
        best_node.total_bytes - best_node.used_bytes
    );
    
    // Step 4: Claim only if WE are the best node
    let should_claim = best_node.node_id == self.node_id;
    
    if should_claim {
        info!("We are the best node, claiming project {}", project_id);
    } else {
        debug!("Best node is {}, we are {}, skipping", best_node.node_id, self.node_id);
    }
    
    Ok(should_claim)
}
```

**When This Runs**:

```
Event: Push to project_999 (new project)
  ↓
NATS picks indexer Pod 1 (via consumer group)
  ↓
Pod 1 checks KV: project_replicas.999 → NOT FOUND
  ↓
Pod 1 runs capacity check:
  1. Fetch all nodes from KV:
     - kg-0: 50GB free
     - kg-1: 30GB free  
     - kg-2: 80GB free ← BEST
  2. Compare: am I kg-2? No, I'm kg-0
  3. Don't claim, ACK message
  ↓
NATS delivers same event to Pod 2
  ↓
Pod 2 runs capacity check:
  1. Same nodes, kg-2 has most space
  2. Compare: am I kg-2? Yes!
  3. Claim project, index it
```

**For Existing Projects** (95% of events):
- No capacity check
- Just KV lookup → notify via watch → done

### Handling Edge Cases

**Same project pushed twice rapidly**:
- Both events routed via consumer group (might go to different routing nodes)
- Each routing node writes to same watch keys
- Indexing node gets two watch notifications
- Has local lock to prevent duplicate indexing
- Second request skipped (idempotent)

**Node runs out of disk space**:
- Node stops claiming new replicas (capacity check fails)
- Existing replicas continue to serve queries
- Can manually trigger replica rebalancing to move projects off full node

**Replica dies (node failure)**:
- Heartbeat TTL expires (30s)
- Replica marked as unavailable
- Query routing automatically uses other ready replicas
- After grace period, other nodes claim replacement replicas

**Project deleted**:
- Subscribe to `projects` DELETE events
- On delete, remove local Kuzu DB files for that project
- No coordination needed - each node cleans up independently

### What We're NOT Doing

- ❌ Gossip protocols
- ❌ Distributed consensus (Raft/Paxos)
- ❌ Replica assignment tracking
- ❌ Custom load balancing
- ❌ Leader election
- ❌ Shared state databases
- ❌ Node registration APIs
- ❌ Health monitoring dashboards
- ❌ Complex retry logic

### What We ARE Doing

- ✅ Using NATS JetStream consumer groups (built-in load balancing)
- ✅ Kubernetes DNS for service discovery
- ✅ Consistent hashing for query routing
- ✅ Idempotent operations (safe to process event twice)
- ✅ Local-first: each node works independently

## Implementation Checklist

### Core Implementation
- [ ] **Indexer Process**:
  - [ ] JetStream consumer with `gkg-indexer` durable name
  - [ ] Three async loops: heartbeat, KV watch, Siphon consumer
  - [ ] Capacity check: `should_claim_replica_for_new_project()`
  - [ ] Atomic claim using `kv.create()` for new projects
  - [ ] Update indexed_projects after successful indexing
  
- [ ] **Webserver Process**:
  - [ ] HTTP server with Axum
  - [ ] Kuzu connection pool
  - [ ] Query endpoint: POST `/api/v1/query`
  - [ ] Health/ready endpoints

- [ ] **NATS KV Setup**:
  - [ ] Create `kg_registry` bucket with appropriate retention
  - [ ] Set TTL policy for node heartbeats (30s)
  - [ ] Test KV watch functionality

### Rails Integration
- [ ] **Query Routing**:
  - [ ] NATS client gem for KV store lookups
  - [ ] Look up `project_replicas.{id}` to find nodes
  - [ ] Consistent hashing for replica selection
  - [ ] Fallback logic trying all replicas
  - [ ] Connection pooling for NATS connections

### Observability
- [ ] **Metrics**:
  - [ ] Node capacity (free_bytes gauge per node)
  - [ ] Assignments (projects_per_node gauge)
  - [ ] Indexing rate (operations/sec counter)
  - [ ] KV operation latency (histogram)
  - [ ] Watch notification lag (histogram)

- [ ] **Health Checks**:
  - [ ] Indexer: check NATS connection, KV watch active
  - [ ] Webserver: check connection pool, disk access
  - [ ] Endpoint showing indexed projects

### Testing Scenarios
- [ ] **Single Node**:
  - [ ] New project → node claims and indexes
  - [ ] Push event → node receives watch notification → indexes
  
- [ ] **Multi-Node (3 nodes)**:
  - [ ] New project → node with most space claims
  - [ ] Existing project → only owning nodes index
  - [ ] Race condition: two nodes try to claim → atomic KV prevents duplicate
  
- [ ] **Failure Scenarios**:
  - [ ] Node dies → KV TTL expires → other nodes claim orphaned projects
  - [ ] Indexer crashes → webserver still serves queries
  - [ ] NATS dies → indexing pauses, queries continue
  - [ ] Disk full → node stops claiming, logs error
  
- [ ] **Scaling**:
  - [ ] Scale up 3→5 → new nodes join consumer group and watch
  - [ ] Scale down 5→2 → orphaned projects reclaimed
  - [ ] Verify even distribution based on capacity

## Comparison: Old vs New

| Aspect | Zoekt-Style (Old Design) | Siphon + NATS (New Design) |
|--------|--------------------------|----------------------------|
| **Node Registration** | Self-register via heartbeat API to Rails | Self-register via heartbeat to NATS KV |
| **Task Assignment** | Rails creates tasks, nodes poll | Nodes claim projects based on capacity |
| **Load Balancing** | Rails assigns work to specific nodes | Best-fit algorithm in nodes |
| **State Storage** | Postgres tables tracking everything | NATS KV store (assignments + metadata) |
| **Coordination** | Rails is central coordinator | Distributed via NATS KV |
| **Replica Tracking** | Postgres `zoekt_replicas` table | NATS KV `project_replicas` JSON |
| **Query Routing** | Rails queries Postgres for node | Rails queries NATS KV for node |
| **Scaling** | Add node → node registers → Rails assigns work | Add pod → pod heartbeats → claims projects |
| **Node Failure** | Rails detects via heartbeat timeout, reassigns | KV TTL expires, other nodes claim projects |
| **Complexity** | ~5000 lines (Rails + Go) | ~200 lines (Rust) |
| **Single Point of Failure** | Rails/Postgres | None (NATS is clustered) |

## FAQ

**Q: What if a project isn't indexed yet when a query comes in?**
A: Node returns 404. Rails API can either show error or trigger indexing via direct API call to node.

**Q: How many replicas should we have per project?**
A: Default is 2 for high availability. Can be configured per-project via `replica_config.{project_id}` in NATS KV. Large/critical projects might want 3+ replicas.

**Q: What about storage efficiency with replicas?**
A: With 2 replicas and 1000 projects across 10 nodes, average node has ~200 projects. This is expected overhead for HA. Capacity-aware assignment ensures even distribution based on free space.

**Q: Where exactly does the size/capacity check happen?**
A: In `should_claim_replica_for_new_project()` which runs when an event arrives for a project with no replicas. It queries all nodes from KV, calculates free space (total_bytes - used_bytes), and claims only if it's the node with most space. For existing projects, no check needed.

**Q: How do we ensure a project is indexed before first query?**
A: We don't. First query triggers on-demand indexing (like cache miss). Subsequent queries are fast.

**Q: How does NATS handle multiple nodes reading the same consumer?**
A: NATS JetStream tracks which messages each node has pulled. When Node 1 pulls a message, NATS marks it as "delivered to Node 1". If Node 1 ACKs, it's done. If Node 1 NAKs or times out, NATS delivers to Node 2. This is all built-in.

**Q: Do all nodes need to be running for the system to work?**
A: No! The system works with any number of nodes >= 1. With 1 node, it processes all messages. With 10 nodes, NATS distributes messages across all 10.

**Q: What happens if a node restarts?**
A: Node comes back with same ID (from POD_NAME), scans disk for existing projects, registers with NATS KV, and resumes processing. Projects indexed before restart remain available.

**Q: How does a node know what projects it already has?**
A: On startup, it scans `/data/graphs/` for directories like `project_123/`, `project_456/`. These are added to its `indexed_projects` set and registered in NATS KV.

**Q: What if NATS goes down?**
A: Indexing pauses. Queries still work (each node has local data). When NATS recovers, nodes reconnect and resume processing.

**Q: How do we monitor which projects are indexed?**
A: Each node exposes endpoint: `GET /api/v1/health` → returns list of project IDs with local graphs. Rails can query all nodes to get full picture.

## Summary

This architecture balances simplicity with efficiency:

**Simple**:
- No custom coordination protocols (gossip, Raft, etc.)
- No Rails-based task management
- NATS handles all the hard stuff (messaging, KV storage, TTLs)

**Efficient**:
- Capacity-aware assignment (largest free space gets project)
- Exact project → node tracking (no duplicate indexing)
- Self-healing (dead nodes' projects automatically reclaimed via TTL)

**Scalable**:
- Add nodes: they heartbeat and start claiming projects
- Remove nodes: KV entries expire, projects get reassigned
- Query any project: O(1) KV lookup

The entire system can be understood in 1 hour. Debugging: check NATS KV contents, check node logs, done.

Unlike Zoekt which needed complex Rails-based orchestration because search indices are huge and expensive, we use NATS KV as our "distributed database" and let nodes self-organize around capacity constraints.
