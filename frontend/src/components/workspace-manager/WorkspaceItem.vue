<script setup lang="ts">
import { Button } from '@/components/ui/button'
import { Badge } from '@/components/ui/badge'
import { Card } from '@/components/ui/card'
import { useDeleteWorkspace } from '@/hooks/api'
import type { WorkspaceFolderResponse } from '@/api/types'
import { Trash2, MoreHorizontal } from 'lucide-vue-next'
import {
  Dialog,
  DialogContent,
  DialogTrigger,
} from '@/components/ui/dialog'

interface Props {
  workspace: WorkspaceFolderResponse
}

const props = defineProps<Props>()
const emit = defineEmits<{
  refresh: []
}>()

const { mutate: deleteWorkspace, isPending: isDeleting } = useDeleteWorkspace()

const getStatusVariant = (status: string) => {
  switch (status.toLowerCase()) {
    case 'indexed': return 'default'
    case 'indexing': return 'secondary'
    case 'error': return 'destructive'
    default: return 'outline'
  }
}

const formatPath = (path: string) => {
  const parts = path.split('/')
  return parts[parts.length - 1] || path
}

const formatDate = (dateString: string | null) => {
  if (!dateString) return 'Never'
  return new Date(dateString).toLocaleDateString()
}

const handleDelete = () => {
  if (confirm(`Are you sure you want to delete workspace "${formatPath(props.workspace.workspace_folder_path)}"?`)) {
    deleteWorkspace(
      { workspace_folder: props.workspace.workspace_folder_path },
      {
        onSuccess: () => {
          emit('refresh')
        }
      }
    )
  }
}
</script>

<template>
  <div class="group relative">
    <Card class="p-3 hover:bg-muted/50 dark:hover:bg-muted/30 transition-colors">
      <div class="flex items-start justify-between gap-3">
        <div class="flex-1 min-w-0 space-y-2">
          <slot name="trigger">
            <div class="font-medium text-sm truncate">
              {{ formatPath(workspace.workspace_folder_path) }}
            </div>
          </slot>
          
          <!-- Responsive metadata layout -->
          <div class="flex flex-col gap-1.5 sm:flex-row sm:items-center sm:gap-2">
            <Badge :variant="getStatusVariant(workspace.status)" class="text-xs flex-shrink-0 w-fit">
              {{ workspace.status }}
            </Badge>
            <span class="text-xs text-muted-foreground truncate">
              {{ formatDate(workspace.last_indexed_at) }}
            </span>
          </div>
        </div>
        
        <!-- Actions Menu -->
        <Dialog>
          <DialogTrigger as-child>
            <Button 
              variant="ghost" 
              size="sm" 
              class="h-7 w-7 p-0 opacity-0 group-hover:opacity-100 focus:opacity-100 transition-opacity flex-shrink-0"
              :aria-label="`Actions for ${formatPath(workspace.workspace_folder_path)}`"
            >
              <MoreHorizontal class="h-3 w-3" />
            </Button>
          </DialogTrigger>
          <DialogContent class="max-w-sm">
            <div class="space-y-4">
              <div class="space-y-1">
                <h3 class="font-medium">Workspace Actions</h3>
                <p class="text-sm text-muted-foreground truncate">{{ workspace.workspace_folder_path }}</p>
              </div>
              <Button 
                @click="handleDelete" 
                :disabled="isDeleting"
                variant="destructive"
                size="sm"
                class="w-full justify-start"
              >
                <Trash2 class="h-3 w-3 mr-2" />
                {{ isDeleting ? 'Deleting...' : 'Delete Workspace' }}
              </Button>
            </div>
          </DialogContent>
        </Dialog>
      </div>
    </Card>
  </div>
</template> 