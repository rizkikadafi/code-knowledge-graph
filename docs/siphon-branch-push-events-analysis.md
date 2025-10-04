# Siphon Branch Push Events - Analysis and Implementation Guide

## Executive Summary

This document outlines the research findings and implementation strategy for subscribing to Git branch push events from GitLab using Siphon CDC (Change Data Capture) in the Knowledge Graph HTTP server.

**Key Finding**: Push events from Siphon only contain `project_id` and commit metadata, but NOT the Gitaly connection details (address, token, storage, repository path) needed to actually fetch and index the repository.

**Solution**: 
1. Subscribe to `events` and `push_event_payloads` tables via Siphon to detect push events
2. When a branch push is detected, call a new GitLab API endpoint to get complete `GitalyConnectionInfo` for that project
3. GitLab constructs the connection info using existing `Gitlab::GitalyClient.connection_data()` (same as Zoekt tasks)
4. Trigger re-indexing with the received connection info

This mirrors how the current task-based system works but is triggered by Siphon CDC events instead of manual task creation.

## Current State Analysis

### Existing Siphon Integration

The knowledge-graph project already has a functioning Siphon listener in `http-server-deployed`:

**Current Configuration:**
- **NATS URL**: `nats://127.0.0.1:4222`
- **Stream**: `gkg_siphon_stream`
- **Current Subjects**: `projects`, `namespaces`, `project_repositories`, `routes`, `shards`

**Existing Components:**
1. `crates/http-server-deployed/src/siphon_listener.rs` - NATS subscriber
2. `crates/http-server-deployed/src/siphon_proto.rs` - Protobuf definitions
3. `crates/http-server-deployed/build.rs` - Protobuf compilation

The listener:
- Connects to NATS JetStream
- Subscribes to configured subjects
- Decompresses zstd payloads
- Decodes `LogicalReplicationEvents` 
- Logs event details (INSERT/UPDATE/DELETE operations)

### GitLab Push Event Architecture

GitLab stores push events across two related tables:

#### 1. `events` Table
```sql
CREATE TABLE events (
    id bigint NOT NULL,
    project_id bigint,
    author_id bigint NOT NULL,
    created_at timestamp with time zone NOT NULL,
    updated_at timestamp with time zone NOT NULL,
    action smallint NOT NULL,        -- 5 = pushed
    target_type character varying,
    target_id bigint,
    group_id bigint,
    fingerprint bytea,
    imported_from smallint DEFAULT 0 NOT NULL,
    personal_namespace_id bigint
);
```

**Action Enum Values** (`app/models/event.rb`):
- `created: 1`
- `updated: 2`
- `closed: 3`
- `reopened: 4`
- **`pushed: 5`** ← Push events
- `commented: 6`
- `merged: 7`
- `joined: 8`
- `left: 9`
- `destroyed: 10`
- `expired: 11`
- `approved: 12`

#### 2. `push_event_payloads` Table
```sql
CREATE TABLE push_event_payloads (
    event_id bigint NOT NULL,           -- FK to events.id
    commit_count bigint NOT NULL,
    action smallint NOT NULL,           -- 0=created, 1=removed, 2=pushed
    ref_type smallint NOT NULL,         -- 0=branch, 1=tag
    commit_from bytea,                  -- Before SHA
    commit_to bytea,                    -- After SHA
    ref text,                           -- Branch/tag name (e.g., "main", "feature/xyz")
    commit_title character varying(70),
    ref_count integer,
    project_id bigint
);
```

**PushEventPayload Action Enum** (`app/models/push_event_payload.rb`):
- `created: 0` - New branch/tag created
- `removed: 1` - Branch/tag deleted
- `pushed: 2` - Push to existing ref

**PushEventPayload RefType Enum**:
- `branch: 0` - Branch push
- `tag: 1` - Tag push

### Current Siphon Setup in GitLab

GitLab has already configured Siphon for several tables in ClickHouse:

**Existing Siphon Tables:**
- `siphon_events` ✅ (includes push events with action=5)
- `siphon_projects` ✅
- `siphon_namespaces` ✅
- `siphon_merge_requests` ✅
- `siphon_bulk_import_entities` ✅
- `siphon_group_audit_events` ✅
- **`siphon_push_event_payloads`** ❌ (NOT YET CONFIGURED)

## Implementation Strategy

### Phase 1: Add Push Event Payloads to Siphon (GitLab Side)

#### Step 1.1: Generate ClickHouse Table for push_event_payloads

GitLab provides a generator for Siphon tables:

```bash
cd /Users/angelo.rivera/gitlab/knowledge-graph-workspace/gdk/gitlab
rails generate gitlab:click_house:siphon push_event_payloads
```

This will create:
- `db/click_house/migrate/main/TIMESTAMP_create_siphon_push_event_payloads.rb`

Expected schema:
```sql
CREATE TABLE IF NOT EXISTS siphon_push_event_payloads (
    event_id Int64,
    commit_count Int64,
    action Int8,
    ref_type Int8,
    commit_from Nullable(String),
    commit_to Nullable(String),
    ref Nullable(String),
    commit_title Nullable(String),
    ref_count Nullable(Int64),
    project_id Int64,
    _siphon_replicated_at DateTime64(6, 'UTC') DEFAULT now(),
    _siphon_deleted Bool DEFAULT FALSE
)
ENGINE = ReplacingMergeTree(_siphon_replicated_at, _siphon_deleted)
PRIMARY KEY event_id
```

#### Step 1.2: Update Siphon Configuration

Update `/Users/angelo.rivera/gitlab/knowledge-graph-workspace/siphon/config.yml`:

```yaml
table_mapping:
  - table: projects
    schema: public
    subject: projects
  - table: namespaces
    schema: public
    subject: namespaces
  - table: project_repositories
    schema: public
    subject: project_repositories
  - table: routes
    schema: public
    subject: routes
  - table: shards
    schema: public
    subject: shards
  - table: events                    # ADD THIS
    schema: public
    subject: events
  - table: push_event_payloads       # ADD THIS
    schema: public
    subject: push_event_payloads
```

#### Step 1.3: Grant Permissions to Siphon User

Run in PostgreSQL:

```sql
-- Grant SELECT on new tables for replication
GRANT SELECT ON public.events TO siphon;
GRANT SELECT ON public.push_event_payloads TO siphon;

-- Add tables to publication
ALTER PUBLICATION siphon_publication_main_1 
  ADD TABLE public.events,
  ADD TABLE public.push_event_payloads;
```

### Phase 2: Update Knowledge Graph Listener (Rust Side)

#### Step 2.1: Update Environment Configuration

Update `crates/http-server-deployed/src/main.rs`:

```rust
fn start_siphon_listener() {
    // ... existing code ...
    
    let subjects_env = std::env::var("SIPHON_SUBJECTS")
        .unwrap_or_else(|_| "projects,namespaces,project_repositories,routes,shards,events,push_event_payloads".to_string());
    
    // ... rest remains the same ...
}
```

Or set environment variable:
```bash
export SIPHON_SUBJECTS="projects,namespaces,project_repositories,routes,shards,events,push_event_payloads"
```

#### Step 2.2: Add Branch Push Event Handler

Create `crates/http-server-deployed/src/siphon_listener/branch_push_handler.rs`:

```rust
use crate::siphon_proto::siphon::v1::{ReplicationEvent, LogicalReplicationEvents};
use tracing::info;

#[derive(Debug)]
pub struct BranchPushEvent {
    pub event_id: i64,
    pub project_id: Option<i64>,
    pub author_id: i64,
    pub ref_name: Option<String>,
    pub ref_type: RefType,
    pub action: PushAction,
    pub commit_from: Option<String>,
    pub commit_to: Option<String>,
    pub commit_count: i64,
    pub commit_title: Option<String>,
    pub created_at: String,
}

#[derive(Debug, Clone, Copy)]
pub enum RefType {
    Branch = 0,
    Tag = 1,
}

#[derive(Debug, Clone, Copy)]
pub enum PushAction {
    Created = 0,
    Removed = 1,
    Pushed = 2,
}

pub struct BranchPushProcessor {
    events_cache: std::collections::HashMap<i64, EventInfo>,
}

#[derive(Clone, Debug)]
struct EventInfo {
    project_id: Option<i64>,
    author_id: i64,
    created_at: String,
}

impl BranchPushProcessor {
    pub fn new() -> Self {
        Self {
            events_cache: std::collections::HashMap::new(),
        }
    }

    pub fn process_events(&mut self, events: &LogicalReplicationEvents) {
        if events.table == "events" {
            self.process_event_table(events);
        } else if events.table == "push_event_payloads" {
            self.process_push_payloads(events);
        }
    }

    fn process_event_table(&mut self, events: &LogicalReplicationEvents) {
        for event in &events.events {
            let fields = collect_fields(event, &events.columns);
            
            if let Some(action) = fields.get("action").and_then(|v| v.parse::<i8>().ok()) {
                if action == 5 { // pushed action
                    if let Some(event_id) = fields.get("id").and_then(|v| v.parse::<i64>().ok()) {
                        self.events_cache.insert(event_id, EventInfo {
                            project_id: fields.get("project_id").and_then(|v| v.parse().ok()),
                            author_id: fields.get("author_id").and_then(|v| v.parse().ok()).unwrap_or(0),
                            created_at: fields.get("created_at").cloned().unwrap_or_default(),
                        });
                    }
                }
            }
        }
    }

    fn process_push_payloads(&mut self, events: &LogicalReplicationEvents) {
        for event in &events.events {
            let fields = collect_fields(event, &events.columns);
            
            if let Some(event_id) = fields.get("event_id").and_then(|v| v.parse::<i64>().ok()) {
                let ref_type_val = fields.get("ref_type").and_then(|v| v.parse::<i8>().ok()).unwrap_or(0);
                let ref_type = if ref_type_val == 1 { RefType::Tag } else { RefType::Branch };
                
                // Only process branch events
                if matches!(ref_type, RefType::Branch) {
                    let event_info = self.events_cache.get(&event_id);
                    
                    let push_event = BranchPushEvent {
                        event_id,
                        project_id: event_info.and_then(|e| e.project_id)
                            .or_else(|| fields.get("project_id").and_then(|v| v.parse().ok())),
                        author_id: event_info.map(|e| e.author_id).unwrap_or(0),
                        ref_name: fields.get("ref").cloned(),
                        ref_type,
                        action: match fields.get("action").and_then(|v| v.parse::<i8>().ok()).unwrap_or(2) {
                            0 => PushAction::Created,
                            1 => PushAction::Removed,
                            _ => PushAction::Pushed,
                        },
                        commit_from: fields.get("commit_from").cloned(),
                        commit_to: fields.get("commit_to").cloned(),
                        commit_count: fields.get("commit_count").and_then(|v| v.parse().ok()).unwrap_or(0),
                        commit_title: fields.get("commit_title").cloned(),
                        created_at: event_info.map(|e| e.created_at.clone()).unwrap_or_default(),
                    };
                    
                    self.handle_branch_push(push_event);
                }
            }
        }
    }

    fn handle_branch_push(&self, event: BranchPushEvent) {
        info!(
            project_id = ?event.project_id,
            author_id = event.author_id,
            branch = ?event.ref_name,
            action = ?event.action,
            commit_from = ?event.commit_from,
            commit_to = ?event.commit_to,
            commit_count = event.commit_count,
            "Branch push event received"
        );
        
        // TODO: Trigger knowledge graph re-indexing here
        // For example:
        // - Queue indexing job for this project
        // - Trigger incremental update if commit_to is available
        // - Update project metadata in database
    }
}

fn collect_fields(event: &ReplicationEvent, column_names: &[String]) -> std::collections::HashMap<String, String> {
    use crate::siphon_proto::siphon::v1::value;
    
    let mut map = std::collections::HashMap::new();
    for column in &event.columns {
        if let Some(name) = column_names.get(column.column_index as usize) {
            let value = column.value.as_ref().map(|v| {
                match v.value.as_ref() {
                    Some(value::Value::StringValue(s)) => s.clone(),
                    Some(value::Value::Int64Value(i)) => i.to_string(),
                    Some(value::Value::Int16Value(i)) => i.to_string(),
                    _ => "NULL".to_string(),
                }
            }).unwrap_or_else(|| "NULL".to_string());
            map.insert(name.clone(), value);
        }
    }
    map
}
```

#### Step 2.3: Integrate Handler into Main Listener

Update `crates/http-server-deployed/src/siphon_listener.rs`:

```rust
// Add at top
mod branch_push_handler;
use branch_push_handler::BranchPushProcessor;

// Modify run_subject to maintain processor state
async fn run_subject(client: Client, stream_name: String, subject: String) -> Result<()> {
    let full_subject = format!("{}.{}", stream_name, subject);
    let mut subscription = client
        .subscribe(full_subject.clone())
        .await
        .with_context(|| format!("subscribing to subject {full_subject}"))?;

    info!(subject = %full_subject, "listening for Siphon events");

    let mut processor = BranchPushProcessor::new();

    while let Some(message) = subscription.next().await {
        if let Err(err) = handle_message(&full_subject, &message.payload, &mut processor) {
            warn!(?err, subject = %full_subject, "failed to handle Siphon message");
        }
    }

    Err(anyhow!("subscription for {full_subject} closed"))
}

fn handle_message(subject: &str, payload: &[u8], processor: &mut BranchPushProcessor) -> Result<()> {
    let decompressed = zstd::decode_all(Cursor::new(payload))
        .with_context(|| format!("decompressing payload from subject {subject}"))?;

    let events = LogicalReplicationEvents::decode(&decompressed[..])
        .with_context(|| format!("decoding LogicalReplicationEvents for subject {subject}"))?;

    log_event(subject, &events);
    processor.process_events(&events);
    
    Ok(())
}
```

### Phase 3: Get Gitaly Connection Info from GitLab API

**Critical Challenge**: When we receive push events from Siphon, we only get the `project_id`. However, to actually fetch and index the repository, we need `GitalyConnectionInfo`:

```rust
pub struct GitalyConnectionInfo {
    pub address: String,      // e.g., "unix:/path/to/gitaly.socket" or "tcp://gitaly.example.com:8075"
    pub token: Option<String>, // Gitaly authentication token
    pub storage: String,       // Storage name (e.g., "default")
    pub path: String,          // Repository disk path (e.g., "@hashed/6b/86/6b86b273ff...")
}
```

This is constructed in GitLab via:
```ruby
# ee/app/services/search/zoekt/task_serializer_service.rb
def gitaly_payload(project)
  repository_storage = project.repository_storage  # "default"
  connection_info = Gitlab::GitalyClient.connection_data(repository_storage)  # {address, token}
  repository_path = "#{project.repository.disk_path}.git"  # "@hashed/..."
  
  { GitalyConnectionInfo: {
      Address: connection_info['address'],
      Token: connection_info['token'],
      Storage: repository_storage,
      Path: repository_path
  }}
end
```

**Why not cache from Siphon?** The Gitaly connection info comes from Rails configuration (`Gitlab::GitalyClient.connection_data`), not from database tables. Different storages can have different addresses, and Rails handles complex logic like unix socket path resolution.

**Solution**: Create an internal GitLab API endpoint that returns Gitaly connection info for a project, similar to how task serialization works.

#### Step 3.1: Add GitLab Internal API Endpoint (Rails Side)

Create `ee/app/controllers/api/internal/knowledge_graph_controller.rb`:

```ruby
module API
  module Internal
    class KnowledgeGraphController < Grape::API::Instance
      before { authenticate_by_gitlab_shell_or_internal_api_token! }

      namespace 'internal' do
        namespace 'knowledge_graph' do
          desc 'Get Gitaly connection info for a project' do
            detail 'Returns Gitaly connection information needed to fetch and index a repository'
          end
          params do
            requires :project_id, type: Integer, desc: 'Project ID'
          end
          get 'gitaly_connection_info' do
            project = Project.find_by_id(params[:project_id])
            
            not_found!('Project') unless project
            
            # Reuse the same logic as Zoekt task serialization
            gitaly_info = build_gitaly_connection_info(project)
            
            if gitaly_info[:GitalyConnectionInfo].blank?
              error!('Repository not found or not accessible', 404)
            end
            
            present gitaly_info, with: Entities::GitalyConnectionInfo
          end
        end
      end

      helpers do
        def build_gitaly_connection_info(project)
          return {} if ::Search::Zoekt.missing_repo?(project)

          repository_storage = project.repository_storage
          connection_info = Gitlab::GitalyClient.connection_data(repository_storage)
          repository_path = "#{project.repository.disk_path}.git"
          address = connection_info['address']

          # Support relative unix: connection strings (same as task_serializer_service.rb)
          if address.match?(%r{\Aunix:[^/.]})
            path = address.split('unix:').last
            address = "unix:#{Rails.root.join(path)}"
          end

          {
            GitalyConnectionInfo: {
              Address: address,
              Token: connection_info['token'],
              Storage: repository_storage,
              Path: repository_path
            }
          }
        end
      end
    end
  end
end
```

And add the entity in `ee/app/entities/gitaly_connection_info.rb`:

```ruby
module API
  module Entities
    class GitalyConnectionInfo < Grape::Entity
      expose :GitalyConnectionInfo, documentation: { type: 'object' } do
        expose :Address, documentation: { type: 'string' }
        expose :Token, documentation: { type: 'string' }
        expose :Storage, documentation: { type: 'string' }
        expose :Path, documentation: { type: 'string' }
      end
    end
  end
end
```

Add route in `lib/api/internal.rb` (or appropriate routing file):

```ruby
mount ::API::Internal::KnowledgeGraphController
```

#### Step 3.2: Add GitLab API Client (Rust Side)

Create `crates/http-server-deployed/src/gitlab_client.rs`:

```rust
use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use crate::types::GitalyConnectionInfo;

#[derive(Clone)]
pub struct GitLabClient {
    base_url: String,
    internal_token: String,
}

#[derive(Debug, Deserialize)]
struct GitalyConnectionResponse {
    #[serde(rename = "GitalyConnectionInfo")]
    gitaly_connection_info: GitalyConnectionInfoResponse,
}

#[derive(Debug, Deserialize)]
struct GitalyConnectionInfoResponse {
    #[serde(rename = "Address")]
    address: String,
    #[serde(rename = "Token")]
    token: Option<String>,
    #[serde(rename = "Storage")]
    storage: String,
    #[serde(rename = "Path")]
    path: String,
}

impl GitLabClient {
    pub fn from_env() -> Result<Self> {
        let base_url = std::env::var("GITLAB_BASE_URL")
            .unwrap_or_else(|_| "http://127.0.0.1:3000".to_string());
        let internal_token = std::env::var("GITLAB_INTERNAL_API_TOKEN")
            .context("GITLAB_INTERNAL_API_TOKEN environment variable not set")?;
        
        Ok(Self {
            base_url,
            internal_token,
        })
    }

    pub async fn get_gitaly_connection_info(&self, project_id: i64) -> Result<GitalyConnectionInfo> {
        let url = format!(
            "{}/api/v4/internal/knowledge_graph/gitaly_connection_info?project_id={}",
            self.base_url, project_id
        );

        let client = reqwest::Client::new();
        let response = client
            .get(&url)
            .header("Gitlab-Shell-Api-Request", &self.internal_token)
            .send()
            .await
            .with_context(|| format!("Failed to call GitLab API: {}", url))?;

        if !response.status().is_success() {
            return Err(anyhow::anyhow!(
                "GitLab API returned error status {}: {}",
                response.status(),
                response.text().await.unwrap_or_default()
            ));
        }

        let gitaly_response: GitalyConnectionResponse = response
            .json()
            .await
            .context("Failed to parse GitLab API response")?;

        Ok(GitalyConnectionInfo {
            address: gitaly_response.gitaly_connection_info.address,
            token: gitaly_response.gitaly_connection_info.token,
            storage: gitaly_response.gitaly_connection_info.storage,
            path: gitaly_response.gitaly_connection_info.path,
        })
    }
}
```

Add `reqwest` to dependencies in `Cargo.toml`:
```toml
reqwest = { version = "0.11", features = ["json"] }
```

#### Step 3.3: Update Branch Push Processor

Update `crates/http-server-deployed/src/siphon_listener/branch_push_handler.rs`:

```rust
use crate::gitlab_client::GitLabClient;

pub struct BranchPushProcessor {
    events_cache: std::collections::HashMap<i64, EventInfo>,
    gitlab_client: GitLabClient,
    data_root: crate::index::DataRoot,
}

impl BranchPushProcessor {
    pub fn new(gitlab_client: GitLabClient, data_root: crate::index::DataRoot) -> Self {
        Self {
            events_cache: std::collections::HashMap::new(),
            gitlab_client,
            data_root,
        }
    }

    pub fn process_events(&mut self, events: &LogicalReplicationEvents) {
        match events.table.as_str() {
            "events" => self.process_event_table(events),
            "push_event_payloads" => self.process_push_payloads(events),
            _ => {}
        }
    }

    fn handle_branch_push(&self, event: BranchPushEvent) {
        // Only trigger on actual pushes (not branch creation/deletion)
        if !matches!(event.action, PushAction::Pushed) {
            return;
        }

        let project_id = match event.project_id {
            Some(id) => id,
            None => {
                warn!("Push event missing project_id");
                return;
            }
        };

        let gitlab_client = self.gitlab_client.clone();
        let data_root = self.data_root.clone();
        let commit_sha = event.commit_to.clone();
        let branch_name = event.ref_name.clone();

        // Spawn async task to fetch Gitaly info and trigger re-index
        tokio::spawn(async move {
            info!(
                project_id = project_id,
                branch = ?branch_name,
                "Fetching Gitaly connection info from GitLab"
            );

            // Call GitLab API to get Gitaly connection info
            let gitaly_info = match gitlab_client.get_gitaly_connection_info(project_id).await {
                Ok(info) => info,
                Err(e) => {
                    error!(
                        ?e,
                        project_id = project_id,
                        "Failed to fetch Gitaly connection info from GitLab"
                    );
                    return;
                }
            };

            info!(
                project_id = project_id,
                branch = ?branch_name,
                commit_to = ?commit_sha,
                gitaly_address = %gitaly_info.address,
                gitaly_storage = %gitaly_info.storage,
                gitaly_path = %gitaly_info.path,
                "Triggering knowledge graph re-index for branch push"
            );

            let gitaly_config = gitaly::GitalyConfig {
                address: gitaly_info.address,
                storage_name: gitaly_info.storage,
                relative_path: gitaly_info.path,
                token: gitaly_info.token,
            };

            match crate::index::fetch_and_index_full(
                &gitaly_config,
                project_id as u64,
                commit_sha.as_deref(),
                &data_root,
            ).await {
                Ok(_) => info!(
                    project_id = project_id,
                    "Successfully completed knowledge graph re-index"
                ),
                Err(e) => error!(
                    ?e,
                    project_id = project_id,
                    "Failed to re-index project"
                ),
            }
        });
    }
}
```

#### Step 3.4: Update Main Listener

Update `crates/http-server-deployed/src/siphon_listener.rs`:

```rust
mod branch_push_handler;
use branch_push_handler::BranchPushProcessor;
use crate::gitlab_client::GitLabClient;
use crate::index::DataRoot;

async fn run_subject(
    client: Client,
    stream_name: String,
    subject: String,
    processor: &mut BranchPushProcessor,
) -> Result<()> {
    // ... subscription code ...
    
    while let Some(message) = subscription.next().await {
        if let Err(err) = handle_message(&full_subject, &message.payload, processor) {
            warn!(?err, subject = %full_subject, "failed to handle Siphon message");
        }
    }
    
    // ...
}

pub fn spawn(config: SiphonListenerConfig) {
    let cfg = Arc::new(config);
    tokio::spawn(async move {
        loop {
            match run_once(cfg.clone()).await {
                Ok(()) => {
                    info!("Siphon listener exited cleanly");
                    break;
                }
                Err(err) => {
                    warn!(?err, "Siphon listener error, retrying");
                    sleep(cfg.reconnect_delay).await;
                }
            }
        }
    });
}

async fn run_once(config: Arc<SiphonListenerConfig>) -> Result<()> {
    if config.subjects.is_empty() {
        return Err(anyhow!("no Siphon subjects configured"));
    }

    let gitlab_client = GitLabClient::from_env()
        .context("Failed to initialize GitLab client")?;
    
    // Get data_root from somewhere accessible (might need to pass in via config)
    // For now, using system default
    let data_root = DataRoot::system_default();
    data_root.ensure_exists().await?;

    let client = async_nats::connect(&config.nats_url)
        .await
        .with_context(|| format!("connecting to NATS at {}", config.nats_url))?;

    // Create single processor shared across all subjects
    let mut processor = BranchPushProcessor::new(gitlab_client, data_root);

    let mut join_set = JoinSet::new();
    for subject in &config.subjects {
        let client_clone = client.clone();
        let subject_clone = subject.clone();
        let stream_name = config.stream_name.clone();
        join_set.spawn(async move {
            run_subject(client_clone, stream_name, subject_clone, &mut processor).await
        });
    }

    while let Some(result) = join_set.join_next().await {
        result??;
    }

    Ok(())
}
```

#### Step 3.5: Configure Environment Variables

Add to your shell or systemd service:

```bash
# GitLab API connection settings
export GITLAB_BASE_URL="http://127.0.0.1:3000"
export GITLAB_INTERNAL_API_TOKEN="your-internal-api-token-here"

# For GDK, the internal API token can be found in:
# /Users/angelo.rivera/gitlab/knowledge-graph-workspace/gdk/.gitlab_shell_secret
```

To get the internal API token for GDK:
```bash
cat /Users/angelo.rivera/gitlab/knowledge-graph-workspace/gdk/.gitlab_shell_secret
```

The re-indexing trigger is already implemented in Step 3.3 above within `handle_branch_push()`. The function:
1. Calls GitLab API to get Gitaly connection info
2. Constructs `GitalyConfig`
3. Spawns async task to call `fetch_and_index_full()`
4. Logs success or failure

### Phase 4: Optional Enhancements

#### Debouncing for High-Traffic Scenarios

If multiple pushes happen to the same project in quick succession, you may want to debounce:

```rust
use std::time::Duration;
use tokio::time::{sleep, Instant};
use std::sync::Arc;
use tokio::sync::RwLock;

pub struct PushDebouncer {
    pending: Arc<RwLock<HashMap<i64, (BranchPushEvent, Instant)>>>,
    debounce_duration: Duration,
}

impl PushDebouncer {
    pub fn new(debounce_duration: Duration) -> Self {
        let debouncer = Self {
            pending: Arc::new(RwLock::new(HashMap::new())),
            debounce_duration,
        };
        debouncer.start_processor();
        debouncer
    }

    pub async fn enqueue(&self, event: BranchPushEvent) {
        if let Some(project_id) = event.project_id {
            let mut pending = self.pending.write().await;
            pending.insert(project_id, (event, Instant::now()));
        }
    }

    fn start_processor(&self) {
        let pending = Arc::clone(&self.pending);
        let duration = self.debounce_duration;
        
        tokio::spawn(async move {
            loop {
                sleep(Duration::from_secs(5)).await;
                
                let to_process: Vec<BranchPushEvent> = {
                    let mut pending = pending.write().await;
                    let now = Instant::now();
                    
                    let ready_projects: Vec<i64> = pending
                        .iter()
                        .filter(|(_, (_, time))| now.duration_since(*time) >= duration)
                        .map(|(id, _)| *id)
                        .collect();
                    
                    ready_projects
                        .into_iter()
                        .filter_map(|id| pending.remove(&id).map(|(event, _)| event))
                        .collect()
                };
                
                for event in to_process {
                    info!(project_id = ?event.project_id, "Processing debounced push event");
                    // Handle the event (would need access to gitlab_client and data_root)
                }
            }
        });
    }
}
```

## Data Flow Diagram

```
PostgreSQL (GitLab DB)
    ├─ events (action=5 for push)
    └─ push_event_payloads (ref, commit_from, commit_to)
         ↓
    Logical Replication
         ↓
    Siphon Producer
         ↓
    NATS JetStream (gkg_siphon_stream)
         ├─ events subject
         └─ push_event_payloads subject
              ↓
    Knowledge Graph HTTP Server
    (siphon_listener.rs)
         ↓
    Decompress (zstd)
         ↓
    Decode (protobuf)
         ↓
    BranchPushProcessor
         ├─ Match event_id → push_payload
         ├─ Filter ref_type=0 (branches only)
         └─ Extract project_id + commit_sha
              ↓
         GitLabClient
         (HTTP call to Rails)
              ↓
    GET /api/v4/internal/knowledge_graph/gitaly_connection_info?project_id=X
         ↓
    GitLab Rails (API::Internal::KnowledgeGraphController)
         ├─ Find Project by ID
         ├─ Get repository_storage from Project
         ├─ Call Gitlab::GitalyClient.connection_data(storage)
         ├─ Get disk_path from Project.repository
         └─ Build GitalyConnectionInfo
              │
              ├─ Address (from Gitaly config)
              ├─ Token (from Gitaly config)
              ├─ Storage (repository_storage)
              └─ Path (disk_path.git)
                   ↓
         JSON response
              ↓
    Knowledge Graph HTTP Server (continued)
         ↓
    Construct GitalyConfig
         ↓
    fetch_and_index_full(project_id, commit_sha)
         ↓
    Gitaly Client → Clone Repo at commit_sha
         ↓
    Knowledge Graph Indexer
         ↓
    KuzuDatabase (updated at ~/.gkg/repos/{project_id})
```

## Testing Strategy

### 1. Local Testing

```bash
# Terminal 1: Start NATS
cd /Users/angelo.rivera/gitlab/knowledge-graph-workspace/gdk
mise exec -- gdk start nats

# Terminal 2: Start Siphon
cd /Users/angelo.rivera/gitlab/knowledge-graph-workspace/siphon
GOCACHE=$(pwd)/.gocache/build ./bin/siphon -config config.yml

# Terminal 3: Start Knowledge Graph HTTP Server
cd /Users/angelo.rivera/gitlab/knowledge-graph-workspace/knowledge-graph
export SIPHON_SUBJECTS="projects,namespaces,project_repositories,routes,shards,events,push_event_payloads"
export RUST_LOG=info,http_server_deployed::siphon_listener=debug
cargo run --bin server

# Terminal 4: Trigger a push event
cd /Users/angelo.rivera/gitlab/knowledge-graph-workspace/gdk/gitlab
git checkout -b test-siphon-branch
echo "test" > test-file.txt
git add test-file.txt
git commit -m "Test Siphon push event"
git push origin test-siphon-branch
```

Expected logs in Terminal 3:
```
[INFO] subject=gkg_siphon_stream.events application=gkg_local schema=public table=events event_count=1 operations:INSERT=1
[INFO] subject=gkg_siphon_stream.push_event_payloads application=gkg_local schema=public table=push_event_payloads event_count=1 operations:INSERT=1
[INFO] Branch push event received project_id=1 author_id=1 branch="test-siphon-branch" action=Pushed commit_count=1
```

### 2. Verification Queries

Check events in PostgreSQL:
```sql
SELECT e.id, e.project_id, e.author_id, e.action, e.created_at,
       p.ref, p.ref_type, p.action, p.commit_from, p.commit_to, p.commit_count
FROM events e
JOIN push_event_payloads p ON e.id = p.event_id
WHERE e.action = 5  -- pushed
  AND p.ref_type = 0  -- branch
ORDER BY e.created_at DESC
LIMIT 10;
```

Check in ClickHouse (after table creation):
```sql
SELECT event_id, project_id, ref, ref_type, action, 
       commit_from, commit_to, commit_count, _siphon_replicated_at
FROM siphon_push_event_payloads
WHERE ref_type = 0  -- branch
ORDER BY _siphon_replicated_at DESC
LIMIT 10;
```

## Performance Considerations

1. **Event Volume**: GitLab can generate many push events. Consider:
   - Filtering by project_id if only monitoring specific projects
   - Batching re-index requests
   - Rate limiting to avoid overwhelming the indexer

2. **Cache Management**: The `events_cache` in `BranchPushProcessor`:
   - Implement TTL to prevent unbounded growth
   - Consider using a bounded LRU cache
   - May need persistent storage for high-volume scenarios

3. **Incremental Indexing**: Rather than full re-index on every push:
   - Use `commit_from` and `commit_to` SHAs for differential updates
   - Implement file-level change detection
   - Queue multiple pushes to same project for batch processing

## Security Considerations

1. **Access Control**: Ensure Siphon users have minimal required permissions
2. **Data Sanitization**: Push event payloads may contain sensitive branch names or commit messages
3. **Rate Limiting**: Prevent DoS via rapid push events

## Monitoring and Observability

Add metrics to track:
- Push events processed per minute
- Events cache size
- Re-indexing queue depth
- Failed re-index attempts
- Time from push to index completion

## Next Steps

1. **Immediate** (Phase 1):
   - Generate ClickHouse table for push_event_payloads
   - Update Siphon config to include events and push_event_payloads
   - Test replication flow

2. **Short-term** (Phase 2):
   - Implement `BranchPushProcessor` in Rust
   - Add logging and monitoring
   - Test end-to-end flow locally

3. **Medium-term** (Phase 3):
   - Implement re-indexing trigger logic
   - Add incremental indexing support
   - Performance tuning and optimization

4. **Long-term**:
   - Consider webhook-based approach as alternative/supplement
   - Implement smart filtering (e.g., only index main branch pushes)
   - Add support for merge event detection (push to main after MR merge)

## References

- GitLab Event Model: `gdk/gitlab/app/models/event.rb`
- Push Event Payload: `gdk/gitlab/app/models/push_event_payload.rb`
- Siphon Documentation: `siphon/README.md`
- Current Siphon Listener: `knowledge-graph/crates/http-server-deployed/src/siphon_listener.rs`
- Siphon Setup Guide: `siphon/gkg-poc-setup.md`

