<script setup lang="ts">
import { computed } from 'vue';
import DashboardTable from './DashboardTable.vue';

interface DashboardRow {
  epic_title?: unknown;
  group_path?: unknown;
  issues?: unknown;
  closed?: unknown;
  completion_pct?: unknown;
  issue_authors?: unknown;
  mrs?: unknown;
  closed_mrs?: unknown;
  mr_authors?: unknown;
  ci_runs?: unknown;
  epic_depth?: unknown;
  total_sub_epics?: unknown;
  [key: string]: unknown;
}

interface Props {
  rows: DashboardRow[];
  dataTypes: Record<string, string>;
}

const props = defineProps<Props>();

const processedRows = computed(() => props.rows ?? []);

const baseRows = computed(() =>
  processedRows.value.slice(0, 12).filter((row) => typeof row.epic_title === 'string'),
);

const chartCategories = computed(() =>
  baseRows.value.map((row) => (row.epic_title as string) ?? 'Unknown Epic'),
);

const stackedSeries = computed(() => {
  if (baseRows.value.length === 0) {
    return [];
  }

  const closed = baseRows.value.map((row) => Number(row.closed ?? 0));
  const open = baseRows.value.map((row) => {
    const total = Number(row.issues ?? 0);
    const closedCount = Number(row.closed ?? 0);
    return Math.max(total - closedCount, 0);
  });

  return [
    {
      name: 'Closed Issues',
      data: closed,
      type: 'column' as const,
    },
    {
      name: 'Open Issues',
      data: open,
      type: 'column' as const,
    },
    {
      name: 'Completion %',
      data: baseRows.value.map((row) => Number(row.completion_pct ?? 0)),
      type: 'line' as const,
    },
  ];
});

const stackedOptions = computed(() => {
  if (stackedSeries.value.length === 0) {
    return {};
  }

  return {
    chart: {
      type: 'line',
      height: 340,
      stacked: true,
      toolbar: { show: false },
      foreColor: 'var(--muted-foreground)',
    },
    colors: ['#16a34a', '#f97316', '#6366f1'],
    stroke: {
      width: [0, 0, 3],
      curve: 'smooth',
    },
    dataLabels: {
      enabled: false,
    },
    plotOptions: {
      bar: {
        columnWidth: '55%',
        borderRadius: 6,
      },
    },
    xaxis: {
      categories: chartCategories.value,
      labels: {
        rotate: -35,
        trim: true,
      },
    },
    yaxis: [
      {
        title: { text: 'Issues' },
      },
      {
        opposite: true,
        title: { text: 'Completion %' },
        labels: {
          formatter: (val: number) => `${Math.round(val)}%`,
        },
      },
    ],
    fill: {
      opacity: [0.85, 0.85, 1],
    },
    tooltip: {
      shared: true,
      intersect: false,
      y: [
        {
          formatter: (val: number) => `${Math.round(val)} closed`,
        },
        {
          formatter: (val: number) => `${Math.round(val)} open`,
        },
        {
          formatter: (val: number) => `${Math.round(val)}% complete`,
        },
      ],
    },
    legend: {
      position: 'top',
      horizontalAlign: 'left',
    },
  };
});

const depthSummary = computed(() => {
  return baseRows.value.slice(0, 6).map((row) => ({
    key:
      typeof row.iid === 'number'
        ? `${row.iid}-${row.group_path ?? 'group'}`
        : String(row.epic_title ?? ''),
    epicTitle: (row.epic_title as string) ?? 'Unknown Epic',
    groupPath: (row.group_path as string) ?? 'Unknown group',
    depth: Number(row.total_sub_epics ?? row.epic_depth ?? 0),
    totalIssues: Number(row.issues ?? 0),
    completion: Number(row.completion_pct ?? 0),
    totalMrs: Number(row.mrs ?? 0),
    closedMrs: Number(row.closed_mrs ?? 0),
  }));
});
</script>

<template>
  <div class="space-y-6">
    <div v-if="stackedSeries.length" class="space-y-2">
      <apexchart height="340" type="line" :series="stackedSeries" :options="stackedOptions" />
      <p class="text-xs text-muted-foreground">
        Stacked bars split open vs. closed work; the line overlays completion percentage for each
        epic.
      </p>
    </div>

    <div v-if="depthSummary.length" class="space-y-3">
      <h3 class="text-sm font-semibold text-foreground">Deepest Epic Branches</h3>
      <div class="grid gap-3 md:grid-cols-2">
        <div
          v-for="item in depthSummary"
          :key="item.key"
          class="border rounded-lg p-3 bg-muted/40 space-y-2"
        >
          <div class="flex items-center justify-between text-sm font-medium">
            <span>{{ item.epicTitle }}</span>
            <span class="text-xs text-muted-foreground">Depth {{ item.depth }}</span>
          </div>
          <p class="text-xs text-muted-foreground">{{ item.groupPath }}</p>
          <div class="flex items-center justify-between text-xs">
            <span>Total issues: {{ item.totalIssues }}</span>
            <span>Completion: {{ item.completion.toFixed(0) }}%</span>
          </div>
          <div class="flex items-center justify-between text-xs text-muted-foreground">
            <span>Total MRs: {{ item.totalMrs }}</span>
            <span>Closed MRs: {{ item.closedMrs }}</span>
          </div>
        </div>
      </div>
    </div>

    <div v-if="processedRows.length">
      <DashboardTable :rows="processedRows" :data-types="dataTypes" />
    </div>
    <div v-else class="text-center py-12">
      <p class="text-muted-foreground">No epic metrics available for this namespace.</p>
    </div>
  </div>
</template>
