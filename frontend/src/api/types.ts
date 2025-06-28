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

export interface IndexStreamCallbacks {
  onProgress?: (progress: IndexProgress) => void
  onError?: (error: Error) => void
  onComplete?: () => void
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