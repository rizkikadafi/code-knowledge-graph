<script setup lang="ts">
import { computed } from 'vue';
import DashboardTable from './DashboardTable.vue';
import {
  Select,
  SelectContent,
  SelectItem,
  SelectTrigger,
  SelectValue,
} from '@/components/ui/select';

interface DashboardRow {
  project?: unknown;
  iid?: unknown;
  title?: unknown;
  state?: unknown;
  created_at?: unknown;
  days_open?: unknown;
  [key: string]: unknown;
}

interface Props {
  rows: DashboardRow[];
  dataTypes: Record<string, string>;
  entity: 'issue' | 'merge_request';
}

const props = defineProps<Props>();
const emit = defineEmits<{
  (e: 'change-entity', value: 'issue' | 'merge_request'): void;
}>();

const currentEntity = computed<'issue' | 'merge_request'>(() =>
  props.entity === 'merge_request' ? 'merge_request' : 'issue',
);

const entityLabel = computed(() =>
  currentEntity.value === 'merge_request' ? 'Merge Requests' : 'Issues',
);

const entityLabelPlural = computed(() =>
  currentEntity.value === 'merge_request' ? 'merge requests' : 'issues',
);

const entityOptions: { value: 'issue' | 'merge_request'; label: string }[] = [
  { value: 'issue', label: 'Issues' },
  { value: 'merge_request', label: 'Merge Requests' },
];

const handleEntityChange = (value: string) => {
  emit('change-entity', value === 'merge_request' ? 'merge_request' : 'issue');
};

interface OrphanedAggregate {
  project: string;
  count: number;
  avgDaysOpen: number;
  maxDaysOpen: number;
}

const aggregates = computed<OrphanedAggregate[]>(() => {
  if (!props.rows?.length) {
    return [];
  }

  const grouped = new Map<
    string,
    { count: number; daysSum: number; daysCount: number; max: number }
  >();

  props.rows.forEach((row) => {
    const project =
      typeof row.project === 'string' && row.project.length > 0 ? row.project : 'Unassigned';
    const daysOpenRaw = row.days_open;
    let daysOpen = Number.NaN;
    if (typeof daysOpenRaw === 'number') {
      daysOpen = daysOpenRaw;
    } else if (typeof daysOpenRaw === 'string') {
      const parsed = Number.parseFloat(daysOpenRaw);
      if (Number.isFinite(parsed)) {
        daysOpen = parsed;
      }
    }

    const stats = grouped.get(project) ?? { count: 0, daysSum: 0, daysCount: 0, max: 0 };
    stats.count += 1;

    if (Number.isFinite(daysOpen)) {
      stats.daysSum += daysOpen;
      stats.daysCount += 1;
      stats.max = Math.max(stats.max, daysOpen);
    }

    grouped.set(project, stats);
  });

  return Array.from(grouped.entries())
    .map(([project, stats]) => ({
      project,
      count: stats.count,
      avgDaysOpen: stats.daysCount > 0 ? stats.daysSum / stats.daysCount : 0,
      maxDaysOpen: stats.max,
    }))
    .sort((a, b) => {
      if (b.count !== a.count) {
        return b.count - a.count;
      }
      return b.maxDaysOpen - a.maxDaysOpen;
    })
    .slice(0, 12);
});

const chartSeries = computed(() => {
  if (!aggregates.value.length) {
    return [];
  }

  return [
    {
      name: `Orphaned ${entityLabel.value}`,
      type: 'column' as const,
      data: aggregates.value.map((item) => item.count),
    },
    {
      name: 'Avg Days Open',
      type: 'line' as const,
      data: aggregates.value.map((item) => Number(item.avgDaysOpen.toFixed(1))),
    },
  ];
});

const chartOptions = computed(() => {
  if (!aggregates.value.length) {
    return {};
  }

  return {
    chart: {
      type: 'line',
      height: 320,
      toolbar: { show: false },
      foreColor: 'var(--muted-foreground)',
    },
    stroke: {
      width: [0, 3],
      curve: 'smooth',
    },
    plotOptions: {
      bar: {
        columnWidth: '55%',
        borderRadius: 6,
      },
    },
    dataLabels: {
      enabled: false,
    },
    xaxis: {
      categories: aggregates.value.map((item) => item.project),
      labels: {
        rotate: -35,
        trim: true,
        style: {
          fontSize: '11px',
        },
      },
    },
    yaxis: [
      {
        title: { text: `Orphaned ${entityLabel.value}` },
        labels: {
          formatter: (val: number) => Math.round(val).toString(),
        },
      },
      {
        opposite: true,
        title: { text: 'Avg Days Open' },
        labels: {
          formatter: (val: number) => `${val.toFixed(1)}d`,
        },
      },
    ],
    colors: ['#f97316', '#10b981'],
    tooltip: {
      shared: true,
      intersect: false,
      theme: 'dark',
      y: [
        {
          formatter: (val: number) => `${Math.round(val)} issues`,
        },
        {
          formatter: (val: number) => `${val.toFixed(1)} days`,
        },
      ],
    },
    legend: {
      position: 'top',
      horizontalAlign: 'left',
    },
  };
});
</script>

<template>
  <div class="space-y-4">
    <div class="flex flex-wrap items-center justify-between gap-3">
      <div>
        <p class="text-sm font-semibold">Entity Type</p>
        <p class="text-xs text-muted-foreground">
          Toggle between orphaned issues and merge requests for this namespace.
        </p>
      </div>
      <Select
        :model-value="currentEntity"
        @update:model-value="(value: any) => handleEntityChange(value as string)"
      >
        <SelectTrigger class="w-[200px]">
          <SelectValue />
        </SelectTrigger>
        <SelectContent>
          <SelectItem v-for="option in entityOptions" :key="option.value" :value="option.value">
            {{ option.label }}
          </SelectItem>
        </SelectContent>
      </Select>
    </div>

    <div v-if="aggregates.length" class="space-y-2">
      <apexchart type="line" height="320" :options="chartOptions" :series="chartSeries" />
      <p class="text-xs text-muted-foreground">
        Bars show orphaned {{ entityLabelPlural }} per project, while the line tracks the average
        days they have remained open.
      </p>
    </div>

    <div v-if="rows.length">
      <DashboardTable :rows="rows" :data-types="dataTypes" />
    </div>
    <div v-else class="text-center py-12">
      <p class="text-muted-foreground">
        No orphaned {{ entityLabelPlural }} detected for this namespace.
      </p>
    </div>
  </div>
</template>
