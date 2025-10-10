<script setup lang="ts">
import { computed } from 'vue';
import type { WorkspaceWithProjects } from '@gitlab-org/gkg';
import WorkspaceItem from './WorkspaceItem.vue';
import ProjectItem from './ProjectItem.vue';
import WorkspaceListItemHeader from './WorkspaceListItemHeader.vue';
import { Collapsible, CollapsibleContent, CollapsibleTrigger } from '@/components/ui/collapsible';

interface Props {
  workspaces: WorkspaceWithProjects[];
}

const props = defineProps<Props>();
const emit = defineEmits<{
  refresh: [];
  openProject: [projectPath: string];
}>();

// Transform workspaces into groups with projects and branches, building a hierarchy
const processedGroups = computed(() => {
  // First, process all groups with their projects
  const allGroups = props.workspaces
    .filter((workspace) => workspace && workspace.workspace_info)
    .map((workspace) => {
      // Group projects by their project_path (without branch)
      const projectMap = new Map<string, { project: any; branches: any[] }>();

      workspace.projects?.forEach((project) => {
        const projectPath = project.project_path;

        if (!projectMap.has(projectPath)) {
          projectMap.set(projectPath, { project, branches: [] });
        }

        // Add this entry as a branch
        projectMap.get(projectPath)!.branches.push(project);
      });

      return {
        groupInfo: workspace.workspace_info,
        projects: Array.from(projectMap.values()),
        subgroups: [] as any[],
      };
    });

  // Build hierarchy: separate root groups from subgroups
  const groupMap = new Map();
  const rootGroups: any[] = [];

  // Index all groups by their path
  allGroups.forEach((group) => {
    groupMap.set(group.groupInfo.workspace_folder_path, group);
  });

  // Organize into hierarchy
  allGroups.forEach((group) => {
    const parentPath = group.groupInfo.parent_group_path;
    if (parentPath && groupMap.has(parentPath)) {
      // This is a subgroup - add it to its parent's subgroups
      const parent = groupMap.get(parentPath);
      parent.subgroups.push(group);
    } else {
      // This is a root group (no parent or parent not in our list)
      rootGroups.push(group);
    }
  });

  return rootGroups;
});

const formatPath = (path: string) => {
  const parts = path.split('/');
  return parts[parts.length - 1] || path;
};
</script>

<template>
  <div class="space-y-0.5">
    <div
      v-for="(group, index) in processedGroups"
      :key="group.groupInfo?.workspace_folder_path || `group-${index}`"
    >
      <!-- Group (always collapsible) -->
      <Collapsible v-slot="{ open }" :default-open="true">
        <CollapsibleTrigger class="w-full group" :aria-expanded="open">
          <WorkspaceItem :workspace="group.groupInfo" @refresh="emit('refresh')">
            <template #trigger>
              <WorkspaceListItemHeader
                :name="formatPath(group.groupInfo?.workspace_folder_path || 'Unknown group')"
                :status="group.groupInfo?.status || 'unknown'"
                :last-indexed-at="group.groupInfo?.last_indexed_at || null"
                :path="group.groupInfo?.workspace_folder_path || 'Unknown path'"
                :is-collapsible="true"
                :is-open="open"
              />
            </template>
          </WorkspaceItem>
        </CollapsibleTrigger>

        <CollapsibleContent>
          <div class="mt-1 ml-4 space-y-0.5 border-l-2 border-muted-foreground/20 pl-2">
            <!-- Subgroups within this group -->
            <div
              v-for="(subgroup, subgroupIndex) in group.subgroups"
              :key="`subgroup-${subgroup.groupInfo?.workspace_folder_path || subgroupIndex}`"
              class="mb-1"
            >
              <Collapsible v-slot="{ open: subgroupOpen }" :default-open="false">
                <CollapsibleTrigger class="w-full group" :aria-expanded="subgroupOpen">
                  <WorkspaceItem :workspace="subgroup.groupInfo" @refresh="emit('refresh')">
                    <template #trigger>
                      <WorkspaceListItemHeader
                        :name="
                          formatPath(
                            subgroup.groupInfo?.workspace_folder_path || 'Unknown subgroup',
                          )
                        "
                        :status="subgroup.groupInfo?.status || 'unknown'"
                        :last-indexed-at="subgroup.groupInfo?.last_indexed_at || null"
                        :path="subgroup.groupInfo?.workspace_folder_path || 'Unknown path'"
                        :is-collapsible="true"
                        :is-open="subgroupOpen"
                      />
                    </template>
                  </WorkspaceItem>
                </CollapsibleTrigger>

                <CollapsibleContent>
                  <div class="mt-1 ml-4 space-y-0.5 border-l-2 border-muted-foreground/20 pl-2">
                    <!-- Projects within subgroup -->
                    <div
                      v-for="(projectData, projectIndex) in subgroup.projects"
                      :key="`${projectData.project.project_path}-${projectIndex}`"
                    >
                      <!-- Project with multiple branches -->
                      <Collapsible
                        v-if="projectData.branches.length > 1"
                        v-slot="{ open: projectOpen }"
                        :default-open="false"
                      >
                        <CollapsibleTrigger class="w-full group" :aria-expanded="projectOpen">
                          <div
                            class="flex items-center gap-2 px-2 py-1 text-xs hover:bg-accent rounded-sm cursor-pointer"
                          >
                            <svg
                              class="h-3 w-3 transition-transform text-muted-foreground"
                              :class="{ 'rotate-90': projectOpen }"
                              fill="none"
                              stroke="currentColor"
                              viewBox="0 0 24 24"
                            >
                              <path
                                stroke-linecap="round"
                                stroke-linejoin="round"
                                stroke-width="2"
                                d="M9 5l7 7-7 7"
                              />
                            </svg>
                            <svg
                              class="h-3 w-3 text-muted-foreground"
                              fill="none"
                              stroke="currentColor"
                              stroke-width="2"
                              viewBox="0 0 24 24"
                            >
                              <path
                                stroke-linecap="round"
                                stroke-linejoin="round"
                                d="M20 7l-8-4-8 4m16 0l-8 4m8-4v10l-8 4m0-10L4 7m8 4v10M4 7v10l8 4"
                              />
                            </svg>
                            <span class="font-medium">{{
                              formatPath(projectData.project.project_path)
                            }}</span>
                            <span class="text-[10px] text-muted-foreground ml-auto">
                              {{ projectData.branches.length }} branches
                            </span>
                          </div>
                        </CollapsibleTrigger>

                        <CollapsibleContent>
                          <div class="mt-0.5 ml-5 space-y-0.5">
                            <ProjectItem
                              v-for="(branch, branchIndex) in projectData.branches"
                              :key="`${branch.project_hash}-${branchIndex}`"
                              :project="branch"
                              :workspace-path="
                                subgroup.groupInfo?.workspace_folder_path || 'Unknown path'
                              "
                              :show-project-name="false"
                              :compact="true"
                              @refresh="emit('refresh')"
                              @open-project="emit('openProject', $event)"
                            />
                          </div>
                        </CollapsibleContent>
                      </Collapsible>

                      <!-- Project with single branch -->
                      <Collapsible
                        v-else-if="projectData.branches[0]"
                        v-slot="{ open: projectOpen }"
                        :default-open="false"
                      >
                        <CollapsibleTrigger class="w-full group" :aria-expanded="projectOpen">
                          <div
                            class="flex items-center gap-2 px-2 py-1 text-xs hover:bg-accent rounded-sm cursor-pointer"
                          >
                            <svg
                              class="h-3 w-3 transition-transform text-muted-foreground"
                              :class="{ 'rotate-90': projectOpen }"
                              fill="none"
                              stroke="currentColor"
                              viewBox="0 0 24 24"
                            >
                              <path
                                stroke-linecap="round"
                                stroke-linejoin="round"
                                stroke-width="2"
                                d="M9 5l7 7-7 7"
                              />
                            </svg>
                            <svg
                              class="h-3 w-3 text-muted-foreground"
                              fill="none"
                              stroke="currentColor"
                              stroke-width="2"
                              viewBox="0 0 24 24"
                            >
                              <path
                                stroke-linecap="round"
                                stroke-linejoin="round"
                                d="M20 7l-8-4-8 4m16 0l-8 4m8-4v10l-8 4m0-10L4 7m8 4v10M4 7v10l8 4"
                              />
                            </svg>
                            <span class="font-medium">{{
                              formatPath(projectData.project.project_path)
                            }}</span>
                            <span class="text-[10px] text-muted-foreground ml-auto">
                              1 branch
                            </span>
                          </div>
                        </CollapsibleTrigger>

                        <CollapsibleContent>
                          <div class="mt-0.5 ml-5 space-y-0.5">
                            <ProjectItem
                              :project="projectData.branches[0]"
                              :workspace-path="
                                subgroup.groupInfo?.workspace_folder_path || 'Unknown path'
                              "
                              :show-project-name="false"
                              :compact="true"
                              @refresh="emit('refresh')"
                              @open-project="emit('openProject', $event)"
                            />
                          </div>
                        </CollapsibleContent>
                      </Collapsible>
                    </div>
                  </div>
                </CollapsibleContent>
              </Collapsible>
            </div>

            <!-- Projects within group -->
            <div
              v-for="(projectData, projectIndex) in group.projects"
              :key="`${projectData.project.project_path}-${projectIndex}`"
            >
              <!-- Project with multiple branches - nested collapsible -->
              <Collapsible
                v-if="projectData.branches.length > 1"
                v-slot="{ open: projectOpen }"
                :default-open="false"
              >
                <CollapsibleTrigger class="w-full group" :aria-expanded="projectOpen">
                  <div
                    class="flex items-center gap-2 px-2 py-1 text-xs hover:bg-accent rounded-sm cursor-pointer"
                  >
                    <svg
                      class="h-3 w-3 transition-transform text-muted-foreground"
                      :class="{ 'rotate-90': projectOpen }"
                      fill="none"
                      stroke="currentColor"
                      viewBox="0 0 24 24"
                    >
                      <path
                        stroke-linecap="round"
                        stroke-linejoin="round"
                        stroke-width="2"
                        d="M9 5l7 7-7 7"
                      />
                    </svg>
                    <svg
                      class="h-3 w-3 text-muted-foreground"
                      fill="none"
                      stroke="currentColor"
                      stroke-width="2"
                      viewBox="0 0 24 24"
                    >
                      <path
                        stroke-linecap="round"
                        stroke-linejoin="round"
                        d="M20 7l-8-4-8 4m16 0l-8 4m8-4v10l-8 4m0-10L4 7m8 4v10M4 7v10l8 4"
                      />
                    </svg>
                    <span class="font-medium">{{
                      formatPath(projectData.project.project_path)
                    }}</span>
                    <span class="text-[10px] text-muted-foreground ml-auto">
                      {{ projectData.branches.length }} branches
                    </span>
                  </div>
                </CollapsibleTrigger>

                <CollapsibleContent>
                  <div class="mt-0.5 ml-5 space-y-0.5">
                    <ProjectItem
                      v-for="(branch, branchIndex) in projectData.branches"
                      :key="`${branch.project_hash}-${branchIndex}`"
                      :project="branch"
                      :workspace-path="group.groupInfo?.workspace_folder_path || 'Unknown path'"
                      :show-project-name="false"
                      :compact="true"
                      @refresh="emit('refresh')"
                      @open-project="emit('openProject', $event)"
                    />
                  </div>
                </CollapsibleContent>
              </Collapsible>

              <!-- Project with single branch - same format as multiple branches -->
              <Collapsible
                v-else-if="projectData.branches[0]"
                v-slot="{ open: projectOpen }"
                :default-open="false"
              >
                <CollapsibleTrigger class="w-full group" :aria-expanded="projectOpen">
                  <div
                    class="flex items-center gap-2 px-2 py-1 text-xs hover:bg-accent rounded-sm cursor-pointer"
                  >
                    <svg
                      class="h-3 w-3 transition-transform text-muted-foreground"
                      :class="{ 'rotate-90': projectOpen }"
                      fill="none"
                      stroke="currentColor"
                      viewBox="0 0 24 24"
                    >
                      <path
                        stroke-linecap="round"
                        stroke-linejoin="round"
                        stroke-width="2"
                        d="M9 5l7 7-7 7"
                      />
                    </svg>
                    <svg
                      class="h-3 w-3 text-muted-foreground"
                      fill="none"
                      stroke="currentColor"
                      stroke-width="2"
                      viewBox="0 0 24 24"
                    >
                      <path
                        stroke-linecap="round"
                        stroke-linejoin="round"
                        d="M20 7l-8-4-8 4m16 0l-8 4m8-4v10l-8 4m0-10L4 7m8 4v10M4 7v10l8 4"
                      />
                    </svg>
                    <span class="font-medium">{{
                      formatPath(projectData.project.project_path)
                    }}</span>
                    <span class="text-[10px] text-muted-foreground ml-auto"> 1 branch </span>
                  </div>
                </CollapsibleTrigger>

                <CollapsibleContent>
                  <div class="mt-0.5 ml-5 space-y-0.5">
                    <ProjectItem
                      :project="projectData.branches[0]"
                      :workspace-path="group.groupInfo?.workspace_folder_path || 'Unknown path'"
                      :show-project-name="false"
                      :compact="true"
                      @refresh="emit('refresh')"
                      @open-project="emit('openProject', $event)"
                    />
                  </div>
                </CollapsibleContent>
              </Collapsible>
            </div>
          </div>
        </CollapsibleContent>
      </Collapsible>
    </div>
  </div>
</template>
