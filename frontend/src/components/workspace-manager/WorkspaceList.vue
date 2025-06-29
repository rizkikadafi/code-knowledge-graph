<script setup lang="ts">
import { computed } from 'vue'
import { Collapsible, CollapsibleContent, CollapsibleTrigger } from '@/components/ui/collapsible'
import WorkspaceItem from './WorkspaceItem.vue'
import ProjectItem from './ProjectItem.vue'
import type { WorkspaceFolderResponse } from '@/api/types'
import WorkspaceListItemHeader from './WorkspaceListItemHeader.vue'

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

const formatPath = (path: string) => {
  const parts = path.split('/')
  return parts[parts.length - 1] || path
}
</script>

<template>
  <div class="space-y-0.5">
    <div v-for="workspace in processedWorkspaces" :key="workspace.workspace_folder_path">
      <!-- Multi-Project Workspace -->
      <Collapsible v-if="!workspace.isSingleProject" :default-open="true" v-slot="{ open }">
        <CollapsibleTrigger class="w-full group" :aria-expanded="open">
          <WorkspaceItem 
            :workspace="workspace"
            @refresh="emit('refresh')"
          >
            <template #trigger>
              <WorkspaceListItemHeader
                :name="formatPath(workspace.workspace_folder_path)"
                :status="workspace.status"
                :last-indexed-at="workspace.last_indexed_at"
                :path="workspace.workspace_folder_path"
                :is-collapsible="true"
                :is-open="open"
              />
            </template>
          </WorkspaceItem>
        </CollapsibleTrigger>
        
        <CollapsibleContent>
          <div class="mt-1 ml-4 space-y-0.5 border-l-2 border-muted-foreground/20 pl-2">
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

      <!-- Single Project Workspace -->
      <WorkspaceItem 
        v-else
        :workspace="workspace"
        @refresh="emit('refresh')"
      >
        <template #trigger>
          <WorkspaceListItemHeader
            :name="formatPath(workspace.projects[0].project_path)"
            :status="workspace.projects[0].status"
            :last-indexed-at="workspace.projects[0].last_indexed_at"
            :path="workspace.projects[0].project_path"
            :is-collapsible="false"
          />
        </template>
      </WorkspaceItem>
    </div>
  </div>
</template> 