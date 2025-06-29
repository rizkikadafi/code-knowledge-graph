<script setup lang="ts">
import { ref, computed } from 'vue'
import { Input } from '@/components/ui/input'
import { Button } from '@/components/ui/button'
import { Badge } from '@/components/ui/badge'
import { Collapsible, CollapsibleContent } from '@/components/ui/collapsible'
import { useIndexWorkspace } from '@/hooks/api'
import { FolderPlus, Loader2, AlertCircle, CheckCircle, X, ChevronDown } from 'lucide-vue-next'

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
  <div class="border border-border bg-card rounded-sm">
    <!-- VS Code Style Header -->
    <div class="flex items-center gap-2 px-3 py-2 border-b border-border bg-muted/30">
      <FolderPlus class="h-4 w-4 text-muted-foreground" />
      <span class="text-sm font-medium text-foreground">Add Workspace</span>
    </div>
    
    <!-- Form Section with VS Code styling -->
    <div class="p-3 space-y-3">
      <div class="space-y-2">
        <Input
          v-model="workspacePath"
          placeholder="/path/to/workspace"
          :disabled="isIndexing"
          @keydown.enter="handleIndex"
          class="h-8 text-xs font-mono bg-background border-border focus:border-primary focus:ring-1 focus:ring-primary/20"
          :aria-label="'Workspace path'"
        />
        
        <div class="flex gap-2">
          <Button
            v-if="!isIndexing"
            @click="handleIndex"
            :disabled="!canIndex"
            size="sm"
            class="flex-1 h-7 text-xs bg-primary hover:bg-primary/90 text-primary-foreground"
          >
            <FolderPlus class="h-3 w-3 mr-1.5" />
            Index
          </Button>
          
          <Button
            v-else
            @click="handleStop"
            variant="outline"
            size="sm"
            class="flex-1 h-7 text-xs border-border hover:bg-muted/60"
          >
            <X class="h-3 w-3 mr-1.5" />
            Stop
          </Button>
        </div>
      </div>
    </div>
    
    <!-- Error State with VS Code styling -->
    <div v-if="error" class="mx-3 mb-3 bg-destructive/5 border border-destructive/20 rounded-sm">
      <div class="flex items-start gap-2 p-3">
        <AlertCircle class="h-4 w-4 text-destructive flex-shrink-0 mt-0.5" />
        <div class="space-y-1 min-w-0">
          <p class="text-xs font-medium text-destructive">Indexing Error</p>
          <p class="text-xs text-destructive/80 break-words font-mono">{{ error.message }}</p>
        </div>
      </div>
    </div>
    
    <!-- Progress Section with VS Code styling -->
    <Collapsible v-if="hasProgress" :open="isIndexing">
      <CollapsibleContent>
        <div class="border-t border-border">
          <!-- Progress Header -->
          <div class="flex items-center justify-between px-3 py-2 bg-muted/20">
            <div class="flex items-center gap-2">
              <ChevronDown class="h-3 w-3 text-muted-foreground" />
              <span class="text-xs font-medium text-foreground">Indexing Progress</span>
            </div>
            <div class="flex items-center gap-1.5">
              <div v-if="isIndexing" class="flex items-center gap-1 text-xs text-muted-foreground">
                <Loader2 class="h-3 w-3 animate-spin" />
                <span class="hidden sm:inline">Live</span>
              </div>
              <Badge v-else variant="outline" class="text-xs h-4 px-1.5 bg-background">
                <CheckCircle class="h-2 w-2 mr-1" />
                Complete
              </Badge>
            </div>
          </div>
          
          <!-- Current Progress -->
          <div v-if="progress" class="mx-3 mb-3 bg-background border border-border rounded-sm">
            <div class="p-3 space-y-2">
              <div class="flex items-center justify-between gap-2">
                <span class="text-xs font-medium text-foreground truncate">{{ progress.phase }}</span>
                <span v-if="progress.timestamp" class="text-xs text-muted-foreground flex-shrink-0 font-mono">
                  {{ formatTime(progress.timestamp) }}
                </span>
              </div>
              <p class="text-xs text-muted-foreground break-words font-mono">{{ progress.message }}</p>
            </div>
          </div>
          
          <!-- Progress History -->
          <div v-if="progressHistory.length > 1" class="px-3 pb-3 space-y-2">
            <div class="flex items-center justify-between">
              <span class="text-xs font-medium text-foreground">History</span>
              <span class="text-xs text-muted-foreground">{{ progressHistory.length - 1 }} updates</span>
            </div>
            <div class="max-h-20 overflow-y-auto space-y-1 pr-1">
              <div 
                v-for="(item, index) in progressHistory.slice(0, -1)" 
                :key="index"
                class="bg-background border border-border rounded-sm p-2"
              >
                <div class="flex justify-between items-start gap-2">
                  <span class="flex-1 text-xs text-muted-foreground break-words font-mono">{{ item.message }}</span>
                  <span class="text-xs text-muted-foreground/70 flex-shrink-0 font-mono">
                    {{ formatTime(item.timestamp) }}
                  </span>
                </div>
              </div>
            </div>
          </div>
        </div>
      </CollapsibleContent>
    </Collapsible>
  </div>
</template> 