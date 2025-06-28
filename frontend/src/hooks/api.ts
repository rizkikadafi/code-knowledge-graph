import { useQuery, useQueryClient, useMutation } from '@tanstack/vue-query'
import { ref } from 'vue'
import { apiClient } from '@/api/client'
import type { 
  IndexRequest, 
  IndexProgress, 
  DeleteWorkspaceRequest,
  WorkspaceStateChange,
} from '@/api/types'

export const useServerInfo = () => {
  return useQuery({
    queryKey: ['server-info'],
    queryFn: () => apiClient.getServerInfo(),
    staleTime: 5 * 60 * 1000, // 5 minutes
    retry: 3,
  })
}

export const useWorkspaces = () => {
  return useQuery({
    queryKey: ['workspaces'],
    queryFn: () => apiClient.getWorkspaces(),
  })
}

export const useDeleteWorkspace = () => {
  const queryClient = useQueryClient()
  
  return useMutation({
    mutationFn: (data: DeleteWorkspaceRequest) => apiClient.deleteWorkspace(data),
    onSuccess: () => {
      queryClient.invalidateQueries({ queryKey: ['workspaces'] })
    },
  })
}

export const useHealth = () => {
  return useQuery({
    queryKey: ['health'],
    queryFn: () => apiClient.getHealth(),
    refetchInterval: 30 * 1000, // 30 seconds
    retry: 1,
  })
}

export const useIndexWorkspace = () => {
  const queryClient = useQueryClient()
  const isIndexing = ref(false)
  const progress = ref<IndexProgress | null>(null)
  const error = ref<Error | null>(null)
  const progressHistory = ref<IndexProgress[]>([])

  const startIndexing = async (data: IndexRequest) => {
    isIndexing.value = true
    error.value = null
    progress.value = null
    progressHistory.value = []

    try {
      await apiClient.indexWorkspaceStream(data, {
        onProgress: (progressData) => {
          progress.value = progressData
          console.log('progress', progressData)
          progressHistory.value.push(progressData)
        },
        onError: (err) => {
          error.value = err
          isIndexing.value = false
        },
        onComplete: () => {
          isIndexing.value = false
          queryClient.invalidateQueries({ queryKey: ['workspaces'] })
        },
      })
    } catch (err) {
      error.value = err as Error
      isIndexing.value = false
    }
  }

  const stopIndexing = () => {
    isIndexing.value = false
    progress.value = null
  }

  return {
    startIndexing,
    stopIndexing,
    isIndexing,
    progress,
    error,
    progressHistory,
  }
}

export const useWorkspaceStream = () => {
  const queryClient = useQueryClient()
  const isConnected = ref(false)
  const lastChange = ref<WorkspaceStateChange | null>(null)
  
  let cleanup: (() => void) | null = null

  const startStream = async () => {
    try {
      cleanup = await apiClient.streamWorkspaceChanges({
        onConnect: () => {
          isConnected.value = true
        },
        onStateChange: (change) => {
          lastChange.value = change
          queryClient.invalidateQueries({ queryKey: ['workspaces'] })
        },
        onError: (error) => {
          console.error('Workspace stream error:', error)
          isConnected.value = false
        },
        onDisconnect: () => {
          isConnected.value = false
        },
      })
    } catch (error) {
      console.error('Failed to start workspace stream:', error)
      isConnected.value = false
    }
  }

  const stopStream = () => {
    if (cleanup) {
      cleanup()
      cleanup = null
    }
    isConnected.value = false
  }

  return {
    startStream,
    stopStream,
    isConnected,
    lastChange,
  }
}
