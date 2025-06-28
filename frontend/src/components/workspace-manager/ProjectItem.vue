<script setup lang="ts">
import { computed } from 'vue'
import { Card } from '@/components/ui/card'
import { Badge } from '@/components/ui/badge'
import type { ProjectResponse } from '@/api/types'
import { AlertCircle } from 'lucide-vue-next'
import WorkspaceListItemHeader from './WorkspaceListItemHeader.vue'

interface Props {
  project: ProjectResponse
  workspacePath: string
}

const props = defineProps<Props>()

const formatPath = (path: string) => {
  const parts = path.split('/')
  return parts[parts.length - 1] || path
}

const isError = computed(() => props.project.status.toLowerCase() === 'error')
</script>

<template>
  <Card class="p-3 hover:bg-muted/50 transition-colors dark:hover:bg-muted/30">
    <div class="flex flex-col space-y-3">
      <WorkspaceListItemHeader
        :name="formatPath(project.project_path)"
        :status="project.status"
        :last-indexed-at="project.last_indexed_at"
        :path="project.project_path"
        :is-collapsible="false"
      />
      
      <!-- Error Message -->
      <div 
        v-if="isError && project.error_message" 
        class="ml-5 text-xs text-destructive bg-destructive/10 dark:bg-destructive/20 p-2 rounded border border-destructive/20"
      >
        <div class="flex items-start gap-2">
          <AlertCircle class="h-3 w-3 flex-shrink-0 mt-0.5" />
          <span class="break-words">{{ project.error_message }}</span>
        </div>
      </div>
    </div>
  </Card>
</template> 