import { createParser, type EventSourceMessage } from 'eventsource-parser'
import type {
  ServerInfo,
  IndexRequest,
  IndexProgress,
  IndexStreamCallbacks,
  LoadWorkspaceRequest,
  WorkspaceData,
  McpRequest,
  McpResponse,
  McpBatchRequest,
  McpBatchResponse,
  HealthStatus,
} from './types'

class ApiError extends Error {
  constructor(
    message: string,
    public status: number,
    public response?: Response
  ) {
    super(message)
    this.name = 'ApiError'
  }
}

class ApiClient {
  private baseUrl: string

  constructor(baseUrl = '/api') {
    this.baseUrl = baseUrl
  }

  private async request<T>(
    endpoint: string,
    options: RequestInit = {}
  ): Promise<T> {
    const url = `${this.baseUrl}${endpoint}`
    
    const response = await fetch(url, {
      headers: {
        'Content-Type': 'application/json',
        ...options.headers,
      },
      ...options,
    })

    if (!response.ok) {
      const errorText = await response.text().catch(() => 'Unknown error')
      throw new ApiError(
        `HTTP ${response.status}: ${errorText}`,
        response.status,
        response
      )
    }

    const contentType = response.headers.get('content-type')
    if (contentType?.includes('application/json')) {
      return response.json()
    }

    return response.text() as T
  }

  async getServerInfo(): Promise<ServerInfo> {
    return this.request<ServerInfo>('/info')
  }

  async indexWorkspaceStream(
    data: IndexRequest,
    callbacks: IndexStreamCallbacks = {}
  ): Promise<void> {
    const url = `${this.baseUrl}/workspace/index`
    
    const response = await fetch(url, {
      method: 'POST',
      headers: {
        'Content-Type': 'application/json',
        'Accept': 'text/event-stream',
      },
      body: JSON.stringify(data),
    })

    if (!response.ok) {
      const errorText = await response.text().catch(() => 'Unknown error')
      throw new ApiError(
        `HTTP ${response.status}: ${errorText}`,
        response.status,
        response
      )
    }

    const parser = createParser({
      onEvent: (event: EventSourceMessage) => {
        try {
          if (event.event === 'progress' && event.data) {
            const progress: IndexProgress = JSON.parse(event.data)
            callbacks.onProgress?.(progress)
          } else if (event.event === 'complete') {
            callbacks.onComplete?.()
          } else if (event.event === 'error' && event.data) {
            const errorData = JSON.parse(event.data)
            callbacks.onError?.(new Error(errorData.message || 'Index error'))
          }
        } catch (error) {
          callbacks.onError?.(error as Error)
        }
      },
      onError: (error) => {
        callbacks.onError?.(error)
      },
    })

    const reader = response.body?.getReader()
    const decoder = new TextDecoder()

    if (!reader) {
      throw new Error('No readable stream available')
    }

    try {
      while (true) {
        const { done, value } = await reader.read()
        
        if (done) {
          break
        }

        const chunk = decoder.decode(value)
        parser.feed(chunk)
      }
    } finally {
      reader.releaseLock()
    }
  }

  async loadWorkspace(data: LoadWorkspaceRequest): Promise<WorkspaceData> {
    return this.request<WorkspaceData>('/workspace/load', {
      method: 'POST',
      body: JSON.stringify(data),
    })
  }

  async mcpCall(data: McpRequest): Promise<McpResponse> {
    return this.request<McpResponse>('/mcp', {
      method: 'POST',
      body: JSON.stringify(data),
    })
  }

  async mcpBatch(data: McpBatchRequest): Promise<McpBatchResponse> {
    return this.request<McpBatchResponse>('/mcp/batch', {
      method: 'POST',
      body: JSON.stringify(data),
    })
  }

  async getHealth(): Promise<HealthStatus> {
    return this.request<HealthStatus>('/mcp/health')
  }
}

export const apiClient = new ApiClient()
export { ApiError } 