<script setup lang="ts">
import { ref, computed } from 'vue'
import { Input } from '@/components/ui/input'
import { Button } from '@/components/ui/button'
import { Card } from '@/components/ui/card'
import { Badge } from '@/components/ui/badge'
import { Collapsible, CollapsibleContent } from '@/components/ui/collapsible'
import { useIndexWorkspace } from '@/hooks/api'
import { FolderPlus, Loader2, AlertCircle, CheckCircle, X } from 'lucide-vue-next'

const emit = defineEmits<{
  indexed: []
}>()

const workspacePath = ref('')
const { 
  startIndexing, 
  stopIndexing, 
  isIndexing, 
  progress, 
  error, 
  progressHistory 
} = useIndexWorkspace()

const canIndex = computed(() => workspacePath.value.trim() && !isIndexing.value)
const hasProgress = computed(() => progress.value || progressHistory.value.length > 0)

const handleIndex = async () => {
  if (!canIndex.value) return
  
  await startIndexing({ workspace_folder: workspacePath.value.trim() })
  emit('indexed')
  workspacePath.value = ''
}

const handleStop = () => {
  stopIndexing()
}

const formatTime = (timestamp?: string) => {
  if (!timestamp) return ''
  return new Date(timestamp).toLocaleTimeString([], { 
    hour: '2-digit', 
    minute: '2-digit',
    second: '2-digit'
  })
}
</script>

<template>
  <Card class="p-3 space-y-3 bg-card dark:bg-card border-border">
    <!-- Header -->
    <div class="flex items-center gap-2">
      <FolderPlus class="h-4 w-4 text-muted-foreground" />
      <span class="font-medium text-sm">Add Workspace</span>
    </div>
    
    <!-- Form Section -->
    <div class="space-y-3">
      <div class="space-y-2">
        <Input
          v-model="workspacePath"
          placeholder="/path/to/workspace"
          :disabled="isIndexing"
          @keydown.enter="handleIndex"
          class="text-sm h-9 focus:ring-2 focus:ring-primary/20"
          :aria-label="'Workspace path'"
        />
        
        <div class="flex gap-2">
          <Button
            v-if="!isIndexing"
            @click="handleIndex"
            :disabled="!canIndex"
            size="sm"
            class="flex-1 h-8 text-xs"
          >
            <FolderPlus class="h-3 w-3 mr-1.5" />
            Index
          </Button>
          
          <Button
            v-else
            @click="handleStop"
            variant="outline"
            size="sm"
            class="flex-1 h-8 text-xs"
          >
            <X class="h-3 w-3 mr-1.5" />
            Stop
          </Button>
        </div>
      </div>
    </div>
    
    <!-- Error State -->
    <div v-if="error" class="bg-destructive/10 dark:bg-destructive/20 border border-destructive/20 p-3 rounded-md">
      <div class="flex items-start gap-2">
        <AlertCircle class="h-4 w-4 text-destructive flex-shrink-0 mt-0.5" />
        <div class="space-y-1 min-w-0">
          <p class="text-xs font-medium text-destructive">Indexing Error</p>
          <p class="text-xs text-destructive/80 break-words">{{ error.message }}</p>
        </div>
      </div>
    </div>
    
    <!-- Progress Section -->
    <Collapsible v-if="hasProgress" :open="isIndexing">
      <CollapsibleContent>
        <div class="space-y-3 pt-3 border-t border-border">
          <!-- Progress Header -->
          <div class="flex items-center justify-between">
            <span class="text-xs font-medium">Indexing Progress</span>
            <div class="flex items-center gap-1.5">
              <div v-if="isIndexing" class="flex items-center gap-1 text-xs text-muted-foreground">
                <Loader2 class="h-3 w-3 animate-spin" />
                <span class="hidden sm:inline">Live</span>
              </div>
              <Badge v-else variant="outline" class="text-xs h-5">
                <CheckCircle class="h-2 w-2 mr-1" />
                Complete
              </Badge>
            </div>
          </div>
          
          <!-- Current Progress -->
          <div v-if="progress" class="bg-muted/50 dark:bg-muted/30 p-3 rounded-md border">
            <div class="space-y-2">
              <div class="flex items-center justify-between gap-2">
                <span class="text-xs font-medium truncate">{{ progress.phase }}</span>
                <span v-if="progress.timestamp" class="text-xs text-muted-foreground flex-shrink-0">
                  {{ formatTime(progress.timestamp) }}
                </span>
              </div>
              <p class="text-xs text-muted-foreground break-words">{{ progress.message }}</p>
            </div>
          </div>
          
          <!-- Progress History -->
          <div v-if="progressHistory.length > 1" class="space-y-2">
            <div class="flex items-center justify-between">
              <span class="text-xs font-medium">History</span>
              <span class="text-xs text-muted-foreground">{{ progressHistory.length - 1 }} updates</span>
            </div>
            <div class="max-h-24 overflow-y-auto space-y-1 pr-1">
              <div 
                v-for="(item, index) in progressHistory.slice(0, -1)" 
                :key="index"
                class="bg-muted/30 dark:bg-muted/20 p-2 rounded text-xs border"
              >
                <div class="flex justify-between items-start gap-2">
                  <span class="flex-1 text-muted-foreground break-words">{{ item.message }}</span>
                  <span class="text-xs text-muted-foreground/70 flex-shrink-0">
                    {{ formatTime(item.timestamp) }}
                  </span>
                </div>
              </div>
            </div>
          </div>
        </div>
      </CollapsibleContent>
    </Collapsible>
  </Card>
</template> 