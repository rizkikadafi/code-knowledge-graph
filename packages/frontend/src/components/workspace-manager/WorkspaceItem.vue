<script setup lang="ts">
import type { TSWorkspaceFolderInfo } from '@gitlab-org/gkg';
import { Badge } from '@/components/ui/badge';

interface Props {
  workspace: TSWorkspaceFolderInfo;
}

defineProps<Props>();

const getStatusVariant = (status: string) => {
  switch (status.toLowerCase()) {
    case 'indexed':
      return 'default';
    case 'indexing':
      return 'secondary';
    case 'error':
      return 'destructive';
    default:
      return 'outline';
  }
};

const formatPath = (path: string) => {
  const parts = path.split('/');
  return parts[parts.length - 1] || path;
};

const formatDate = (dateString: string | null) => {
  if (!dateString) return '';
  return new Date(dateString).toLocaleDateString();
};
</script>

<template>
  <div class="group relative">
    <div class="border border-border bg-card hover:bg-muted/30 transition-colors rounded-sm">
      <div class="flex items-start justify-between gap-2 p-2">
        <div class="flex-1 min-w-0 space-y-1.5">
          <slot name="trigger">
            <!-- Workspace Name -->
            <div class="text-xs font-medium text-foreground truncate">
              {{ formatPath(workspace?.workspace_folder_path || 'Unknown workspace') }}
            </div>

            <!-- Status and Date in aligned layout -->
            <div class="flex items-center gap-2">
              <Badge
                :variant="getStatusVariant(workspace?.status || 'unknown')"
                class="text-xs h-3 px-1"
              >
                {{ workspace?.status || 'unknown' }}
              </Badge>
              <span class="text-xs text-muted-foreground font-mono">
                {{ formatDate(workspace?.last_indexed_at || null) }}
              </span>
            </div>

            <!-- Path below -->
            <div
              class="text-xs text-muted-foreground/70 truncate font-mono"
              :title="workspace?.workspace_folder_path || 'Unknown path'"
            >
              {{ workspace?.workspace_folder_path || 'Unknown path' }}
            </div>
          </slot>
        </div>

        <!-- Actions Menu -->
        <Badge
          v-if="(workspace?.project_count || 0) > 1"
          variant="secondary"
          class="text-xs h-3 px-1 bg-muted/60 flex-shrink-0"
        >
          {{ workspace?.project_count || 0 }}
        </Badge>
      </div>
    </div>
  </div>
</template>
