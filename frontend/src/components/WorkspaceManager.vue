<script setup lang="ts">
import { ref, computed } from 'vue'
import { useLoadWorkspace, useIndexWorkspace } from '@/hooks/api'
import { Button } from '@/components/ui/button'
import type { WorkspaceData } from '@/api/types'

const workspacePath = ref('')
const projectName = ref('')
const workspaceData = ref<WorkspaceData | null>(null)

const { mutate: loadWorkspace, isPending: isLoadingWorkspace, error: loadError } = useLoadWorkspace()
const { 
  startIndexing, 
  stopIndexing, 
  isIndexing, 
  progress, 
  error: indexError, 
  progressHistory 
} = useIndexWorkspace()

const canLoad = computed(() => workspacePath.value.trim() && !isLoadingWorkspace.value)
const canIndex = computed(() => workspacePath.value.trim() && !isIndexing.value)

const handleLoadWorkspace = () => {
  if (!canLoad.value) return
  
  loadWorkspace(
    { workspace_folder: workspacePath.value.trim() },
    {
      onSuccess: (data) => {
        workspaceData.value = data
      },
    }
  )
}

const handleIndexWorkspace = async () => {
  if (!canIndex.value) return
  
  const payload = {
    workspace_folder: workspacePath.value.trim(),
    ...(projectName.value.trim() && { project_name: projectName.value.trim() }),
  }
  
  await startIndexing(payload)
}

const handleStopIndexing = () => {
  stopIndexing()
}

const formatDate = (dateString?: string) => {
  if (!dateString) return 'Never'
  return new Date(dateString).toLocaleString()
}

const formatProgress = (current?: number, total?: number) => {
  if (current === undefined || total === undefined) return ''
  return `${current}/${total} (${Math.round((current / total) * 100)}%)`
}

const getProgressPercentage = (current?: number, total?: number) => {
  if (current === undefined || total === undefined) return 0
  return Math.round((current / total) * 100)
}
</script>

<template>
  <div class="p-4 border rounded-lg space-y-4">
    <h2 class="text-lg font-semibold">Workspace Manager</h2>
    
    <div class="space-y-3">
      <div>
        <label for="workspace-path" class="block text-sm font-medium mb-1">
          Workspace Path
        </label>
        <input
          id="workspace-path"
          v-model="workspacePath"
          type="text"
          placeholder="/path/to/workspace"
          class="w-full px-3 py-2 border border-gray-300 rounded-md focus:outline-none focus:ring-2 focus:ring-blue-500 focus:border-transparent"
        />
      </div>
      
      <div>
        <label for="project-name" class="block text-sm font-medium mb-1">
          Project Name (optional)
        </label>
        <input
          id="project-name"
          v-model="projectName"
          type="text"
          placeholder="my-project"
          class="w-full px-3 py-2 border border-gray-300 rounded-md focus:outline-none focus:ring-2 focus:ring-blue-500 focus:border-transparent"
        />
      </div>
    </div>
    
    <div class="flex gap-2">
      <Button 
        @click="handleLoadWorkspace" 
        :disabled="!canLoad"
        :class="{ 'opacity-50': isLoadingWorkspace }"
      >
        {{ isLoadingWorkspace ? 'Loading...' : 'Load Workspace' }}
      </Button>
      
      <Button 
        v-if="!isIndexing"
        @click="handleIndexWorkspace" 
        :disabled="!canIndex"
        variant="outline"
      >
        Index Workspace
      </Button>
      
      <Button 
        v-else
        @click="handleStopIndexing"
        variant="destructive"
      >
        Stop Indexing
      </Button>
    </div>
    
    <!-- Indexing Progress -->
    <div v-if="isIndexing || progress" class="mt-4 p-3 bg-blue-50 rounded-md border border-blue-200">
      <div class="flex items-center justify-between mb-2">
        <h3 class="font-medium text-blue-900">
          {{ isIndexing ? 'Indexing in Progress' : 'Last Index Progress' }}
        </h3>
        <div v-if="isIndexing" class="text-sm text-blue-600 animate-pulse">
          Live
        </div>
      </div>
      
      <div v-if="progress" class="space-y-2">
        <div class="flex justify-between text-sm">
          <span class="font-medium">Phase:</span>
          <span>{{ progress.phase }}</span>
        </div>
        
        <div class="text-sm">
          <div class="font-medium mb-1">Message:</div>
          <div class="text-gray-700">{{ progress.message }}</div>
        </div>
        
        <div v-if="progress.progress !== undefined && progress.total !== undefined" class="space-y-1">
          <div class="flex justify-between text-sm">
            <span class="font-medium">Progress:</span>
            <span>{{ formatProgress(progress.progress, progress.total) }}</span>
          </div>
          
          <div class="w-full bg-blue-200 rounded-full h-2">
            <div 
              class="bg-blue-600 h-2 rounded-full transition-all duration-300"
              :style="{ width: `${getProgressPercentage(progress.progress, progress.total)}%` }"
            ></div>
          </div>
        </div>
        
        <div v-if="progress.timestamp" class="text-xs text-gray-500">
          {{ new Date(progress.timestamp).toLocaleTimeString() }}
        </div>
      </div>
    </div>
    
    <!-- Progress History -->
    <div v-if="progressHistory.length > 1" class="mt-4 p-3 bg-gray-50 rounded-md">
      <details>
        <summary class="font-medium cursor-pointer mb-2">
          Progress History ({{ progressHistory.length }} updates)
        </summary>
        <div class="space-y-1 max-h-32 overflow-y-auto">
          <div 
            v-for="(item, index) in progressHistory.slice().reverse()" 
            :key="index"
            class="text-xs p-2 bg-white rounded border"
          >
            <div class="font-medium">{{ item.phase }}</div>
            <div class="text-gray-600">{{ item.message }}</div>
            <div v-if="item.progress !== undefined" class="text-gray-500">
              {{ formatProgress(item.progress, item.total) }}
            </div>
          </div>
        </div>
      </details>
    </div>
    
    <div v-if="loadError" class="text-sm text-red-600">
      Load error: {{ loadError.message }}
    </div>
    
    <div v-if="indexError" class="text-sm text-red-600">
      Index error: {{ indexError.message }}
    </div>
    
    <div v-if="workspaceData" class="mt-4 p-3 bg-gray-50 rounded-md">
      <h3 class="font-medium mb-2">Workspace: {{ workspaceData.path }}</h3>
      
      <div v-if="workspaceData.projects.length === 0" class="text-sm text-gray-600">
        No projects found
      </div>
      
      <div v-else class="space-y-2">
        <div class="text-sm font-medium">Projects ({{ workspaceData.projects.length }}):</div>
        <div class="space-y-1">
          <div 
            v-for="project in workspaceData.projects" 
            :key="project.name"
            class="text-sm flex justify-between items-center"
          >
            <span class="font-medium">{{ project.name }}</span>
            <span class="text-gray-600">{{ formatDate(project.indexed_at) }}</span>
          </div>
        </div>
      </div>
    </div>
  </div>
</template> 