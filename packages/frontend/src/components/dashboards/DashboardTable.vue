<script setup lang="ts">
import { computed, h, ref } from 'vue';
import {
  useVueTable,
  getCoreRowModel,
  getPaginationRowModel,
  getSortedRowModel,
  getFilteredRowModel,
  FlexRender,
  type ColumnDef,
  type SortingState,
} from '@tanstack/vue-table';
import {
  ChevronLeft,
  ChevronRight,
  ChevronsLeft,
  ChevronsRight,
  ArrowUpDown,
  Search,
} from 'lucide-vue-next';
import { Button } from '@/components/ui/button';
import { Input } from '@/components/ui/input';

interface Props {
  rows: Record<string, any>[];
  dataTypes: Record<string, string>;
}

const props = defineProps<Props>();

const sorting = ref<SortingState>([]);
const columnFilters = ref<{ id: string; value: any }[]>([]);

const formatHeader = (key: string): string => {
  return key
    .split('_')
    .map((word) => word.charAt(0).toUpperCase() + word.slice(1))
    .join(' ');
};

const formatValue = (value: any): string => {
  if (value === null || value === undefined) return 'NULL';
  if (typeof value === 'object') return JSON.stringify(value);
  if (typeof value === 'boolean') return value ? 'true' : 'false';
  return String(value);
};

const getCellClass = (value: any, columnId: string): string => {
  if (value === null || value === undefined) return 'text-muted-foreground italic';

  if (typeof value === 'number') {
    if (columnId.includes('rate') || columnId.includes('pct')) {
      if (value >= 80) return 'text-green-600 font-semibold';
      if (value >= 50) return 'text-yellow-600 font-semibold';
      return 'text-red-600 font-semibold';
    }
    return 'text-right font-mono';
  }

  return '';
};

const nullsLastSortFn = (rowA: any, rowB: any, columnId: string): number => {
  const aValue = rowA.getValue(columnId);
  const bValue = rowB.getValue(columnId);

  if (aValue === null || aValue === undefined) return 1;
  if (bValue === null || bValue === undefined) return -1;

  if (typeof aValue === 'number' && typeof bValue === 'number') {
    return aValue - bValue;
  }

  return String(aValue).localeCompare(String(bValue));
};

const columns = computed<ColumnDef<Record<string, any>>[]>(() => {
  if (!props.rows || props.rows.length === 0) return [];

  const keys = Object.keys(props.rows[0]);

  const keyNullCounts = keys.map((key) => {
    const nullCount = props.rows.filter(
      (row) => row[key] === null || row[key] === undefined,
    ).length;
    return { key, nullCount };
  });

  const sortedKeys = keyNullCounts
    .sort((a, b) => a.nullCount - b.nullCount)
    .map((item) => item.key);

  return sortedKeys.map((key) => ({
    accessorKey: key,
    id: key,
    sortingFn: nullsLastSortFn,
    filterFn: 'includesString',
    header: ({ column }) => {
      return h('div', { class: 'space-y-1' }, [
        h('div', { class: 'flex items-center gap-2' }, [
          h('span', formatHeader(key)),
          h(
            Button,
            {
              variant: 'ghost',
              size: 'sm',
              class: 'h-6 w-6 p-0 ml-auto',
              onClick: () => column.toggleSorting(column.getIsSorted() === 'asc'),
            },
            () => h(ArrowUpDown, { class: 'h-3 w-3' }),
          ),
        ]),
        h('div', { class: 'relative' }, [
          h(Search, { class: 'absolute left-2 top-2 h-3 w-3 text-muted-foreground' }),
          h(Input, {
            type: 'text',
            placeholder: 'Filter...',
            class: 'h-7 text-xs pl-7',
            modelValue: (column.getFilterValue() as string) ?? '',
            'onUpdate:modelValue': (value: string | number) =>
              column.setFilterValue(value as string),
          }),
        ]),
      ]);
    },
    cell: ({ getValue }) => {
      const value = getValue();
      return h(
        'span',
        {
          class: getCellClass(value, key),
        },
        formatValue(value),
      );
    },
  }));
});

const table = useVueTable({
  get data() {
    return props.rows;
  },
  get columns() {
    return columns.value;
  },
  getCoreRowModel: getCoreRowModel(),
  getSortedRowModel: getSortedRowModel(),
  getPaginationRowModel: getPaginationRowModel(),
  getFilteredRowModel: getFilteredRowModel(),
  state: {
    get sorting() {
      return sorting.value;
    },
    get columnFilters() {
      return columnFilters.value;
    },
  },
  onSortingChange: (updaterOrValue) => {
    sorting.value =
      typeof updaterOrValue === 'function' ? updaterOrValue(sorting.value) : updaterOrValue;
  },
  onColumnFiltersChange: (updaterOrValue) => {
    const newValue =
      typeof updaterOrValue === 'function' ? updaterOrValue(columnFilters.value) : updaterOrValue;
    columnFilters.value = newValue;
  },
  initialState: {
    pagination: {
      pageSize: 25,
    },
  },
});
</script>

<template>
  <div class="dashboard-table">
    <div class="overflow-x-auto border rounded-lg">
      <table class="w-full text-sm">
        <thead class="bg-muted/50 border-b">
          <tr v-for="headerGroup in table.getHeaderGroups()" :key="headerGroup.id">
            <th
              v-for="header in headerGroup.headers"
              :key="header.id"
              class="px-4 py-3 text-left font-semibold"
            >
              <FlexRender :render="header.column.columnDef.header" :props="header.getContext()" />
            </th>
          </tr>
        </thead>
        <tbody>
          <tr
            v-for="row in table.getRowModel().rows"
            :key="row.id"
            class="border-b hover:bg-muted/30 transition-colors"
          >
            <td v-for="cell in row.getVisibleCells()" :key="cell.id" class="px-4 py-3">
              <FlexRender :render="cell.column.columnDef.cell" :props="cell.getContext()" />
            </td>
          </tr>
        </tbody>
      </table>
    </div>

    <div class="flex items-center justify-between mt-4">
      <div class="text-sm text-muted-foreground">
        Showing
        {{ table.getState().pagination.pageIndex * table.getState().pagination.pageSize + 1 }} to
        {{
          Math.min(
            (table.getState().pagination.pageIndex + 1) * table.getState().pagination.pageSize,
            table.getFilteredRowModel().rows.length,
          )
        }}
        of {{ table.getFilteredRowModel().rows.length }} filtered results ({{ props.rows.length }}
        total)
      </div>
      <div class="flex items-center gap-2">
        <Button
          variant="outline"
          size="sm"
          :disabled="!table.getCanPreviousPage()"
          @click="() => table.setPageIndex(0)"
        >
          <ChevronsLeft class="h-4 w-4" />
        </Button>
        <Button
          variant="outline"
          size="sm"
          :disabled="!table.getCanPreviousPage()"
          @click="() => table.previousPage()"
        >
          <ChevronLeft class="h-4 w-4" />
          Previous
        </Button>
        <div class="text-sm text-muted-foreground px-3">
          Page {{ table.getState().pagination.pageIndex + 1 }} of {{ table.getPageCount() }}
        </div>
        <Button
          variant="outline"
          size="sm"
          :disabled="!table.getCanNextPage()"
          @click="() => table.nextPage()"
        >
          Next
          <ChevronRight class="h-4 w-4" />
        </Button>
        <Button
          variant="outline"
          size="sm"
          :disabled="!table.getCanNextPage()"
          @click="() => table.setPageIndex(table.getPageCount() - 1)"
        >
          <ChevronsRight class="h-4 w-4" />
        </Button>
      </div>
    </div>
  </div>
</template>

<style scoped>
.dashboard-table {
  width: 100%;
}

table {
  border-collapse: collapse;
}

th {
  position: sticky;
  top: 0;
  background: hsl(var(--muted) / 0.5);
  z-index: 10;
}
</style>
