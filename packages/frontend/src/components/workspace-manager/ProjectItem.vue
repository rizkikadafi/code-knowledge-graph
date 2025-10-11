<script setup lang="ts">
import { computed } from 'vue';
import { AlertCircle, RotateCcw } from 'lucide-vue-next';
import type { TSProjectInfo, WorkspaceIndexBodyRequest } from '@gitlab-org/gkg';
import WorkspaceListItemHeader from './WorkspaceListItemHeader.vue';
import { Button } from '@/components/ui/button';
import { apiClient } from '@/api/client';
import { Tooltip, TooltipContent, TooltipTrigger } from '@/components/ui/tooltip';

interface Props {
  project: TSProjectInfo;
  workspacePath: string;
  showProjectName?: boolean;
  compact?: boolean;
}

const props = withDefaults(defineProps<Props>(), {
  showProjectName: true,
  compact: false,
});

const emit = defineEmits<{
  openProject: [projectPath: string];
  refresh: [];
}>();

const formatPath = (path: string) => {
  const parts = path.split('/');
  return parts[parts.length - 1] || path;
};

const displayName = computed(() => {
  if (props.showProjectName) {
    return (
      formatPath(props.project?.project_path || 'Unknown project') +
      (props.project?.branch ? ` (${props.project.branch})` : '')
    );
  }
  // Show only the branch name
  return props.project?.branch || 'main';
});

const isError = computed(() => props.project?.status?.toLowerCase() === 'error');
const isIndexed = computed(() => {
  const status = props.project?.status?.toLowerCase();
  return status === 'ready' || status === 'indexed';
});

const handleProjectClick = () => {
  if (isIndexed.value && props.project?.project_hash) {
    emit('openProject', props.project.project_hash);
  }
};

const handleReindexClick = async () => {
  if (!isIndexed.value || !props.workspacePath) return;
  const payload: WorkspaceIndexBodyRequest = {
    workspace_folder_path: props.workspacePath,
  };
  try {
    await apiClient.triggerWorkspaceIndex(payload);
    emit('refresh');
  } catch (_error) {
    // no-op
  }
};
</script>

<template>
  <!-- Compact mode: simple branch item -->
  <div
    v-if="compact"
    class="group/project flex items-center gap-2 px-2 py-0.5 text-xs hover:bg-accent rounded-sm transition-colors"
    :class="{ 'cursor-pointer': isIndexed, 'opacity-50': !isIndexed }"
    @click="handleProjectClick"
  >
    <svg
      class="h-3 w-3 text-muted-foreground flex-shrink-0"
      fill="currentColor"
      viewBox="0 0 16 16"
    >
      <path
        d="M11.5 2a1.5 1.5 0 1 0 0 3 1.5 1.5 0 0 0 0-3zM11 3.5a.5.5 0 1 1 1 0 .5.5 0 0 1-1 0zm-7 7a1.5 1.5 0 1 0 0 3 1.5 1.5 0 0 0 0-3zm-.5 1.5a.5.5 0 1 1 1 0 .5.5 0 0 1-1 0z"
      />
      <path d="M11 3h-1v3h1V3z" />
      <path
        d="M4.5 8H4V7h.5a.5.5 0 0 0 .5-.5v-3a.5.5 0 0 0-.5-.5H4V2h.5A1.5 1.5 0 0 1 6 3.5v3A1.5 1.5 0 0 1 4.5 8z"
      />
    </svg>
    <span class="truncate">{{ displayName }}</span>
    <svg
      v-if="isError"
      class="ml-auto h-3 w-3 text-destructive flex-shrink-0"
      fill="none"
      stroke="currentColor"
      viewBox="0 0 24 24"
    >
      <path
        stroke-linecap="round"
        stroke-linejoin="round"
        stroke-width="2"
        d="M12 9v2m0 4h.01m-6.938 4h13.856c1.54 0 2.502-1.667 1.732-3L13.732 4c-.77-1.333-2.694-1.333-3.464 0L3.34 16c-.77 1.333.192 3 1.732 3z"
      />
    </svg>
  </div>

  <!-- Full mode: detailed project item -->
  <div
    v-else
    class="group/project relative border border-border bg-card hover:bg-muted/30 transition-colors rounded-sm"
    :class="{ 'cursor-pointer': isIndexed }"
    @click="handleProjectClick"
  >
    <div
      v-if="isIndexed"
      class="absolute top-1 right-1 opacity-0 group-hover/project:opacity-100 transition-opacity"
    >
      <Button
        variant="ghost"
        size="sm"
        class="h-5 w-5 p-0 hover:bg-muted/60"
        :aria-label="`Re-index ${formatPath(project?.project_path || 'project')}`"
        @click.stop="handleReindexClick"
      >
        <Tooltip>
          <TooltipTrigger class="cursor-pointer">
            <RotateCcw class="h-3 w-3" />
          </TooltipTrigger>
          <TooltipContent>Re-index</TooltipContent>
        </Tooltip>
      </Button>
    </div>

    <div class="flex flex-col space-y-2 p-2">
      <WorkspaceListItemHeader
        :name="displayName"
        :status="project?.status || 'unknown'"
        :last-indexed-at="project?.last_indexed_at || null"
        :path="project?.project_path || 'Unknown path'"
        :is-collapsible="false"
      />

      <!-- Error Message with VS Code styling -->
      <div
        v-if="isError && project?.error_message"
        class="ml-4 bg-destructive/5 border border-destructive/20 rounded-sm p-1.5"
      >
        <div class="flex items-start gap-1.5">
          <AlertCircle class="h-3 w-3 flex-shrink-0 mt-0.5 text-destructive" />
          <span class="text-xs text-destructive break-words font-mono">{{
            project?.error_message
          }}</span>
        </div>
      </div>
    </div>
  </div>
</template>
