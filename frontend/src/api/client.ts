import { createParser, type EventSourceMessage } from 'eventsource-parser'
import type {
  ServerInfo,
  IndexRequest,
  IndexProgress,
  IndexStreamCallbacks,
  HealthStatus,
  WorkspaceListResponse,
  DeleteWorkspaceRequest,
  DeleteWorkspaceResponse,
  IndexingProgressResponse,
  WorkspaceStreamCallbacks,
  WorkspaceStateChange,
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

  async getWorkspaces(): Promise<WorkspaceListResponse> {
    return this.request<WorkspaceListResponse>('/workspace/list')
  }

  async deleteWorkspace(data: DeleteWorkspaceRequest): Promise<DeleteWorkspaceResponse> {
    return this.request<DeleteWorkspaceResponse>('/workspace/delete', {
      method: 'POST',
      body: JSON.stringify(data),
    })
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
          if (event.data) {
            const progressData: IndexingProgressResponse = JSON.parse(event.data)
            const progress: IndexProgress = {
              phase: 'indexing',
              message: progressData.message,
              timestamp: new Date().toISOString(),
            }
            callbacks.onProgress?.(progress)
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
          callbacks.onComplete?.()
          break
        }

        const chunk = decoder.decode(value)
        parser.feed(chunk)
      }
    } finally {
      reader.releaseLock()
    }
  }

  async getHealth(): Promise<HealthStatus> {
    return this.request<HealthStatus>('/health')
  }

  async streamWorkspaceChanges(callbacks: WorkspaceStreamCallbacks = {}): Promise<() => void> {
    const url = `${this.baseUrl}/workspace/stream`
    
    const response = await fetch(url, {
      method: 'GET',
      headers: {
        'Accept': 'text/event-stream',
      },
    })

    if (!response.ok) {
      const errorText = await response.text().catch(() => 'Unknown error')
      throw new ApiError(
        `HTTP ${response.status}: ${errorText}`,
        response.status,
        response
      )
    }

    callbacks.onConnect?.()

    const parser = createParser({
      onEvent: (event: EventSourceMessage) => {
        try {
          if (event.data) {
            const stateChange: WorkspaceStateChange = JSON.parse(event.data)
            callbacks.onStateChange?.(stateChange)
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

    let isActive = true
    const cleanup = () => {
      isActive = false
      reader.releaseLock()
      callbacks.onDisconnect?.()
    }

    const readLoop = async () => {
      try {
        while (isActive) {
          const { done, value } = await reader.read()
          if (done) break
          
          const chunk = decoder.decode(value)
          parser.feed(chunk)
        }
      } catch (error) {
        if (isActive) {
          callbacks.onError?.(error as Error)
        }
      } finally {
        cleanup()
      }
    }

    readLoop()
    return cleanup
  }
}

export const apiClient = new ApiClient()
export { ApiError } 