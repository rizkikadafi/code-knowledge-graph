/* eslint-disable max-classes-per-file */
import { createParser, type EventSourceMessage } from 'eventsource-parser';
import type {
  GkgEvent,
  WorkspaceIndexingEvent,
  ProjectIndexingEvent,
  ServerInfoResponse,
  WorkspaceListSuccessResponse,
  WorkspaceIndexBodyRequest,
  WorkspaceDeleteBodyRequest,
  WorkspaceDeleteResponses,
} from '@gitlab-org/gkg';

export interface HealthStatus {
  status: 'healthy' | 'unhealthy';
  timestamp: string;
  details?: Record<string, unknown>;
}

// Event bus callback interfaces
export interface EventBusCallbacks {
  onEvent?: (event: GkgEvent) => void;
  onError?: (error: Error) => void;
  onConnect?: () => void;
  onDisconnect?: () => void;
}

export interface WorkspaceIndexCallbacks {
  onWorkspaceEvent?: (event: WorkspaceIndexingEvent) => void;
  onProjectEvent?: (event: ProjectIndexingEvent) => void;
  onError?: (error: Error) => void;
  onComplete?: () => void;
}

class ApiError extends Error {
  status: number;

  response?: Response;

  constructor(message: string, status: number, response?: Response) {
    super(message);
    this.name = 'ApiError';
    this.status = status;
    this.response = response;
  }
}

class ApiClient {
  #baseUrl: string;

  constructor(baseUrl = '/api') {
    this.#baseUrl = baseUrl;
  }

  async request<T>(endpoint: string, options: RequestInit = {}): Promise<T> {
    const url = `${this.#baseUrl}${endpoint}`;

    const response = await fetch(url, {
      headers: {
        'Content-Type': 'application/json',
        ...options.headers,
      },
      ...options,
    });

    if (!response.ok) {
      const errorText = await response.text().catch(() => 'Unknown error');
      throw new ApiError(`HTTP ${response.status}: ${errorText}`, response.status, response);
    }

    const contentType = response.headers.get('content-type');
    if (contentType?.includes('application/json')) {
      return response.json();
    }

    return response.text() as T;
  }

  async getServerInfo(): Promise<ServerInfoResponse> {
    return this.request<ServerInfoResponse>('/info');
  }

  async getWorkspaces(): Promise<WorkspaceListSuccessResponse> {
    const response = await this.request<WorkspaceListSuccessResponse>('/workspace/list');

    // Ensure response has the expected structure
    if (!response || !response.workspaces || !Array.isArray(response.workspaces)) {
      return { workspaces: [] };
    }

    return response;
  }

  async deleteWorkspace(data: WorkspaceDeleteBodyRequest): Promise<WorkspaceDeleteResponses> {
    return this.request<WorkspaceDeleteResponses>('/workspace/delete', {
      method: 'DELETE',
      body: JSON.stringify(data),
    });
  }

  async indexWorkspace(
    data: WorkspaceIndexBodyRequest,
    callbacks: WorkspaceIndexCallbacks = {},
  ): Promise<void> {
    const url = `${this.#baseUrl}/workspace/index`;

    const response = await fetch(url, {
      method: 'POST',
      headers: {
        'Content-Type': 'application/json',
        Accept: 'text/event-stream',
      },
      body: JSON.stringify(data),
    });

    if (!response.ok) {
      const errorText = await response.text().catch(() => 'Unknown error');
      throw new ApiError(`HTTP ${response.status}: ${errorText}`, response.status, response);
    }

    const parser = createParser({
      onEvent: (event: EventSourceMessage) => {
        try {
          if (event.data) {
            const gkgEvent: GkgEvent = JSON.parse(event.data);

            if (gkgEvent.type === 'WorkspaceIndexing') {
              const workspaceEvent = gkgEvent.payload;
              callbacks.onWorkspaceEvent?.(workspaceEvent);

              // Handle completion
              if (workspaceEvent.status === 'Completed') {
                callbacks.onComplete?.();
              }
            }

            if (gkgEvent.type === 'ProjectIndexing') {
              const projectEvent = gkgEvent.payload;
              callbacks.onProjectEvent?.(projectEvent);
            }
          }
        } catch (error) {
          callbacks.onError?.(error as Error);
        }
      },
      onError: (error) => {
        callbacks.onError?.(error);
      },
    });

    const reader = response.body?.getReader();
    const decoder = new TextDecoder();

    if (!reader) {
      throw new Error('No readable stream available');
    }

    try {
      while (true) {
        // eslint-disable-next-line no-await-in-loop
        const { done, value } = await reader.read();
        if (done) {
          callbacks.onComplete?.();
          break;
        }

        const chunk = decoder.decode(value);
        parser.feed(chunk);
      }
    } finally {
      reader.releaseLock();
    }
  }

  async subscribeToEventBus(callbacks: EventBusCallbacks = {}): Promise<() => void> {
    const url = `${this.#baseUrl}/events`;

    const response = await fetch(url, {
      method: 'GET',
      headers: {
        Accept: 'text/event-stream',
      },
    });

    if (!response.ok) {
      const errorText = await response.text().catch(() => 'Unknown error');
      throw new ApiError(`HTTP ${response.status}: ${errorText}`, response.status, response);
    }

    callbacks.onConnect?.();

    const parser = createParser({
      onEvent: (event: EventSourceMessage) => {
        try {
          if (event.data) {
            // Handle different event types
            if (event.event === 'gkg-connection') {
              // This is the initial connection event - just log it and trigger connection callback
              const connectionData = JSON.parse(event.data);
              console.log('SSE connection established:', connectionData);
              return; // Don't process as GkgEvent
            }

            if (event.event === 'gkg-event') {
              // This is a proper GkgEvent
              const gkgEvent: GkgEvent = JSON.parse(event.data);
              callbacks.onEvent?.(gkgEvent);
            }
          }
        } catch (error) {
          callbacks.onError?.(error as Error);
        }
      },
      onError: (error) => {
        callbacks.onError?.(error);
      },
    });

    const reader = response.body?.getReader();
    const decoder = new TextDecoder();

    if (!reader) {
      throw new Error('No readable stream available');
    }

    let isActive = true;
    const cleanup = () => {
      isActive = false;
      reader.releaseLock();
      callbacks.onDisconnect?.();
    };

    const readLoop = async () => {
      try {
        while (isActive) {
          // eslint-disable-next-line no-await-in-loop
          const { done, value } = await reader.read();
          if (done) break;

          const chunk = decoder.decode(value);
          parser.feed(chunk);
        }
      } catch (error) {
        if (isActive) {
          // Only report errors if we're still active and it's not an abort error
          if (error instanceof Error && error.name !== 'AbortError') {
            console.error('SSE read loop error:', error);
            callbacks.onError?.(error);
          }
        }
      } finally {
        cleanup();
      }
    };

    // eslint-disable-next-line no-void
    void readLoop();
    return cleanup;
  }

  async getHealth(): Promise<HealthStatus> {
    return this.request<HealthStatus>('/health');
  }
}

export const apiClient = new ApiClient();
export { ApiError };
