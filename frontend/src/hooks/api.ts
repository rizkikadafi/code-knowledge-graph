import { useQuery, useMutation, useQueryClient } from '@tanstack/vue-query'
import { ref } from 'vue'
import { apiClient } from '@/api/client'
import type {
  IndexRequest,
  IndexProgress,
  LoadWorkspaceRequest,
  McpRequest,
  McpBatchRequest,
} from '@/api/types'

export const useServerInfo = () => {
  return useQuery({
    queryKey: ['server-info'],
    queryFn: () => apiClient.getServerInfo(),
    staleTime: 5 * 60 * 1000, // 5 minutes
    retry: 3,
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

export const useLoadWorkspace = () => {
  const queryClient = useQueryClient()
  
  return useMutation({
    mutationFn: (data: LoadWorkspaceRequest) => apiClient.loadWorkspace(data),
    onSuccess: () => {
      queryClient.invalidateQueries({ queryKey: ['workspace'] })
    },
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
          progressHistory.value.push(progressData)
        },
        onError: (err) => {
          error.value = err
          isIndexing.value = false
        },
        onComplete: () => {
          isIndexing.value = false
          queryClient.invalidateQueries({ queryKey: ['workspace'] })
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

export const useMcpCall = () => {
  return useMutation({
    mutationFn: (data: McpRequest) => apiClient.mcpCall(data),
  })
}

export const useMcpBatch = () => {
  return useMutation({
    mutationFn: (data: McpBatchRequest) => apiClient.mcpBatch(data),
  })
} 