<script setup lang="ts">
import { computed } from 'vue';
import { X } from 'lucide-vue-next';
import { Button } from '@/components/ui/button';
import { Badge } from '@/components/ui/badge';

interface Property {
  name: string;
  value: unknown;
  isPrimaryKey: boolean;
}

interface Props {
  isOpen: boolean;
  selectedNode: unknown | null;
  selectedProperties: Property[];
  nodeCounters: Record<string, number>;
  totalNodes: number;
  getNodeColor: (label: string) => string;
  showActions?: boolean;
  isExpanded?: boolean;
}

const props = withDefaults(defineProps<Props>(), {
  showActions: true,
  isExpanded: false,
});

const emit = defineEmits<{
  (e: 'close'): void;
  (e: 'expand'): void;
  (e: 'collapse'): void;
}>();

const displayLabel = computed(() => {
  if (!props.selectedNode || typeof props.selectedNode !== 'object') return null;
  const node = props.selectedNode as { data?: { properties?: { _label?: string } } };
  /* eslint-disable-next-line no-underscore-dangle */
  return node.data?.properties?._label;
});
</script>

<template>
  <div
    v-if="isOpen"
    class="absolute right-0 top-0 bottom-0 w-80 bg-card border-l border-border overflow-y-auto p-4 z-10"
  >
    <Button variant="ghost" size="sm" class="absolute top-2 right-2" @click="emit('close')">
      <X class="h-4 w-4" />
    </Button>

    <div v-if="selectedNode" class="mt-8">
      <div v-if="displayLabel" class="mb-4">
        <Badge :style="{ backgroundColor: getNodeColor(displayLabel) }">
          {{ displayLabel }}
        </Badge>
      </div>

      <div v-if="showActions" class="mb-4 space-y-2">
        <h4 class="text-sm font-medium">Actions</h4>
        <Button
          v-if="!isExpanded"
          variant="outline"
          size="sm"
          class="w-full"
          @click="emit('expand')"
        >
          Expand Neighbors
        </Button>
        <Button v-else variant="outline" size="sm" class="w-full" @click="emit('collapse')">
          Collapse Neighbors
        </Button>
      </div>

      <h4 class="text-sm font-medium mb-2">Properties</h4>
      <div class="space-y-1">
        <div
          v-for="prop in selectedProperties"
          :key="prop.name"
          class="flex justify-between text-xs py-1 border-b border-border"
        >
          <span class="font-medium text-muted-foreground">
            {{ prop.name }}
            <Badge v-if="prop.isPrimaryKey" variant="secondary" class="ml-1 text-xs"> PK </Badge>
          </span>
          <span class="text-foreground truncate ml-2 max-w-[150px]">
            {{ prop.value }}
          </span>
        </div>
      </div>
    </div>

    <div v-else class="mt-8">
      <h4 class="text-sm font-medium mb-2">Overview</h4>
      <div v-if="totalNodes > 0" class="space-y-2">
        <p class="text-xs text-muted-foreground">Showing {{ totalNodes }} nodes</p>
        <div class="space-y-1">
          <div
            v-for="(count, label) in nodeCounters"
            :key="label"
            class="flex justify-between items-center text-xs"
          >
            <Badge :style="{ backgroundColor: getNodeColor(String(label)) }">
              {{ label }}
            </Badge>
            <span class="text-muted-foreground">{{ count }}</span>
          </div>
        </div>
      </div>
    </div>
  </div>

  <Button
    v-if="!isOpen"
    variant="secondary"
    size="sm"
    class="absolute right-4 top-1/2 -translate-y-1/2 z-10"
    @click="emit('close')"
  >
    Show Info
  </Button>
</template>
