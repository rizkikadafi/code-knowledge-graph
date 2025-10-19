<script setup lang="ts">
import { computed, ref } from 'vue';
import { X, Database, Table, ChevronDown, ChevronRight } from 'lucide-vue-next';
import { Card } from '@/components/ui/card';
import { Button } from '@/components/ui/button';
import { Badge } from '@/components/ui/badge';

interface Props {
  visible: boolean;
  schemaData: any;
  getNodeColor: (label: string) => string;
}

const props = defineProps<Props>();

const emit = defineEmits<{
  (e: 'close'): void;
}>();

const collapsedSections = ref<Set<string>>(new Set());

const handleClose = () => {
  emit('close');
};

const nodeTables = computed(() => {
  if (!props.schemaData?.node_tables || !Array.isArray(props.schemaData.node_tables)) {
    return [];
  }
  // Initialize all sections as collapsed
  const tables = props.schemaData.node_tables;
  tables.forEach((table: any) => {
    if (!collapsedSections.value.has(table.name)) {
      collapsedSections.value.add(table.name);
    }
  });
  return tables;
});

const toggleSection = (tableName: string) => {
  if (collapsedSections.value.has(tableName)) {
    collapsedSections.value.delete(tableName);
  } else {
    collapsedSections.value.add(tableName);
  }
};

const isSectionCollapsed = (tableName: string): boolean => {
  return collapsedSections.value.has(tableName);
};

const getPropertyTypeDisplay = (prop: any): string => {
  if (!prop.type) return 'unknown';
  // Handle both string types and object types with 'type' field
  if (typeof prop.type === 'string') {
    return prop.type;
  }
  if (typeof prop.type === 'object' && prop.type.type) {
    return prop.type.type;
  }
  return JSON.stringify(prop.type);
};

const isPrimaryKey = (prop: any): boolean => {
  return prop.is_primary_key === true || prop.primary_key === true;
};
</script>

<template>
  <div
    v-if="visible"
    class="fixed inset-0 bg-black/50 z-30 flex items-center justify-center p-4"
    @click.self="handleClose"
  >
    <Card class="w-full max-w-4xl max-h-[90vh] flex flex-col shadow-2xl">
      <div class="flex items-center justify-between p-4 border-b">
        <div class="flex items-center gap-2">
          <Database class="h-5 w-5 text-primary" />
          <h2 class="text-xl font-semibold">Namespace Graph Schema</h2>
        </div>
        <Button variant="ghost" size="sm" @click="handleClose">
          <X class="h-4 w-4" />
        </Button>
      </div>

      <div class="flex-1 p-4 overflow-y-auto">
        <div v-if="nodeTables.length === 0" class="text-center py-8 text-muted-foreground">
          No schema data available
        </div>

        <div v-else class="space-y-4">
          <div
            v-for="table in nodeTables"
            :key="table.name"
            class="border rounded-lg overflow-hidden"
          >
            <button
              class="w-full p-3 flex items-center gap-2 cursor-pointer hover:opacity-80 transition-opacity text-left"
              :style="{ backgroundColor: getNodeColor(table.name) + '20' }"
              @click="toggleSection(table.name)"
            >
              <ChevronRight v-if="isSectionCollapsed(table.name)" class="h-4 w-4 flex-shrink-0" />
              <ChevronDown v-else class="h-4 w-4 flex-shrink-0" />
              <Table class="h-4 w-4 flex-shrink-0" />
              <span class="font-mono font-semibold flex-1">{{ table.name }}</span>
              <Badge variant="secondary" :style="{ backgroundColor: getNodeColor(table.name) }">
                {{ (table.properties || []).length }} properties
              </Badge>
            </button>

            <div v-if="!isSectionCollapsed(table.name)" class="divide-y">
              <div
                v-for="prop in table.properties || []"
                :key="prop.name"
                class="p-3 hover:bg-accent/50 transition-colors"
              >
                <div class="flex items-center justify-between gap-2">
                  <div class="flex items-center gap-2 flex-1 min-w-0">
                    <code class="text-sm font-medium truncate">{{ prop.name }}</code>
                    <Badge v-if="isPrimaryKey(prop)" variant="outline" class="text-xs">PK</Badge>
                    <Badge v-if="prop.nullable" variant="outline" class="text-xs">nullable</Badge>
                  </div>
                  <code class="text-xs text-muted-foreground">{{
                    getPropertyTypeDisplay(prop)
                  }}</code>
                </div>
              </div>
            </div>
          </div>
        </div>
      </div>

      <div class="p-4 border-t bg-muted/30">
        <p class="text-sm text-muted-foreground">
          Total node types: <span class="font-semibold">{{ nodeTables.length }}</span>
        </p>
      </div>
    </Card>
  </div>
</template>
