<script setup lang="ts">
import { computed } from 'vue'
import { Collapsible, CollapsibleContent, CollapsibleTrigger } from '@/components/ui/collapsible'
import { Badge } from '@/components/ui/badge'
import WorkspaceItem from './WorkspaceItem.vue'
import ProjectItem from './ProjectItem.vue'
import type { WorkspaceFolderResponse } from '@/api/types'
import { ChevronRight } from 'lucide-vue-next'

interface Props {
  workspaces: WorkspaceFolderResponse[]
}

const props = defineProps<Props>()
const emit = defineEmits<{
  refresh: []
}>()

const processedWorkspaces = computed(() => {
  return props.workspaces.map(workspace => {
    const isSingleProject = workspace.projects.length === 1 && 
      workspace.projects[0].project_path === workspace.workspace_folder_path
    
    return {
      ...workspace,
      isSingleProject,
    }
  })
})
</script>

<template>
  <div class="space-y-2">
    <div v-for="workspace in processedWorkspaces" :key="workspace.workspace_folder_path">
      <!-- Single Project Workspace -->
      <div v-if="workspace.isSingleProject">
        <ProjectItem 
          :project="workspace.projects[0]"
          :workspace-path="workspace.workspace_folder_path"
          @refresh="emit('refresh')"
        />
      </div>
      
      <!-- Multi-Project Workspace -->
      <div v-else class="space-y-1">
        <Collapsible :default-open="true" v-slot="{ open }">
          <CollapsibleTrigger class="w-full group" :aria-expanded="open">
            <WorkspaceItem 
              :workspace="workspace"
              @refresh="emit('refresh')"
            >
              <template #trigger>
                <div class="flex items-center gap-2 py-1">
                  <ChevronRight 
                    class="h-3 w-3 transition-transform duration-200 text-muted-foreground flex-shrink-0" 
                    :class="{ 'rotate-90': open }" 
                  />
                  <span class="flex-1 text-left truncate font-medium">
                    {{ workspace.workspace_folder_path.split('/').pop() }}
                  </span>
                  <Badge variant="secondary" class="text-xs flex-shrink-0 ml-auto">
                    {{ workspace.project_count }}
                  </Badge>
                </div>
              </template>
            </WorkspaceItem>
          </CollapsibleTrigger>
          
          <CollapsibleContent>
            <!-- Project List Container -->
            <div class="mt-2 ml-2 sm:ml-4 space-y-1.5 border-l-2 border-muted-foreground/20 pl-3 sm:pl-4">
              <ProjectItem
                v-for="project in workspace.projects"
                :key="project.project_hash"
                :project="project"
                :workspace-path="workspace.workspace_folder_path"
                @refresh="emit('refresh')"
              />
            </div>
          </CollapsibleContent>
        </Collapsible>
      </div>
    </div>
  </div>
</template> 