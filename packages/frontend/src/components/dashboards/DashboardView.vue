<script setup lang="ts">
import { ref, computed } from 'vue';
import { useQuery } from '@tanstack/vue-query';
import {
  BarChart3,
  Users,
  GitMerge,
  AlertTriangle,
  Network,
  Target,
  RefreshCw,
} from 'lucide-vue-next';
import DashboardTable from './DashboardTable.vue';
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
    type: 'ci_pipeline_analytics',
    title: 'CI/CD Pipeline Analytics',
    description:
      'Aggregates MR count, pipeline success rates, average duration, and job counts per developer per project.',
    query: `(gl_user)-[:AUTHORED_MR]->(gl_mr)-[:MR_TO_PROJECT]->(gl_project)
(gl_ci_pipeline)-[:PIPELINE_FOR_MR]->(mr)
(pipeline)-[:PIPELINE_HAS_STAGE]->(gl_ci_stage)-[:STAGE_HAS_JOB]->(gl_ci_job)`,
    aggregations:
      'mrs_authored, pipelines_triggered, avg_mins, pipeline_successes, success_rate, total_jobs_ran',
    icon: BarChart3,
  },
  {
    type: 'developer_collaboration',
    title: 'Developer Collaboration Network',
    description:
      'Shows author-reviewer pairs and review counts per project, revealing code review networks and collaboration patterns.',
    query: `(author:gl_user)-[:AUTHORED_MR]->(gl_mr)
(reviewer:gl_user)-[:REVIEWED_MR]->(mr)
(mr)-[:MR_TO_PROJECT]->(gl_project)`,
    aggregations: 'author, reviewer, project_path, mrs_reviewed',
    icon: Users,
  },
  {
    type: 'issue_resolution_flow',
    title: 'Issue Resolution Flow',
    description:
      'Tracks issue authors, closing MRs, MR authors, reviewers, and CI validation pipelines.',
    query: `(gl_user)-[:AUTHORED_ISSUE]->(gl_issue)-[:ISSUE_IN_PROJECT]->(gl_project)
(gl_mr)-[:CLOSES]->(issue)
(gl_user)-[:AUTHORED_MR]->(mr)
(gl_user)-[:REVIEWED_MR]->(mr)
(gl_ci_pipeline)-[:PIPELINE_FOR_MR]->(mr)`,
    aggregations:
      'project, iid, title, issue_author, state, closing_mr, mr_author, reviewer, ci_validations',
    icon: GitMerge,
  },
  {
    type: 'vulnerability_impact',
    title: 'Vulnerability Impact Analysis',
    description:
      'Aggregates findings, scanner detection, fix MRs, remediation authors, and validation pipelines per vulnerability.',
    query: `(gl_vulnerability)-[:VULNERABILITY_IN_PROJECT]->(gl_project)
(vuln)-[:VULNERABILITY_HAS_FINDING]->(gl_vulnerability_finding)
(finding)-[:FINDING_DETECTED_BY]->(gl_vulnerability_scanner)
(vuln)-[:VULNERABILITY_LINKED_MR]->(gl_mr)
(gl_user)-[:AUTHORED_MR]->(mr)
(gl_ci_pipeline)-[:PIPELINE_FOR_MR]->(mr)`,
    aggregations:
      'vuln_id, project, severity, state, findings, detected_by, fix_mrs, fixed_by, validation_pipelines',
    icon: AlertTriangle,
  },
  {
    type: 'cross_project_influence',
    title: 'Cross-Project Influence',
    description:
      'Identifies developers working across multiple projects as both authors and reviewers, revealing organizational knowledge bridges and influence networks.',
    query: `(dev:gl_user)-[:AUTHORED_MR]->(mr:gl_mr)-[:MR_TO_PROJECT]->(project:gl_project)
(dev)-[:REVIEWED_MR]->(reviewed_mr:gl_mr)-[:MR_TO_PROJECT]->(reviewed_project:gl_project)`,
    aggregations:
      'developer, name, authored_projects, reviewed_projects, total_mrs, reviews_given, project_reach',
    icon: Network,
  },
  {
    type: 'epic_delivery_health',
    title: 'Epic Delivery Health',
    description:
      'Aggregates issue count, closed count, unique authors, MR count, and CI runs per epic.',
    query: `(gl_epic)-[:EPIC_HAS_ISSUE]->(gl_issue)
(gl_user)-[:AUTHORED_ISSUE]->(issue)
(gl_mr)-[:CLOSES]->(issue)
(gl_user)-[:AUTHORED_MR]->(mr)
(gl_ci_pipeline)-[:PIPELINE_FOR_MR]->(mr)`,
    aggregations:
      'group_path, iid, title, issues, closed, completion_pct, issue_authors, mrs, mr_authors, ci_runs',
    icon: Target,
  },
];

const selectedDashboard = ref<string>('ci_pipeline_analytics');

const {
  data: dashboardData,
  isLoading,
  error,
  refetch,
} = useQuery({
  queryKey: ['dashboard', selectedDashboard],
  queryFn: () => apiClient.fetchDashboardData(selectedDashboard.value),
});

const currentDashboardConfig = computed(() => {
  return dashboards.find((d) => d.type === selectedDashboard.value);
});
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
