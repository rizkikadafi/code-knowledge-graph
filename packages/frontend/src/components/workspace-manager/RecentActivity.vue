<script setup lang="ts">
import { ref, watch } from 'vue';
import { Play, CheckCircle, XCircle, FileText } from 'lucide-vue-next';
import type {
  GkgEvent,
  WorkspaceIndexingStarted,
  WorkspaceIndexingCompleted,
  WorkspaceIndexingFailed,
  ProjectIndexingStarted,
  ProjectIndexingCompleted,
  ProjectIndexingFailed,
} from '@gitlab-org/gkg';

interface Props {
  lastEvent: GkgEvent | null;
}

const props = defineProps<Props>();

const recentEvents = ref<GkgEvent[]>([]);
const MAX_RECENT_EVENTS = 10;

// Watch for new events and add them to recent events
watch(
  () => props.lastEvent,
  (newEvent) => {
    if (newEvent) {
      recentEvents.value.unshift(newEvent);
      if (recentEvents.value.length > MAX_RECENT_EVENTS) {
        recentEvents.value = recentEvents.value.slice(0, MAX_RECENT_EVENTS);
      }
    }
  },
);

// Helper function to format event for display
const formatEventForDisplay = (event: GkgEvent) => {
  let timestamp = '';
  let description = '';
  let status = '';
  let type = '';

  if (event.type === 'WorkspaceIndexing') {
    const { payload } = event;
    const workspacePath =
      payload.workspace_folder_info?.workspace_folder_path || 'Unknown workspace';
    const workspaceName = workspacePath.split('/').pop() || workspacePath;
    description = `Workspace "${workspaceName}"`;
    status = payload.status;
    type = 'workspace';

    // Get timestamp from the event payload based on status
    let eventTime = '';
    if (payload.status === 'Started') {
      eventTime = (payload as WorkspaceIndexingStarted).started_at;
    } else if (payload.status === 'Completed') {
      eventTime = (payload as WorkspaceIndexingCompleted).completed_at;
    } else if (payload.status === 'Failed') {
      eventTime = (payload as WorkspaceIndexingFailed).failed_at;
    }

    if (eventTime) {
      timestamp = new Date(eventTime).toLocaleTimeString([], {
        hour: '2-digit',
        minute: '2-digit',
        second: '2-digit',
      });
    }
  } else if (event.type === 'ProjectIndexing') {
    const { payload } = event;
    const projectPath = payload.project_info?.project_path || 'Unknown project';
    const projectName = projectPath.split('/').pop() || projectPath;
    description = `Project "${projectName}"`;
    status = payload.status;
    type = 'project';

    // Get timestamp from the event payload based on status
    let eventTime = '';
    if (payload.status === 'Started') {
      eventTime = (payload as ProjectIndexingStarted).started_at;
    } else if (payload.status === 'Completed') {
      eventTime = (payload as ProjectIndexingCompleted).completed_at;
    } else if (payload.status === 'Failed') {
      eventTime = (payload as ProjectIndexingFailed).failed_at;
    }

    if (eventTime) {
      timestamp = new Date(eventTime).toLocaleTimeString([], {
        hour: '2-digit',
        minute: '2-digit',
        second: '2-digit',
      });
    }
  }

  // Fallback to current time if no timestamp available
  if (!timestamp) {
    timestamp = new Date().toLocaleTimeString([], {
      hour: '2-digit',
      minute: '2-digit',
      second: '2-digit',
    });
  }

  return { timestamp, description, status, type };
};

// Helper function to get status color
const getStatusColor = (status: string) => {
  switch (status.toLowerCase()) {
    case 'started':
      return 'text-blue-600';
    case 'completed':
      return 'text-green-600';
    case 'failed':
      return 'text-red-600';
    default:
      return 'text-muted-foreground';
  }
};

// Helper function to get status icon component
const getStatusIcon = (status: string) => {
  switch (status.toLowerCase()) {
    case 'started':
      return Play;
    case 'completed':
      return CheckCircle;
    case 'failed':
      return XCircle;
    default:
      return FileText;
  }
};
</script>

<template>
  <div v-if="recentEvents.length > 0" class="space-y-3">
    <div class="flex items-center justify-between">
      <h3 class="text-sm font-medium text-foreground">Recent Activity</h3>
      <span class="text-xs text-muted-foreground">
        Last {{ recentEvents.length }} event{{ recentEvents.length !== 1 ? 's' : '' }}
      </span>
    </div>

    <div class="space-y-2">
      <div
        v-for="(event, index) in recentEvents"
        :key="`${event.type}-${index}`"
        class="p-3 border border-border bg-card rounded-sm hover:bg-muted/30 transition-colors"
      >
        <div class="flex items-start gap-3">
          <!-- Event Icon and Type -->
          <div class="flex items-center gap-2 min-w-0 flex-1">
            <div class="flex items-center gap-1.5">
              <component
                :is="getStatusIcon(formatEventForDisplay(event).status)"
                class="h-3 w-3"
                :class="getStatusColor(formatEventForDisplay(event).status)"
              />
              <span class="text-xs font-medium text-foreground capitalize">
                {{ formatEventForDisplay(event).type }}
              </span>
            </div>

            <!-- Event Description -->
            <div class="min-w-0 flex-1">
              <p class="text-xs text-foreground truncate">
                {{ formatEventForDisplay(event).description }}
              </p>
            </div>
          </div>

          <!-- Status and Timestamp -->
          <div class="flex items-center gap-2 flex-shrink-0">
            <span
              class="text-xs font-medium capitalize"
              :class="getStatusColor(formatEventForDisplay(event).status)"
            >
              {{ formatEventForDisplay(event).status }}
            </span>
            <span class="text-xs text-muted-foreground font-mono">
              {{ formatEventForDisplay(event).timestamp }}
            </span>
          </div>
        </div>

        <!-- Additional Event Details -->
        <div
          v-if="event.type === 'WorkspaceIndexing' && event.payload.status === 'Started'"
          class="mt-2 pl-6"
        >
          <div class="text-xs text-muted-foreground">
            <span class="font-medium">Projects to process:</span>
            {{ (event.payload as WorkspaceIndexingStarted).projects_to_process?.length || 0 }}
          </div>
        </div>

        <div
          v-if="event.type === 'WorkspaceIndexing' && event.payload.status === 'Completed'"
          class="mt-2 pl-6"
        >
          <div class="text-xs text-muted-foreground">
            <span class="font-medium">Projects indexed:</span>
            {{ (event.payload as WorkspaceIndexingCompleted).projects_indexed?.length || 0 }}
          </div>
        </div>

        <div v-if="event.payload.status === 'Failed'" class="mt-2 pl-6">
          <div
            class="text-xs text-red-600 bg-red-50 dark:bg-red-950/20 p-2 rounded border border-red-200 dark:border-red-800"
          >
            <span class="font-medium">Error:</span>
            {{
              event.type === 'WorkspaceIndexing'
                ? (event.payload as WorkspaceIndexingFailed).error
                : (event.payload as ProjectIndexingFailed).error || 'Unknown error'
            }}
          </div>
        </div>
      </div>
    </div>
  </div>
</template>
