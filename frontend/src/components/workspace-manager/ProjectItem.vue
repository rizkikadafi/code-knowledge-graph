<script setup lang="ts">
import { computed } from 'vue'
import { Card } from '@/components/ui/card'
import { Badge } from '@/components/ui/badge'
import { Tooltip, TooltipContent, TooltipProvider, TooltipTrigger } from '@/components/ui/tooltip'
import type { ProjectResponse } from '@/api/types'
import { AlertCircle, Database, FolderOpen, Calendar } from 'lucide-vue-next'

interface Props {
  project: ProjectResponse
  workspacePath: string
}

const props = defineProps<Props>()

const getStatusVariant = (status: string) => {
  switch (status.toLowerCase()) {
    case 'indexed': return 'default'
    case 'indexing': return 'secondary'
    case 'error': return 'destructive'
    default: return 'outline'
  }
}

const getStatusIcon = (status: string) => {
  switch (status.toLowerCase()) {
    case 'error': return AlertCircle
    case 'indexed': return Database
    default: return FolderOpen
  }
}

const formatPath = (path: string) => {
  const parts = path.split('/')
  return parts[parts.length - 1] || path
}

const formatDate = (dateString: string | null) => {
  if (!dateString) return 'Never'
  const date = new Date(dateString)
  return date.toLocaleDateString() + ' ' + date.toLocaleTimeString([], { 
    hour: '2-digit', 
    minute: '2-digit' 
  })
}

const getShortPath = (path: string) => {
  // Handle both Windows and Unix path separators
  const separator = path.includes('\\') ? '\\' : '/'
  const parts = path.split(separator)
  
  if (parts.length <= 2) return path
  
  // Show last 2 parts with proper separator
  const shortPath = parts.slice(-2).join(separator)
  return `${separator}${shortPath}`
}

const statusIcon = computed(() => getStatusIcon(props.project.status))
const isError = computed(() => props.project.status.toLowerCase() === 'error')
</script>

<template>
  <Card class="p-3 hover:bg-muted/50 transition-colors dark:hover:bg-muted/30">
    <div class="space-y-3">
      <!-- Header Section -->
      <div class="flex items-start justify-between gap-2">
        <div class="flex-1 min-w-0">
          <div class="flex items-center gap-2 mb-2">
            <component :is="statusIcon" class="h-3 w-3 flex-shrink-0 text-muted-foreground" />
            <span class="font-medium text-sm truncate">
              {{ formatPath(project.project_path) }}
            </span>
          </div>
          
          <div class="flex items-center gap-2">
            <Badge :variant="getStatusVariant(project.status)" class="text-xs flex-shrink-0">
              {{ project.status }}
            </Badge>
          </div>
        </div>
      </div>
      
      <!-- Error Message -->
      <div v-if="isError && project.error_message" 
           class="text-xs text-destructive bg-destructive/10 dark:bg-destructive/20 p-2 rounded border border-destructive/20">
        <div class="flex items-start gap-2">
          <AlertCircle class="h-3 w-3 flex-shrink-0 mt-0.5" />
          <span class="break-words">{{ project.error_message }}</span>
        </div>
      </div>
      
      <!-- Metadata Section - Responsive Grid -->
      <div class="grid grid-cols-1 sm:grid-cols-2 gap-2 text-xs text-muted-foreground">
        <!-- Date Info -->
        <TooltipProvider>
          <Tooltip>
            <TooltipTrigger as-child>
              <div class="flex items-center gap-1.5 min-w-0 p-1.5 rounded hover:bg-muted/50 transition-colors">
                <Calendar class="h-3 w-3 flex-shrink-0" />
                <span class="truncate font-medium">{{ formatDate(project.last_indexed_at) }}</span>
              </div>
            </TooltipTrigger>
            <TooltipContent>
              <p>Last indexed at</p>
            </TooltipContent>
          </Tooltip>
        </TooltipProvider>
        
        <!-- Path Info -->
        <TooltipProvider>
          <Tooltip>
            <TooltipTrigger as-child>
              <div class="flex items-center gap-1.5 min-w-0 p-1.5 rounded hover:bg-muted/50 transition-colors">
                <div class="w-2 h-2 rounded-full bg-primary/70 flex-shrink-0"></div>
                <span class="font-mono text-xs truncate text-muted-foreground/80">
                  {{ getShortPath(project.project_path) }}
                </span>
              </div>
            </TooltipTrigger>
            <TooltipContent>
              <p class="font-mono text-xs">{{ project.project_path }}</p>
            </TooltipContent>
          </Tooltip>
        </TooltipProvider>
      </div>
    </div>
  </Card>
</template> 