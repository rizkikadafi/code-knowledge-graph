<script setup lang="ts">
import type { GkgEvent } from '@gitlab-org/gkg';
import { ExplorerView } from '@/components/explorer';
import { RecentActivity } from '@/components/workspace-manager';
import NamespaceGraphView from '@/components/namespace-graph/NamespaceGraphView.vue';
import { DashboardView } from '@/components/dashboards';

interface Props {
  lastEvent: GkgEvent | null;
  selectedProjectPath: string | null;
  activeView: 'explorer' | 'namespace-graph' | 'dashboards';
}

const props = defineProps<Props>();
</script>

<template>
  <div class="max-w-6xl mx-auto space-y-8 h-full">
    <!-- Dashboards View -->
    <div v-if="props.activeView === 'dashboards'" class="h-full">
      <DashboardView />
    </div>

    <!-- Namespace Graph View -->
    <div v-else-if="props.activeView === 'namespace-graph'" class="h-full">
      <NamespaceGraphView />
    </div>

    <!-- Project Explorer View -->
    <div v-else class="space-y-8">
      <ExplorerView :selected-project-path="props.selectedProjectPath" />

      <div class="border-t border-border pt-8">
        <RecentActivity :last-event="props.lastEvent" />
      </div>
    </div>
  </div>
</template>
