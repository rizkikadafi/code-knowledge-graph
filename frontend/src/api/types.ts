export interface ServerInfo {
  port: number
}

export interface IndexRequest {
  workspace_folder: string
  project_name?: string
}

export interface IndexProgress {
  phase: string
  message: string
  progress?: number
  total?: number
  timestamp?: string
}

export interface IndexingProgressResponse {
  message: string
}

export interface IndexStreamCallbacks {
  onProgress?: (progress: IndexProgress) => void
  onError?: (error: Error) => void
  onComplete?: () => void
}

export interface DeleteWorkspaceRequest {
  workspace_folder: string
}

export interface DeleteWorkspaceResponse {
  success: boolean
  message: string
}

export interface ProjectResponse {
  project_path: string
  project_hash: string
  status: string
  last_indexed_at: string | null
  error_message: string | null
  database_path: string
  parquet_directory: string
}

export interface WorkspaceFolderResponse {
  workspace_folder_path: string
  data_directory_name: string
  status: string
  last_indexed_at: string | null
  project_count: number
  projects: ProjectResponse[]
}

export interface WorkspaceListResponse {
  workspaces: WorkspaceFolderResponse[]
}

export interface LoadWorkspaceRequest {
  workspace_folder: string
}

export interface WorkspaceProject {
  name: string
  path: string
  indexed_at?: string
}

export interface WorkspaceData {
  path: string
  projects: WorkspaceProject[]
}

export interface McpRequest {
  method: string
  params?: Record<string, unknown>
}

export interface McpResponse {
  result?: unknown
  error?: {
    code: number
    message: string
    data?: unknown
  }
}

export interface McpBatchRequest {
  requests: McpRequest[]
}

export interface McpBatchResponse {
  responses: McpResponse[]
}

export interface HealthStatus {
  status: 'healthy' | 'unhealthy'
  timestamp: string
  details?: Record<string, unknown>
}

export interface WorkspaceStateChange {
  type: string
  workspace_path: string
  project_path?: string
  status?: string
  timestamp: string
}

export interface WorkspaceStreamCallbacks {
  onStateChange?: (change: WorkspaceStateChange) => void
  onError?: (error: Error) => void
  onConnect?: () => void
  onDisconnect?: () => void
} 