<script setup lang="ts">
import { ref, computed, watch } from 'vue';
import { useQuery } from '@tanstack/vue-query';
import { AlertTriangle, Target, LifeBuoy, Flame, RefreshCw } from 'lucide-vue-next';
import DashboardTable from './DashboardTable.vue';
import OrphanedIssuesDashboard from './OrphanedIssuesDashboard.vue';
import EpicDeliveryHealthDashboard from './EpicDeliveryHealthDashboard.vue';
import VulnerabilityBlastRadiusDashboard from './VulnerabilityBlastRadiusDashboard.vue';
import { apiClient } from '@/api/client';
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from '@/components/ui/card';
import { Button } from '@/components/ui/button';
import {
  Select,
  SelectContent,
  SelectItem,
  SelectTrigger,
  SelectValue,
} from '@/components/ui/select';

interface DashboardConfig {
  type: string;
  title: string;
  description: string;
  query: string;
  aggregations: string;
  icon: any;
}

const dashboards: DashboardConfig[] = [
  {
    type: 'orphaned_issues',
    title: 'Orphaned Issues & MRs',
    description:
      'Highlights items that only connect to their project, surfacing neglected work and aging backlog items.',
    query: `(gl_issue)-[:ISSUE_IN_PROJECT]->(gl_project)`,
    aggregations: 'project, iid, title, state, created_at, merged_at, days_open',
    icon: LifeBuoy,
  },
  {
    type: 'vulnerability_blast_radius',
    title: 'Vulnerability Blast Radius',
    description:
      'Explores the multi-hop neighborhood around each vulnerability and ranks findings by how many downstream nodes they reach within one or two hops.',
    query: `(gl_vulnerability)-[:VULNERABILITY_IN_PROJECT]->(gl_project)
(gl_vulnerability)-[*1..2]->(neighbor)`,
    aggregations:
      'vuln_id, title, project_path, depth1_neighbors, depth2_neighbors, total_neighbors, neighbor_labels, blast_radius_score',
    icon: Flame,
  },
  {
    type: 'epic_delivery_health',
    title: 'Epic Delivery Health',
    description:
      'Traverses the epic hierarchy (descendants up to depth 10) to surface total issues, collaboration breadth, MR fixes, and CI validation coverage.',
    query: `(root:gl_epic)
(child:gl_epic)-[:PARENT_EPIC*0..10]->(root)
(child)-[:EPIC_HAS_ISSUE]->(gl_issue)
(gl_user)-[:AUTHORED_ISSUE]->(gl_issue)
(gl_mr)-[:CLOSES]->(gl_issue)
(gl_user)-[:AUTHORED_MR]->(gl_mr)
(gl_ci_pipeline)-[:PIPELINE_FOR_MR]->(gl_mr)`,
    aggregations:
      'group_path, iid, epic_title, issues, closed, completion_pct, issue_authors, mrs, mr_authors, ci_runs, epic_depth, total_sub_epics, sub_epic_count',
    icon: Target,
  },
];

const selectedDashboard = ref<string>('orphaned_issues');
const orphanEntity = ref<'issue' | 'merge_request'>('issue');

const currentDashboardConfig = computed(() => {
  return dashboards.find((d) => d.type === selectedDashboard.value);
});

const isOrphanedDashboard = computed(() => selectedDashboard.value === 'orphaned_issues');
const isEpicDashboard = computed(() => selectedDashboard.value === 'epic_delivery_health');
const isBlastRadiusDashboard = computed(
  () => selectedDashboard.value === 'vulnerability_blast_radius',
);

watch(selectedDashboard, (value) => {
  if (value !== 'orphaned_issues') {
    orphanEntity.value = 'issue';
  }
});

const queryKey = computed(() => [
  'dashboard',
  selectedDashboard.value,
  isOrphanedDashboard.value ? orphanEntity.value : 'all',
]);

const {
  data: dashboardData,
  isLoading,
  error,
  refetch,
} = useQuery({
  queryKey,
  queryFn: () =>
    apiClient.fetchDashboardData(
      selectedDashboard.value,
      100,
      isOrphanedDashboard.value ? { entity: orphanEntity.value } : undefined,
    ),
});

const handleOrphanEntityChange = (value: 'issue' | 'merge_request') => {
  orphanEntity.value = value;
};
</script>

<template>
  <div class="dashboard-view h-full flex flex-col">
    <div class="dashboard-header px-6 py-4 border-b">
      <div class="flex items-center justify-between gap-4">
        <div class="flex-1 max-w-2xl">
          <h1 class="text-2xl font-bold mb-1">GitLab Knowledge Graph Analytics</h1>
          <p class="text-sm text-muted-foreground">Graph-powered insights</p>
        </div>

        <div class="flex items-center gap-3">
          <Select v-model="selectedDashboard">
            <SelectTrigger class="w-[280px]">
              <SelectValue placeholder="Select dashboard" />
            </SelectTrigger>
            <SelectContent>
              <SelectItem
                v-for="dashboard in dashboards"
                :key="dashboard.type"
                :value="dashboard.type"
              >
                <div class="flex items-center gap-2">
                  <component :is="dashboard.icon" class="h-4 w-4" />
                  <span>{{ dashboard.title }}</span>
                </div>
              </SelectItem>
            </SelectContent>
          </Select>

          <Button variant="outline" size="sm" :disabled="isLoading" @click="refetch">
            <RefreshCw :class="['h-4 w-4', { 'animate-spin': isLoading }]" />
          </Button>
        </div>
      </div>
    </div>

    <div class="dashboard-content flex-1 overflow-auto p-6">
      <Card v-if="currentDashboardConfig">
        <CardHeader class="">
          <div class="flex items-center gap-3">
            <div class="p-2 rounded-lg bg-primary/10">
              <component :is="currentDashboardConfig.icon" class="h-5 w-5 text-primary" />
            </div>
            <div>
              <CardTitle class="text-lg">{{ currentDashboardConfig.title }}</CardTitle>
              <CardDescription class="text-sm mt-0.5">
                {{ currentDashboardConfig.description }}
              </CardDescription>
            </div>
          </div>
        </CardHeader>
        <CardContent>
          <div v-if="isLoading" class="flex items-center justify-center py-12">
            <div class="text-center">
              <div class="animate-spin rounded-full h-12 w-12 border-b-2 border-primary mx-auto" />
              <p class="text-muted-foreground mt-4">Loading dashboard data...</p>
            </div>
          </div>

          <div v-else-if="error" class="text-center py-12">
            <AlertTriangle class="h-12 w-12 text-destructive mx-auto mb-4" />
            <p class="text-destructive font-semibold">Failed to load dashboard</p>
            <p class="text-muted-foreground text-sm mt-2">{{ error }}</p>
          </div>

          <div v-else-if="dashboardData">
            <template v-if="isOrphanedDashboard">
              <div class="mb-4 space-y-3">
                <div class="p-3 bg-muted/50 rounded-lg border">
                  <div>
                    <p class="text-xs font-semibold text-muted-foreground mb-1">Graph Pattern:</p>
                    <pre
                      class="text-xs bg-background p-2 rounded border overflow-x-auto"
                    ><code>{{ currentDashboardConfig?.query }}</code></pre>
                  </div>
                  <div class="mt-2">
                    <p class="text-xs font-semibold text-muted-foreground mb-1">Returns:</p>
                    <code class="text-xs bg-background px-2 py-1 rounded border">{{
                      currentDashboardConfig?.aggregations
                    }}</code>
                  </div>
                </div>
              </div>
              <OrphanedIssuesDashboard
                :rows="dashboardData.rows ?? []"
                :data-types="dashboardData.data_types"
                :entity="orphanEntity"
                @change-entity="handleOrphanEntityChange"
              />
            </template>
            <template v-else-if="isEpicDashboard">
              <div class="mb-4 space-y-3">
                <div class="p-3 bg-muted/50 rounded-lg border">
                  <div>
                    <p class="text-xs font-semibold text-muted-foreground mb-1">Graph Pattern:</p>
                    <pre
                      class="text-xs bg-background p-2 rounded border overflow-x-auto"
                    ><code>{{ currentDashboardConfig?.query }}</code></pre>
                  </div>
                  <div class="mt-2">
                    <p class="text-xs font-semibold text-muted-foreground mb-1">Returns:</p>
                    <code class="text-xs bg-background px-2 py-1 rounded border">{{
                      currentDashboardConfig?.aggregations
                    }}</code>
                  </div>
                </div>
              </div>
              <EpicDeliveryHealthDashboard
                :rows="dashboardData.rows ?? []"
                :data-types="dashboardData.data_types"
              />
            </template>
            <template v-else-if="isBlastRadiusDashboard">
              <div class="mb-4 space-y-3">
                <div class="p-3 bg-muted/50 rounded-lg border">
                  <div>
                    <p class="text-xs font-semibold text-muted-foreground mb-1">Graph Pattern:</p>
                    <pre
                      class="text-xs bg-background p-2 rounded border overflow-x-auto"
                    ><code>{{ currentDashboardConfig?.query }}</code></pre>
                  </div>
                  <div class="mt-2">
                    <p class="text-xs font-semibold text-muted-foreground mb-1">Returns:</p>
                    <code class="text-xs bg-background px-2 py-1 rounded border">{{
                      currentDashboardConfig?.aggregations
                    }}</code>
                  </div>
                </div>
              </div>
              <VulnerabilityBlastRadiusDashboard
                :rows="dashboardData.rows ?? []"
                :data-types="dashboardData.data_types"
              />
            </template>
            <template v-else>
              <div v-if="dashboardData.rows && dashboardData.rows.length > 0">
                <div class="mb-4 space-y-3">
                  <div class="p-3 bg-muted/50 rounded-lg border">
                    <div>
                      <p class="text-xs font-semibold text-muted-foreground mb-1">Graph Pattern:</p>
                      <pre
                        class="text-xs bg-background p-2 rounded border overflow-x-auto"
                      ><code>{{ currentDashboardConfig?.query }}</code></pre>
                    </div>
                    <div class="mt-2">
                      <p class="text-xs font-semibold text-muted-foreground mb-1">Returns:</p>
                      <code class="text-xs bg-background px-2 py-1 rounded border">{{
                        currentDashboardConfig?.aggregations
                      }}</code>
                    </div>
                  </div>
                </div>
                <DashboardTable :rows="dashboardData.rows" :data-types="dashboardData.data_types" />
              </div>
              <div v-else class="text-center py-12">
                <p class="text-muted-foreground">No data available for this dashboard</p>
              </div>
            </template>
          </div>
        </CardContent>
      </Card>
    </div>
  </div>
</template>

<style scoped>
.dashboard-view {
  background: hsl(var(--background));
}

.dashboard-header {
  background: hsl(var(--card));
}
</style>
