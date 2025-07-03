<script setup lang="ts">
import { ref, computed } from 'vue';
import { FolderPlus, Loader2, AlertCircle, CheckCircle, X, ChevronDown } from 'lucide-vue-next';
import type {
  WorkspaceIndexingEvent,
  ProjectIndexingEvent,
  WorkspaceIndexingStarted,
  WorkspaceIndexingCompleted,
  WorkspaceIndexingFailed,
  ProjectIndexingStarted,
  ProjectIndexingCompleted,
  ProjectIndexingFailed,
} from '@gitlab-org/gkg';
import { Input } from '@/components/ui/input';
import { Button } from '@/components/ui/button';
import { Badge } from '@/components/ui/badge';
import { Collapsible, CollapsibleContent } from '@/components/ui/collapsible';
import { useIndexWorkspace } from '@/hooks/api';

const emit = defineEmits<{
  indexed: [];
}>();

const workspacePath = ref('');
const {
  startIndexing,
  stopIndexing,
  isIndexing,
  error,
  currentWorkspaceEvent,
  currentProjectEvent,
  workspaceEventHistory,
  projectEventHistory,
} = useIndexWorkspace();

const canIndex = computed(() => workspacePath.value.trim() && !isIndexing.value);
const hasProgress = computed(
  () =>
    currentWorkspaceEvent.value ||
    currentProjectEvent.value ||
    workspaceEventHistory.value.length > 0 ||
    projectEventHistory.value.length > 0,
);

const handleIndex = async () => {
  if (!canIndex.value) return;

  await startIndexing({ workspace_folder_path: workspacePath.value.trim() });
  emit('indexed');
  workspacePath.value = '';
};

const handleStop = () => {
  stopIndexing();
};

const formatTime = (timestamp?: string) => {
  if (!timestamp) return '';
  return new Date(timestamp).toLocaleTimeString([], {
    hour: '2-digit',
    minute: '2-digit',
    second: '2-digit',
  });
};

const getEventDisplayText = (event: WorkspaceIndexingEvent | ProjectIndexingEvent): string => {
  if ('workspace_folder_info' in event) {
    // Workspace event
    const workspaceEvent = event as WorkspaceIndexingEvent;
    switch (workspaceEvent.status) {
      case 'Started': {
        const startedEvent = workspaceEvent as WorkspaceIndexingStarted & { status: 'Started' };
        return `Started indexing workspace: ${startedEvent.workspace_folder_info.workspace_folder_path}`;
      }
      case 'Completed': {
        const completedEvent = workspaceEvent as WorkspaceIndexingCompleted & {
          status: 'Completed';
        };
        return `Completed indexing workspace: ${completedEvent.workspace_folder_info.workspace_folder_path}`;
      }
      case 'Failed': {
        const failedEvent = workspaceEvent as WorkspaceIndexingFailed & { status: 'Failed' };
        return `Failed indexing workspace: ${failedEvent.error || 'Unknown error'}`;
      }
      default:
        return 'Processing workspace...';
    }
  } else {
    // Project event
    const projectEvent = event as ProjectIndexingEvent;
    switch (projectEvent.status) {
      case 'Started': {
        const startedEvent = projectEvent as ProjectIndexingStarted & { status: 'Started' };
        return `Started indexing project: ${startedEvent.project_info.project_path}`;
      }
      case 'Completed': {
        const completedEvent = projectEvent as ProjectIndexingCompleted & { status: 'Completed' };
        return `Completed indexing project: ${completedEvent.project_info.project_path}`;
      }
      case 'Failed': {
        const failedEvent = projectEvent as ProjectIndexingFailed & { status: 'Failed' };
        return `Failed indexing project: ${failedEvent.error}`;
      }
      default:
        return 'Processing project...';
    }
  }
};

const getEventTimestamp = (event: WorkspaceIndexingEvent | ProjectIndexingEvent): string => {
  if ('workspace_folder_info' in event) {
    const workspaceEvent = event as WorkspaceIndexingEvent;
    switch (workspaceEvent.status) {
      case 'Started': {
        const startedEvent = workspaceEvent as WorkspaceIndexingStarted & { status: 'Started' };
        return startedEvent.started_at;
      }
      case 'Completed': {
        const completedEvent = workspaceEvent as WorkspaceIndexingCompleted & {
          status: 'Completed';
        };
        return completedEvent.completed_at;
      }
      case 'Failed': {
        const failedEvent = workspaceEvent as WorkspaceIndexingFailed & { status: 'Failed' };
        return failedEvent.failed_at;
      }
      default:
        return new Date().toISOString();
    }
  } else {
    const projectEvent = event as ProjectIndexingEvent;
    switch (projectEvent.status) {
      case 'Started': {
        const startedEvent = projectEvent as ProjectIndexingStarted & { status: 'Started' };
        return startedEvent.started_at;
      }
      case 'Completed': {
        const completedEvent = projectEvent as ProjectIndexingCompleted & { status: 'Completed' };
        return completedEvent.completed_at;
      }
      case 'Failed': {
        const failedEvent = projectEvent as ProjectIndexingFailed & { status: 'Failed' };
        return failedEvent.failed_at;
      }
      default:
        return new Date().toISOString();
    }
  }
};

const allEventsHistory = computed(() => {
  const events: {
    event: WorkspaceIndexingEvent | ProjectIndexingEvent;
    timestamp: string;
    type: 'workspace' | 'project';
  }[] = [];

  // Add workspace events
  workspaceEventHistory.value.forEach((event) => {
    events.push({
      event,
      timestamp: getEventTimestamp(event),
      type: 'workspace',
    });
  });

  // Add project events
  projectEventHistory.value.forEach((event) => {
    events.push({
      event,
      timestamp: getEventTimestamp(event),
      type: 'project',
    });
  });

  // Sort by timestamp
  return events.sort((a, b) => new Date(a.timestamp).getTime() - new Date(b.timestamp).getTime());
});

const currentEvent = computed(() => {
  if (currentProjectEvent.value) {
    return {
      event: currentProjectEvent.value,
      timestamp: getEventTimestamp(currentProjectEvent.value),
      type: 'project' as const,
    };
  }
  if (currentWorkspaceEvent.value) {
    return {
      event: currentWorkspaceEvent.value,
      timestamp: getEventTimestamp(currentWorkspaceEvent.value),
      type: 'workspace' as const,
    };
  }
  return null;
});
</script>

<template>
  <div class="border border-border bg-card rounded-sm">
    <!-- VS Code Style Header - More Compact -->
    <div class="flex items-center gap-2 px-2 py-1.5 border-b border-border bg-muted/30">
      <FolderPlus class="h-3 w-3 text-muted-foreground" />
      <span class="text-xs font-medium text-foreground">Add Workspace</span>
    </div>

    <!-- Form Section with VS Code styling - More Compact -->
    <div class="p-2 space-y-2">
      <div class="space-y-1.5">
        <Input
          v-model="workspacePath"
          placeholder="/path/to/workspace"
          :disabled="isIndexing"
          class="h-6 text-xs font-mono bg-background border-border focus:border-primary focus:ring-1 focus:ring-primary/20"
          :aria-label="'Workspace path'"
          @keydown.enter="handleIndex"
        />

        <div class="flex gap-1.5">
          <Button
            v-if="!isIndexing"
            :disabled="!canIndex"
            size="sm"
            class="flex-1 h-6 text-xs bg-primary hover:bg-primary/90 text-primary-foreground"
            @click="handleIndex"
          >
            <FolderPlus class="h-3 w-3 mr-1" />
            Index
          </Button>

          <Button
            v-else
            variant="outline"
            size="sm"
            class="flex-1 h-6 text-xs border-border hover:bg-muted/60"
            @click="handleStop"
          >
            <X class="h-3 w-3 mr-1" />
            Stop
          </Button>
        </div>
      </div>
    </div>

    <!-- Error State with VS Code styling - More Compact -->
    <div v-if="error" class="mx-2 mb-2 bg-destructive/5 border border-destructive/20 rounded-sm">
      <div class="flex items-start gap-2 p-2">
        <AlertCircle class="h-3 w-3 text-destructive flex-shrink-0 mt-0.5" />
        <div class="space-y-0.5 min-w-0">
          <p class="text-xs font-medium text-destructive">Indexing Error</p>
          <p class="text-xs text-destructive/80 break-words font-mono">
            {{ error.message }}
          </p>
        </div>
      </div>
    </div>

    <!-- Progress Section with VS Code styling - More Compact -->
    <Collapsible v-if="hasProgress" :open="isIndexing">
      <CollapsibleContent>
        <div class="border-t border-border">
          <!-- Progress Header -->
          <div class="flex items-center justify-between px-2 py-1.5 bg-muted/20">
            <div class="flex items-center gap-1.5">
              <ChevronDown class="h-3 w-3 text-muted-foreground" />
              <span class="text-xs font-medium text-foreground">Indexing Progress</span>
            </div>
            <div class="flex items-center gap-1">
              <div v-if="isIndexing" class="flex items-center gap-1 text-xs text-muted-foreground">
                <Loader2 class="h-3 w-3 animate-spin" />
                <span class="hidden sm:inline">Live</span>
              </div>
              <Badge v-else variant="outline" class="text-xs h-4 px-1 bg-background">
                <CheckCircle class="h-2 w-2 mr-0.5" />
                Complete
              </Badge>
            </div>
          </div>

          <!-- Current Progress -->
          <div v-if="currentEvent" class="mx-2 mb-2 bg-background border border-border rounded-sm">
            <div class="p-2 space-y-1">
              <div class="flex items-center justify-between gap-2">
                <div class="flex items-center gap-1">
                  <span class="text-xs font-medium text-foreground capitalize">
                    {{ currentEvent.type }}
                  </span>
                  <Badge
                    :variant="currentEvent.event.status === 'Failed' ? 'destructive' : 'secondary'"
                    class="text-xs h-3 px-1"
                  >
                    {{ currentEvent.event.status }}
                  </Badge>
                </div>
                <span class="text-xs text-muted-foreground flex-shrink-0 font-mono">
                  {{ formatTime(currentEvent.timestamp) }}
                </span>
              </div>
              <p class="text-xs text-muted-foreground break-words font-mono">
                {{ getEventDisplayText(currentEvent.event) }}
              </p>
            </div>
          </div>

          <!-- Progress History -->
          <div v-if="allEventsHistory.length > 1" class="px-2 pb-2 space-y-1.5">
            <div class="flex items-center justify-between">
              <span class="text-xs font-medium text-foreground">Event History</span>
              <span class="text-xs text-muted-foreground">
                {{ allEventsHistory.length - 1 }} events
              </span>
            </div>
            <div class="max-h-16 overflow-y-auto space-y-1 pr-1">
              <div
                v-for="(item, index) in allEventsHistory.slice(0, -1)"
                :key="index"
                class="bg-background border border-border rounded-sm p-1.5"
              >
                <div class="flex justify-between items-start gap-2">
                  <div class="flex items-center gap-1 min-w-0">
                    <span class="text-xs text-muted-foreground capitalize">
                      {{ item.type }}
                    </span>
                    <Badge
                      :variant="item.event.status === 'Failed' ? 'destructive' : 'secondary'"
                      class="text-xs h-3 px-1"
                    >
                      {{ item.event.status }}
                    </Badge>
                  </div>
                  <span class="text-xs text-muted-foreground/70 flex-shrink-0 font-mono">
                    {{ formatTime(item.timestamp) }}
                  </span>
                </div>
                <p class="text-xs text-muted-foreground break-words font-mono mt-0.5">
                  {{ getEventDisplayText(item.event) }}
                </p>
              </div>
            </div>
          </div>
        </div>
      </CollapsibleContent>
    </Collapsible>
  </div>
</template>
