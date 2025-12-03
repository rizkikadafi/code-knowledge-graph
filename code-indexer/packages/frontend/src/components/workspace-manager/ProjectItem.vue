<script setup lang="ts">
import { computed, ref } from 'vue';
import { AlertCircle, RotateCcw, Trash2 } from 'lucide-vue-next';
import type { TSProjectInfo, WorkspaceIndexBodyRequest } from '@gitlab-org/gkg';
import WorkspaceListItemHeader from './WorkspaceListItemHeader.vue';
import { Button } from '@/components/ui/button';
import { apiClient } from '@/api/client';
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
} from '@/components/ui/dialog';
import { useDeleteProject } from '@/hooks/api';

interface Props {
  project: TSProjectInfo;
  workspacePath: string;
}

const props = defineProps<Props>();

const emit = defineEmits<{
  openProject: [projectPath: string];
  refresh: [];
}>();

const { mutate: deleteProject, isPending: isDeleting } = useDeleteProject();

const showDeleteConfirm = ref(false);

const formatPath = (path: string) => {
  const parts = path.split('/');
  return parts[parts.length - 1] || path;
};

const isError = computed(() => props.project?.status?.toLowerCase() === 'error');
const isIndexed = computed(() => props.project?.status?.toLowerCase() === 'indexed');

const handleProjectClick = () => {
  if (isIndexed.value && props.project?.project_path) {
    emit('openProject', props.project.project_path);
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

const handleDelete = () => {
  if (!props.project?.project_path || !props.workspacePath) return;

  deleteProject(
    {
      workspace_folder_path: props.workspacePath,
      project_path: props.project.project_path,
    },
    {
      onSuccess: () => {
        showDeleteConfirm.value = false;
        emit('refresh');
      },
    },
  );
};
</script>

<template>
  <div
    class="group/project relative border border-border bg-card hover:bg-muted/30 transition-colors rounded-sm"
    :class="{ 'cursor-pointer': isIndexed }"
    @click="handleProjectClick"
  >
    <div
      class="absolute top-1 right-1 opacity-0 group-hover/project:opacity-100 transition-opacity"
    >
      <Button
        v-if="isIndexed"
        variant="ghost"
        size="sm"
        class="h-5 w-5 p-0 hover:bg-muted/60 cursor-pointer"
        :aria-label="`Re-index ${formatPath(project?.project_path || 'project')}`"
        :title="`Re-index`"
        @click.stop="handleReindexClick"
      >
        <RotateCcw class="h-3 w-3" />
      </Button>
      <Button
        variant="ghost"
        size="sm"
        class="h-5 w-5 p-0 hover:bg-destructive/80 hover:text-destructive-foreground cursor-pointer"
        :aria-label="`Delete ${formatPath(project?.project_path || 'project')}`"
        :title="`Delete`"
        :disabled="isDeleting"
        @click.stop="showDeleteConfirm = true"
      >
        <Trash2 class="h-3 w-3" />
      </Button>
    </div>

    <!-- Delete Confirmation Dialog -->
    <Dialog :open="showDeleteConfirm" @update:open="showDeleteConfirm = $event">
      <DialogContent class="max-w-sm" @click.stop>
        <DialogHeader>
          <DialogTitle class="text-sm">Delete Project</DialogTitle>
          <DialogDescription class="text-xs">
            Are you sure you want to delete this project? This will remove all indexed data for:
            <span class="block mt-1 font-mono break-all">{{
              project?.project_path || 'Unknown path'
            }}</span>
          </DialogDescription>
        </DialogHeader>
        <DialogFooter class="gap-2">
          <Button
            variant="outline"
            size="sm"
            class="h-7 text-xs cursor-pointer"
            @click="showDeleteConfirm = false"
          >
            Cancel
          </Button>
          <Button
            variant="destructive"
            size="sm"
            class="h-7 text-xs cursor-pointer"
            :disabled="isDeleting"
            @click="handleDelete"
          >
            {{ isDeleting ? 'Deleting...' : 'Delete' }}
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>

    <div class="flex flex-col space-y-2 p-2 pr-8">
      <WorkspaceListItemHeader
        :name="formatPath(project?.project_path || 'Unknown project')"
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
